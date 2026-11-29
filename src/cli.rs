//! The terminal command: `nitrosense status`, `mode`, `fan`, `scenario` and `personal` read and change what the
//! window can, through the running background part. This reads the command line and prints the replies; the
//! background part's terminal.rs does the work.
use serde_json::{json, Value};

/// What the command line asks for.
#[derive(Debug, PartialEq)]
pub enum Request {
    /// Show the window (no subcommand).
    Show,
    Hidden,
    Quit,
    Update,
    Version,
    Help,
    /// A call to the background part, printed with `print`.
    Call { call: &'static str, args: Vec<Value>, json: bool },
}

pub const HELP: &str = "  nitrosense                      show the window
  nitrosense status [--json]      Scenario, mode, power, fans and temperatures
  nitrosense mode <mode>          eco, quiet, balanced, performance or turbo
  nitrosense fan <setting>        auto, max, or <cpu> <gpu>: 1-100 % or auto each
  nitrosense scenario [<name>]    list the Scenarios, or switch to one by name or number
  nitrosense personal [<setting> <value>]
                                  list the Personal Settings, or change one:
                                    battery-limit on|off      charge to 80 %
                                    usb-charging off|10|20|30 power-off USB charging
                                    lcd-overdrive on|off
                                    backlight-timeout on|off  keyboard backlight off after 30 s
                                    boot-sound on|off         boot animation and sound
  nitrosense --hidden             start without a window
  nitrosense --quit               stop NitroSense
  nitrosense --update             install the latest release
  nitrosense --dev                reload the window when the files in app/ change
  nitrosense --version";

/// The app's mode names, and the kernel's where they don't clash with them ("performance" is the app's
/// Performance, the kernel's balanced-performance).
const MODES: [(&str, &str, &str); 5] = [
    ("eco", "low-power", "Eco"),
    ("quiet", "quiet", "Quiet"),
    ("balanced", "balanced", "Balanced"),
    ("performance", "balanced-performance", "Performance"),
    ("turbo", "performance", "Turbo"),
];

/// Personal Settings: the terminal's name, the driver's, and the values it takes.
const PERSONAL: [(&str, &str, &[(&str, i64)]); 5] = [
    ("battery-limit", "battery_limiter", ON_OFF),
    ("usb-charging", "usb_charging", &[("off", 0), ("10", 10), ("20", 20), ("30", 30)]),
    ("lcd-overdrive", "lcd_override", ON_OFF),
    ("backlight-timeout", "backlight_timeout", ON_OFF),
    ("boot-sound", "boot_animation_sound", ON_OFF),
];
const ON_OFF: &[(&str, i64)] = &[("on", 1), ("off", 0)];

fn mode_name(mode: &str) -> &str {
    MODES.iter().find(|(_, kernel, _)| *kernel == mode).map_or(mode, |(_, _, name)| name)
}

fn parse_mode(text: &str) -> Result<&'static str, String> {
    let text = text.to_lowercase();
    MODES
        .iter()
        .find(|(name, kernel, _)| *name == text || (*kernel == text && text != "performance"))
        .map(|(_, kernel, _)| *kernel)
        .ok_or_else(|| format!("Unknown mode: {text}. Modes: eco, quiet, balanced, performance, turbo"))
}

/// One fan: 1-100 %, or auto (0, as linuwu-sense takes it).
fn parse_speed(text: &str) -> Result<i64, String> {
    if text.eq_ignore_ascii_case("auto") {
        return Ok(0);
    }
    match text.parse::<i64>() {
        Ok(speed @ 1..=100) => Ok(speed),
        _ => Err(format!("Fan speeds are 1-100 or auto, not {text}")),
    }
}

fn parse_fan(rest: &[&str]) -> Result<Vec<Value>, String> {
    let (cpu, gpu) = match rest {
        [setting] if setting.eq_ignore_ascii_case("auto") => (0, 0),
        [setting] if setting.eq_ignore_ascii_case("max") => (100, 100),
        [cpu, gpu] => (parse_speed(cpu)?, parse_speed(gpu)?),
        _ => return Err("Use: nitrosense fan auto | max | <cpu> <gpu>  (fan <cpu> <gpu>: 1-100 or auto each)".to_string()),
    };
    Ok(vec![json!(cpu), json!(gpu)])
}

