//! The terminal command's calls (`nitrosense status`, `mode`, `fan`, `scenario`, `personal`). They follow the
//! window's rules, and changes land where the window's would: mode and fan changes are saved into the active
//! Scenario by its sync (window open) or scenario.rs's record (window closed), as the Mode Switch Key's are.
use super::{appsync, controls, scenario, sensors, util};
use serde_json::{json, Value};

const LOW_BATTERY: f64 = 40.0;

fn names(state: &Value) -> Vec<String> {
    state["profiles"].as_array().into_iter().flatten().map(|profile| profile["name"].as_str().unwrap_or("").to_string()).collect()
}

/// One call. `switch` applies a Scenario as App Sync's switches are: through the window when it is open.
pub fn handle(call: &str, args: &[Value], switch: impl Fn(Value)) -> Result<Value, String> {
    let text = |index: usize| args.get(index).and_then(Value::as_str).unwrap_or("").to_string();
    let number = |index: usize| args.get(index).and_then(Value::as_f64).unwrap_or(f64::NAN);
    match call {
        "status" => {
            let snapshot = sensors::snapshot();
            let state = scenario::load();
            let active = &state["active"];
            let app_sync = active != &state["select"];
            let name = state["profiles"][active.as_u64().unwrap_or(0) as usize]["name"].clone();
            let app = if app_sync { appsync::current_app() } else { None };
            Ok(json!({
                "scenario": { "name": name, "appSync": app_sync, "app": app },
                "mode": snapshot["profile"],
                "power": snapshot["power"],
                "fanMode": snapshot["fanMode"],
                "fans": snapshot["fans"],
                "temps": snapshot["temps"],
            }))
        }
        "mode" => {
            let mode = text(0);
            mode_allowed(&mode, &sensors::read_power())?;
            controls::set_profile(&mode)?;
            Ok(json!({ "mode": mode }))
        }
        "fan" => {
            fans_allowed(util::read(sensors::PLATFORM_PROFILE).as_deref())?;
            controls::set_fan_speed(number(0), number(1))?;
            Ok(json!({ "cpu": args.first(), "gpu": args.get(1) }))
        }
        "scenarios" => {
            let state = scenario::load();
            Ok(json!({ "active": state["active"], "names": names(&state) }))
        }
        "scenario" => {
            let state = scenario::load();
            let names = names(&state);
            let index = find_scenario(&names, &text(0))?;
            switch(json!({ "index": index, "power": sensors::read_power(), "user": true }));
            Ok(json!({ "name": names[index] }))
        }
        "personal" => Ok(controls::read_personal()),
        "personal:set" => {
            controls::set_personal(&text(0), number(1))?;
            Ok(json!({ "name": text(0), "value": args.get(1) }))
        }
        _ => Err(format!("Unknown command: {call}. This NitroSense may be older than the nitrosense command: restart it with nitrosense --quit, then nitrosense --hidden")),
    }
}

/// The window's Mode page: Eco and Balanced on battery; Quiet to Turbo on AC, with Performance and Turbo off below
/// 40 % battery.
pub fn mode_allowed(mode: &str, power: &Value) -> Result<(), String> {
    if power["ac"] == false {
        return match mode {
            "low-power" | "balanced" => Ok(()),
            _ => Err("On battery only Eco and Balanced are available. Plug in for Quiet, Performance and Turbo.".to_string()),
        };
    }
    match mode {
        "low-power" => Err("Eco is available on battery only.".to_string()),
        "balanced-performance" | "performance" if power["battery"].as_f64().is_some_and(|battery| battery < LOW_BATTERY) => {
            Err("Mode switching is available when the battery life is at least 40% capacity.".to_string())
        }
        _ => Ok(()),
    }
}

