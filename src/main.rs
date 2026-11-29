//! nitrosense: NitroSense for Linux's background part.
//!
//!   nitrosense            show the window (starting the background part when it isn't running)
//!   nitrosense --hidden   start without a window (login autostart)
//!   nitrosense --quit     stop the background part and close the window
//!   nitrosense --update   install the latest release, as Live Update's Update All does
//!   nitrosense --dev      reload the window when the files in app/ change
//!   nitrosense status | mode | fan | scenario | personal
//!                         the terminal command (cli.rs): read and change what the window can, without opening it
//!
//! Like NitroSense, the app keeps running when its window closes, so App Sync and the mode-change keyboard flash
//! keep working. The window is a separate program (nitrosense-ui) that exists only while it is open; this one
//! stays small.
mod cli;
mod common;
mod daemon;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|arg| arg == flag);
    let command = match cli::parse(&args) {
        Ok(cli::Request::Version) => {
            println!("{}", common::VERSION);
            return;
        }
        Ok(cli::Request::Help) => {
            println!("NitroSense for Linux {}\n\n{}", common::VERSION, cli::HELP);
            return;
        }
        Ok(cli::Request::Update) => std::process::exit(update()),
        Ok(cli::Request::Call { call, args, json }) => std::process::exit(terminal(call, &args, json)),
        Ok(cli::Request::Quit) => "quit",
        Ok(cli::Request::Hidden) => "hidden",
        Ok(cli::Request::Show) => "show",
        Err(error) => {
            eprintln!("nitrosense: {error}");
            std::process::exit(1);
        }
    };

    // Like NitroSense, a second launch shows the running window instead of opening another.
    for attempt in 0..30 {
        if tell_running(command) {
            return;
        }
        if command == "quit" {
            return;
        }
        if let Some(lock) = daemon::single_instance_lock() {
            // Started from a terminal, the background part would end with it: the terminal's hangup kills it, and
            // a write to the closed terminal aborts it. It starts again without the terminal instead (--dev stays,
            // for its log).
            if !has("--dev") && on_terminal() {
                drop(lock);
                detach(&args);
                return;
            }
            daemon::run(lock, command == "hidden", has("--dev"));
            return;
        }
        // Another copy is starting right now: give it a moment, then talk to it.
        if attempt == 29 {
            eprintln!("nitrosense: another copy is starting but doesn't answer");
            std::process::exit(1);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

// `nitrosense --update`: what Live Update's Update All does, from a terminal. The new release's installer runs here,
// so its output and any password prompt show in the terminal; a running NitroSense then restarts as the new version.
fn update() -> i32 {
    use daemon::updates;
    let app_dir = common::app_dir();
    if updates::is_checkout(&app_dir) {
        eprintln!("This NitroSense runs from a git checkout: update it with git pull, then ./nitrosense.sh --dev.");
        return 1;
    }
    let latest = match updates::check(common::VERSION) {
        Ok(result) => result["updates"][0].clone(),
        Err(error) => {
            eprintln!("nitrosense: checking for updates failed: {error}");
            return 1;
        }
    };
    let Some(version) = latest["version"].as_str() else {
        println!("NitroSense {} is up to date.", common::VERSION);
        return 0;
    };
    println!("Updating NitroSense {} to {version}", common::VERSION);
    let progress = |stage: &str| {
        if stage == "downloading" {
            println!("Downloading {version}");
        }
    };
    match updates::install(version, &app_dir, &progress, updates::Output::Terminal) {
        Ok(_) if tell_running("restart") => {
            println!("NitroSense {version} is installed and running.");
            0
        }
        Ok(_) => {
            println!("NitroSense {version} is installed.");
            0
        }
        Err(error) => {
            eprintln!("nitrosense: the update failed: {error}");
            1
        }
    }
}

// The terminal command: one call to the background part, started hidden first when it isn't running.
fn terminal(call: &str, args: &[serde_json::Value], json: bool) -> i32 {
    let connect = || UnixStream::connect(common::socket_path()).ok();
    let mut stream = connect();
    if stream.is_none() {
        detach(&["--hidden".to_string()]);
        for _ in 0..50 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            stream = connect();
            if stream.is_some() {
                break;
            }
        }
    }
    let Some(mut stream) = stream else {
        eprintln!("nitrosense: NitroSense isn't running and didn't start");
        return 1;
    };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(10)));
    let hello = serde_json::json!({ "hello": "cli", "cmd": "call", "call": call, "args": args });
    let mut reply = String::new();
    if writeln!(stream, "{hello}").is_err() || BufReader::new(stream).read_line(&mut reply).is_err() {
        eprintln!("nitrosense: NitroSense didn't answer");
        return 1;
    }
    let Ok(reply) = serde_json::from_str::<serde_json::Value>(&reply) else {
        // A background part from before the terminal command answers "ok" and does nothing.
        eprintln!("nitrosense: the running NitroSense is older than this command: restart it with nitrosense --quit, then nitrosense --hidden");
        return 1;
    };
    if reply["ok"] != true {
        eprintln!("nitrosense: {}", reply["error"].as_str().unwrap_or("the command failed"));
        return 1;
    }
    let result = &reply["result"];
    if json {
        println!("{}", serde_json::to_string_pretty(result).unwrap_or_default());
    } else {
        println!("{}", cli::format(call, result));
    }
    0
}

fn on_terminal() -> bool {
    [0, 1, 2].into_iter().any(|fd| unsafe { libc::isatty(fd) } == 1)
}

// The same command in a new session, with no terminal.
fn detach(args: &[String]) {
    use std::os::unix::process::CommandExt;
    let Ok(program) = std::env::current_exe() else { return };
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    if let Err(error) = command.spawn() {
        eprintln!("nitrosense: can't start in the background: {error}");
    }
}

// Passes the command to the running background part; false when there is none.
fn tell_running(command: &str) -> bool {
    let Ok(mut stream) = UnixStream::connect(common::socket_path()) else { return false };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    if writeln!(stream, "{}", serde_json::json!({ "hello": "cli", "cmd": command })).is_err() {
        return false;
    }
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).is_ok_and(|read| read > 0) || command == "quit"
}