fn parse_personal(rest: &[&str]) -> Result<Vec<Value>, String> {
    let names = PERSONAL.map(|(name, _, _)| name).join(", ");
    let (name, value) = match rest {
        [name, value] => (*name, Some(*value)),
        [name] => (*name, None),
        _ => return Err(format!("Use: nitrosense personal <setting> <value>. Settings: {names}")),
    };
    let Some((_, driver, values)) = PERSONAL.iter().find(|(known, _, _)| known.eq_ignore_ascii_case(name)) else {
        return Err(format!("Unknown setting: {name}. Settings: {names}"));
    };
    let choices = values.iter().map(|(text, _)| *text).collect::<Vec<_>>().join(", ");
    let value = value.and_then(|value| values.iter().find(|(text, _)| text.eq_ignore_ascii_case(value)));
    let Some((_, value)) = value else { return Err(format!("{name} takes {choices}")) };
    Ok(vec![json!(driver), json!(value)])
}

pub fn parse(args: &[String]) -> Result<Request, String> {
    let json = args.iter().any(|arg| arg == "--json");
    let words: Vec<&str> = args.iter().map(String::as_str).filter(|arg| *arg != "--json" && *arg != "--dev").collect();
    let request = |call: &'static str, args: Vec<Value>| Ok(Request::Call { call, args, json });
    let Some((&first, rest)) = words.split_first() else { return Ok(Request::Show) };
    match (first, rest) {
        ("--version" | "-V", _) => Ok(Request::Version),
        ("--help" | "-h" | "help", _) => Ok(Request::Help),
        ("--update" | "update", _) => Ok(Request::Update),
        ("--quit", _) => Ok(Request::Quit),
        ("--hidden", _) => Ok(Request::Hidden),
        ("status", []) | ("mode" | "fan", []) => request("status", vec![]),
        ("status", _) => Err("status takes no arguments (only --json)".to_string()),
        ("mode", [mode]) => request("mode", vec![json!(parse_mode(mode)?)]),
        ("mode", _) => Err("Use: nitrosense mode eco | quiet | balanced | performance | turbo".to_string()),
        ("fan", rest) => request("fan", parse_fan(rest)?),
        ("scenario" | "profile", []) => request("scenarios", vec![]),
        ("scenario" | "profile", name) => request("scenario", vec![json!(name.join(" "))]),
        ("personal", []) => request("personal", vec![]),
        ("personal", rest) => request("personal:set", parse_personal(rest)?),
        _ => Err(format!("Unknown command: {first}. See nitrosense --help")),
    }
}

fn fans(cpu: &Value, gpu: &Value) -> String {
    match (cpu.as_i64(), gpu.as_i64()) {
        (Some(0), Some(0)) => "Auto".to_string(),
        (Some(100), Some(100)) => "Max".to_string(),
        _ => {
            let speed = |speed: &Value| match speed.as_i64() {
                Some(0) | None => "auto".to_string(),
                Some(speed) => format!("{speed}%"),
            };
            format!("CPU {}, GPU {}", speed(cpu), speed(gpu))
        }
    }
}

fn status(result: &Value) -> String {
    let scenario = &result["scenario"];
    let mut name = scenario["name"].as_str().unwrap_or("-").to_string();
    if scenario["appSync"] == true {
        name += &match scenario["app"].as_str() {
            Some(app) => format!(" (App Sync: {app})"),
            None => " (App Sync)".to_string(),
        };
    }
    let mode = result["mode"].as_str().map_or("-", mode_name);
    let power = &result["power"];
    let mut sources = Vec::new();
    if power["ac"] == true {
        sources.push("AC".to_string());
    }
    if let Some(battery) = power["battery"].as_i64() {
        sources.push(format!("battery {battery}%"));
    }
    let fan_mode = &result["fanMode"];
    let mut fan_parts = vec![if fan_mode.is_object() { fans(&fan_mode["cpu"], &fan_mode["gpu"]) } else { "-".to_string() }];
    for (label, key) in [("CPU", "cpu"), ("GPU", "gpu")] {
        if let Some(rpm) = result["fans"][key].as_i64() {
            fan_parts.push(format!("{label} {rpm} rpm"));
        }
    }
    let temps: Vec<String> = [("CPU", "cpu"), ("GPU", "gpu"), ("system", "system")]
        .iter()
        .filter_map(|(label, key)| result["temps"][key].as_f64().map(|temp| format!("{label} {}°C", temp.round())))
        .collect();
    let or_dash = |parts: Vec<String>| if parts.is_empty() { "-".to_string() } else { parts.join(", ") };
    [
        format!("Scenario  {name}"),
        format!("Mode      {mode}"),
        format!("Power     {}", or_dash(sources)),
        format!("Fans      {}", fan_parts.join(", ")),
        format!("Temps     {}", or_dash(temps)),
    ]
    .join("\n")
}

fn personal_value(name: &str, value: &Value) -> String {
    let Some(value) = value.as_i64() else { return "not available".to_string() };
    PERSONAL
        .iter()
        .find(|(_, driver, _)| *driver == name)
        .and_then(|(_, _, values)| values.iter().find(|(_, v)| *v == value))
        .map_or_else(|| value.to_string(), |(text, _)| text.to_string())
}