/// The window's Fan Control page: locked in Quiet and Eco.
pub fn fans_allowed(mode: Option<&str>) -> Result<(), String> {
    match mode {
        Some("quiet") => Err("Fan control has been disabled in Quiet mode.".to_string()),
        Some("low-power") => Err("Fan control has been disabled in Eco mode.".to_string()),
        _ => Ok(()),
    }
}

/// A Scenario by its name (any capitals) or its number in the list (from 1).
pub fn find_scenario(names: &[String], query: &str) -> Result<usize, String> {
    let query = query.trim();
    if let Some(index) = names.iter().position(|name| name.trim().to_lowercase() == query.to_lowercase()) {
        return Ok(index);
    }
    let list = names.join(", ");
    match query.parse::<usize>() {
        Ok(number) if (1..=names.len()).contains(&number) => Ok(number - 1),
        Ok(number) => Err(format!("No Scenario {number}. Scenarios: {list}")),
        Err(_) => Err(format!("No Scenario named {query}. Scenarios: {list}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn modes_follow_the_window() {
        let ac = json!({ "ac": true, "battery": 80 });
        let battery = json!({ "ac": false, "battery": 80 });
        let low = json!({ "ac": true, "battery": 30 });
        for mode in ["quiet", "balanced", "balanced-performance", "performance"] {
            assert_eq!(mode_allowed(mode, &ac), Ok(()), "{mode} on AC");
        }
        assert!(mode_allowed("low-power", &ac).unwrap_err().contains("battery"), "Eco is for battery only");
        assert_eq!(mode_allowed("low-power", &battery), Ok(()));
        assert_eq!(mode_allowed("balanced", &battery), Ok(()));
        assert_eq!(
            mode_allowed("performance", &battery).unwrap_err(),
            "On battery only Eco and Balanced are available. Plug in for Quiet, Performance and Turbo."
        );
        assert_eq!(mode_allowed("quiet", &low), Ok(()));
        assert_eq!(mode_allowed("balanced", &low), Ok(()));
        assert_eq!(
            mode_allowed("balanced-performance", &low).unwrap_err(),
            "Mode switching is available when the battery life is at least 40% capacity."
        );
        assert_eq!(mode_allowed("performance", &json!({ "ac": true, "battery": 40 })), Ok(()), "40 % ends the lock");
        assert_eq!(mode_allowed("performance", &json!({ "ac": null, "battery": null })), Ok(()), "no readings: AC");
    }

    #[test]
    fn fans_are_locked_in_quiet_and_eco() {
        assert_eq!(fans_allowed(Some("balanced")), Ok(()));
        assert_eq!(fans_allowed(Some("performance")), Ok(()));
        assert_eq!(fans_allowed(None), Ok(()));
        assert_eq!(fans_allowed(Some("quiet")).unwrap_err(), "Fan control has been disabled in Quiet mode.");
        assert_eq!(fans_allowed(Some("low-power")).unwrap_err(), "Fan control has been disabled in Eco mode.");
    }

    #[test]
    fn scenarios_by_name_or_number() {
        let names: Vec<String> = ["Daily Use", "Gaming", "Quiet Occasion"].map(String::from).to_vec();
        assert_eq!(find_scenario(&names, "Gaming"), Ok(1));
        assert_eq!(find_scenario(&names, "quiet occasion"), Ok(2));
        assert_eq!(find_scenario(&names, "  daily use "), Ok(0));
        assert_eq!(find_scenario(&names, "1"), Ok(0));
        assert_eq!(find_scenario(&names, "3"), Ok(2));
        assert_eq!(find_scenario(&names, "4").unwrap_err(), "No Scenario 4. Scenarios: Daily Use, Gaming, Quiet Occasion");
        assert!(find_scenario(&names, "0").is_err());
        assert!(find_scenario(&names, "Work").unwrap_err().starts_with("No Scenario named Work."));
        let numbered: Vec<String> = ["2", "Gaming"].map(String::from).to_vec();
        assert_eq!(find_scenario(&numbered, "2"), Ok(0), "a name wins over a number");
    }
}