fn personal_name(driver: &str) -> &str {
    PERSONAL.iter().find(|(_, known, _)| *known == driver).map_or(driver, |(name, _, _)| name)
}

/// The reply as text.
pub fn format(call: &str, result: &Value) -> String {
    match call {
        "status" => status(result),
        "mode" => format!("Mode: {}", result["mode"].as_str().map_or("-", mode_name)),
        "fan" => format!("Fans: {}", fans(&result["cpu"], &result["gpu"])),
        "scenarios" => {
            let active = result["active"].as_u64();
            let names = result["names"].as_array().cloned().unwrap_or_default();
            let lines: Vec<String> = names
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    let mark = if active == Some(index as u64) { '*' } else { ' ' };
                    format!("{mark} {}  {}", index + 1, name.as_str().unwrap_or(""))
                })
                .collect();
            lines.join("\n")
        }
        "scenario" => format!("{} Enabled", result["name"].as_str().unwrap_or("")),
        "personal" => PERSONAL
            .iter()
            .map(|(name, driver, _)| format!("{name:<19}{}", personal_value(driver, &result[*driver])))
            .collect::<Vec<_>>()
            .join("\n"),
        "personal:set" => {
            let driver = result["name"].as_str().unwrap_or("");
            format!("{}: {}", personal_name(driver), personal_value(driver, &result["value"]))
        }
        _ => result.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_string).collect()
    }

    fn call(line: &str) -> (&'static str, Vec<Value>, bool) {
        match parse(&args(line)) {
            Ok(Request::Call { call, args, json }) => (call, args, json),
            other => panic!("{line}: {other:?}"),
        }
    }

    fn error(line: &str) -> String {
        match parse(&args(line)) {
            Err(error) => error,
            other => panic!("{line} should fail: {other:?}"),
        }
    }

    #[test]
    fn the_old_flags_keep_working() {
        assert_eq!(parse(&args("")), Ok(Request::Show));
        assert_eq!(parse(&args("--hidden")), Ok(Request::Hidden));
        assert_eq!(parse(&args("--quit")), Ok(Request::Quit));
        assert_eq!(parse(&args("--update")), Ok(Request::Update));
        assert_eq!(parse(&args("update")), Ok(Request::Update));
        assert_eq!(parse(&args("-V")), Ok(Request::Version));
        assert_eq!(parse(&args("--help")), Ok(Request::Help));
        assert_eq!(parse(&args("help")), Ok(Request::Help));
        assert_eq!(parse(&args("--dev")), Ok(Request::Show), "--dev is read by main");
    }

    #[test]
    fn status() {
        assert_eq!(call("status"), ("status", vec![], false));
        assert_eq!(call("status --json"), ("status", vec![], true));
        assert!(error("status now").contains("status"));
    }

    #[test]
    fn modes_by_their_names_in_the_app() {
        assert_eq!(call("mode eco").1, vec![json!("low-power")]);
        assert_eq!(call("mode Quiet").1, vec![json!("quiet")]);
        assert_eq!(call("mode BALANCED").1, vec![json!("balanced")]);
        assert_eq!(call("mode performance").1, vec![json!("balanced-performance")], "the app's Performance");
        assert_eq!(call("mode turbo").1, vec![json!("performance")]);
        assert_eq!(call("mode balanced-performance").1, vec![json!("balanced-performance")]);
        assert_eq!(call("mode low-power").1, vec![json!("low-power")]);
        assert_eq!(call("mode").0, "status", "no mode: show it");
        assert!(error("mode fast").contains("eco, quiet, balanced, performance, turbo"));
    }

    #[test]
    fn fans() {
        assert_eq!(call("fan auto"), ("fan", vec![json!(0), json!(0)], false));
        assert_eq!(call("fan max").1, vec![json!(100), json!(100)]);
        assert_eq!(call("fan 50 70").1, vec![json!(50), json!(70)]);
        assert_eq!(call("fan 50 auto").1, vec![json!(50), json!(0)], "0 = that fan on auto");
        assert_eq!(call("fan auto 100").1, vec![json!(0), json!(100)]);
        assert_eq!(call("fan").0, "status");
        assert!(error("fan 50").contains("fan <cpu> <gpu>"));
        assert!(error("fan 0 50").contains("1-100"));
        assert!(error("fan 101 50").contains("1-100"));
        assert!(error("fan fast 50").contains("1-100"));
        assert!(error("fan 50 50 50").contains("fan <cpu> <gpu>"));
    }

    #[test]
    fn scenarios() {
        assert_eq!(call("scenario"), ("scenarios", vec![], false));
        assert_eq!(call("scenario Gaming"), ("scenario", vec![json!("Gaming")], false));
        assert_eq!(call("scenario Quiet Occasion"), ("scenario", vec![json!("Quiet Occasion")], false), "names with spaces");
        assert_eq!(call("profile 2"), ("scenario", vec![json!("2")], false), "profile is the other name");
        assert_eq!(call("scenario --json"), ("scenarios", vec![], true));
    }

    #[test]
    fn personal_settings() {
        assert_eq!(call("personal"), ("personal", vec![], false));
        assert_eq!(call("personal battery-limit on").1, vec![json!("battery_limiter"), json!(1)]);
        assert_eq!(call("personal battery-limit off").1, vec![json!("battery_limiter"), json!(0)]);
        assert_eq!(call("personal usb-charging 20").1, vec![json!("usb_charging"), json!(20)]);
        assert_eq!(call("personal usb-charging off").1, vec![json!("usb_charging"), json!(0)]);
        assert_eq!(call("personal lcd-overdrive on").1, vec![json!("lcd_override"), json!(1)]);
        assert_eq!(call("personal backlight-timeout off").1, vec![json!("backlight_timeout"), json!(0)]);
        assert_eq!(call("personal boot-sound on").1, vec![json!("boot_animation_sound"), json!(1)]);
        assert_eq!(call("personal boot-sound on").0, "personal:set");
        assert!(error("personal usb-charging 50").contains("off, 10, 20, 30"));
        assert!(error("personal battery-limit 1").contains("on, off"));
        assert!(error("personal gpu-mode 1").contains("battery-limit"), "GPU Operating stays in the window");
        assert!(error("personal battery-limit").contains("on, off"));
    }

    #[test]
    fn unknown_subcommands() {
        assert!(error("lighting red").contains("nitrosense --help"));
        assert!(error("--fast").contains("nitrosense --help"));
    }

    #[test]
    fn status_as_text() {
        let status = json!({
            "scenario": { "name": "Gaming", "appSync": true, "app": "Steam" },
            "mode": "balanced-performance",
            "power": { "ac": true, "battery": 87 },
            "fanMode": { "mode": "auto", "cpu": 0, "gpu": 0 },
            "fans": { "cpu": 3100, "gpu": 2900 },
            "temps": { "cpu": 62, "gpu": 55, "system": 44 },
        });
        assert_eq!(
            format("status", &status),
            "Scenario  Gaming (App Sync: Steam)\nMode      Performance\nPower     AC, battery 87%\nFans      Auto, CPU 3100 rpm, GPU 2900 rpm\nTemps     CPU 62°C, GPU 55°C, system 44°C"
        );
        let unplugged = json!({
            "scenario": { "name": "Daily Use", "appSync": false, "app": null },
            "mode": "low-power",
            "power": { "ac": false, "battery": 30 },
            "fanMode": { "mode": "custom", "cpu": 60, "gpu": 0 },
            "fans": { "cpu": null, "gpu": null },
            "temps": { "cpu": 50, "gpu": null, "system": null },
        });
        assert_eq!(
            format("status", &unplugged),
            "Scenario  Daily Use\nMode      Eco\nPower     battery 30%\nFans      CPU 60%, GPU auto\nTemps     CPU 50°C"
        );
    }

    #[test]
    fn replies_as_text() {
        let scenarios = json!({ "active": 1, "names": ["Daily Use", "Gaming", "Quiet Occasion"] });
        assert_eq!(format("scenarios", &scenarios), "  1  Daily Use\n* 2  Gaming\n  3  Quiet Occasion");
        assert_eq!(format("scenario", &json!({ "name": "Gaming" })), "Gaming Enabled");
        assert_eq!(format("mode", &json!({ "mode": "performance" })), "Mode: Turbo");
        assert_eq!(format("fan", &json!({ "cpu": 0, "gpu": 0 })), "Fans: Auto");
        assert_eq!(format("fan", &json!({ "cpu": 100, "gpu": 100 })), "Fans: Max");
        assert_eq!(format("fan", &json!({ "cpu": 50, "gpu": 0 })), "Fans: CPU 50%, GPU auto");
        let personal = json!({
            "battery_limiter": 1, "usb_charging": 0, "lcd_override": null, "backlight_timeout": 0,
            "boot_animation_sound": 1, "gpu_mode": 0, "gpu_mode_settable": true,
        });
        assert_eq!(
            format("personal", &personal),
            "battery-limit      on\nusb-charging       off\nlcd-overdrive      not available\nbacklight-timeout  off\nboot-sound         on"
        );
        assert_eq!(format("personal:set", &json!({ "name": "usb_charging", "value": 20 })), "usb-charging: 20");
    }
}
