use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FirewallStatus {
    Allowed,
    Missing,
    Unknown,
}

/// Evaluates `netsh advfirewall firewall show rule` output strictly for the active executable/port.
/// Any active Block rule matching the app overrides Allow rules and reports `Missing`.
/// Allow rules that omit either `Public` or `Private` report `Missing` so switching Wi-Fi profiles never silently breaks LAN access.
pub fn evaluate_firewall_output(stdout: &str, exe_name_lower: &str) -> FirewallStatus {
    let mut allow_public = false;
    let mut allow_private = false;
    let mut has_block = false;
    let mut cur_enabled = false;
    let mut cur_action_allow = false;
    let mut cur_action_block = false;
    let mut cur_matches_exe = false;
    let mut cur_profiles = String::new();

    let flush = |enabled: bool,
                 allow: bool,
                 block: bool,
                 matches: bool,
                 profiles: &str,
                 allow_public: &mut bool,
                 allow_private: &mut bool,
                 has_block: &mut bool| {
        if enabled && matches {
            if block {
                *has_block = true;
            } else if allow {
                let p = profiles.trim().to_ascii_lowercase();
                if p.is_empty() || p.contains("any") {
                    *allow_public = true;
                    *allow_private = true;
                } else {
                    if p.contains("public") {
                        *allow_public = true;
                    }
                    if p.contains("private") {
                        *allow_private = true;
                    }
                }
            }
        }
    };

    for raw in stdout.lines() {
        let line = raw.trim();
        if line.starts_with("Rule Name:") {
            flush(
                cur_enabled,
                cur_action_allow,
                cur_action_block,
                cur_matches_exe,
                &cur_profiles,
                &mut allow_public,
                &mut allow_private,
                &mut has_block,
            );
            cur_enabled = false;
            cur_action_allow = false;
            cur_action_block = false;
            cur_matches_exe = line.to_ascii_lowercase().contains("orbitaldrop port");
            cur_profiles.clear();
        } else if line.starts_with("Enabled:") {
            cur_enabled = line.to_ascii_lowercase().contains("yes");
        } else if line.starts_with("Profiles:") {
            cur_profiles = line
                .split_once(':')
                .map(|(_, v)| v.trim().to_string())
                .unwrap_or_default();
        } else if line.starts_with("Action:") {
            let lower = line.to_ascii_lowercase();
            cur_action_allow = lower.contains("allow");
            cur_action_block = lower.contains("block");
        } else if line.starts_with("Program:") {
            if line.to_ascii_lowercase().contains(exe_name_lower) {
                cur_matches_exe = true;
            }
        }
    }
    flush(
        cur_enabled,
        cur_action_allow,
        cur_action_block,
        cur_matches_exe,
        &cur_profiles,
        &mut allow_public,
        &mut allow_private,
        &mut has_block,
    );

    if has_block {
        FirewallStatus::Missing
    } else if allow_public && allow_private {
        FirewallStatus::Allowed
    } else {
        FirewallStatus::Missing
    }
}

/// Checks whether the current OrbitalDrop executable has an unblocked inbound Allow rule.
pub fn check_firewall_rule(port: u16) -> FirewallStatus {
    let exe_name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
        .unwrap_or_else(|| "orbitaldrop.exe".to_string());
    let od_rule = format!("OrbitalDrop Port {port}");

    let mut combined = String::new();
    for rule_name in [od_rule.as_str(), exe_name.as_str(), "orbitaldrop"] {
        let mut cmd = Command::new("netsh");
        cmd.args([
            "advfirewall",
            "firewall",
            "show",
            "rule",
            &format!("name={rule_name}"),
            "verbose",
        ]);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        match cmd.output() {
            Ok(out) => {
                if out.status.success() {
                    combined.push_str(&String::from_utf8_lossy(&out.stdout));
                    combined.push('\n');
                }
            }
            Err(_) => return FirewallStatus::Unknown,
        }
    }

    if combined.trim().is_empty() {
        FirewallStatus::Missing
    } else {
        evaluate_firewall_output(&combined, &exe_name)
    }
}

/// Removes any Windows Block rule for the current executable and adds an inbound Allow rule on all profiles.
pub fn request_allow_firewall(port: u16) -> Result<(), String> {
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let exe_name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| "orbitaldrop.exe".to_string());
    let rule_name = format!("OrbitalDrop Port {port}");

    let ps_cmd = format!(
        "Start-Process powershell -Verb RunAs -Wait -ArgumentList '-NoProfile -Command \"netsh advfirewall firewall delete rule name=\\\"{exe_name}\\\"; netsh advfirewall firewall delete rule name=\\\"{rule_name}\\\"; netsh advfirewall firewall add rule name=\\\"{rule_name}\\\" dir=in action=allow protocol=TCP localport={port} program=\\\"{exe}\\\" profile=any enable=yes\"'"
    );
    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-Command", &ps_cmd]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let status = cmd.status().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("Elevation cancelled or failed".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_rule_overrides_allow_rule_for_current_exe() {
        let sample = "\
Rule Name:                            OrbitalDrop Port 54321
Enabled:                              Yes
Action:                               Allow
Program:                              C:\\Programs\\OrbitalDrop\\orbitaldrop.exe

Rule Name:                            orbitaldrop.exe
Enabled:                              Yes
Action:                               Block
Program:                              C:\\Programs\\OrbitalDrop\\orbitaldrop.exe
";
        assert_eq!(
            evaluate_firewall_output(sample, "orbitaldrop.exe"),
            FirewallStatus::Missing
        );
    }

    #[test]
    fn legacy_sendme_rule_does_not_mask_missing_orbitaldrop_rule() {
        let sample = "\
Rule Name:                            sendme.exe
Enabled:                              Yes
Action:                               Allow
Program:                              C:\\Programs\\SendMe\\sendme.exe
";
        assert_eq!(
            evaluate_firewall_output(sample, "orbitaldrop.exe"),
            FirewallStatus::Missing
        );
    }

    #[test]
    fn public_only_allow_rule_reports_missing_until_private_covered() {
        let public_only = "\
Rule Name:                            orbitaldrop.exe
Enabled:                              Yes
Profiles:                             Public
Action:                               Allow
Program:                              C:\\Programs\\OrbitalDrop\\orbitaldrop.exe
";
        assert_eq!(
            evaluate_firewall_output(public_only, "orbitaldrop.exe"),
            FirewallStatus::Missing
        );
        let both = "\
Rule Name:                            OrbitalDrop Port 54321
Enabled:                              Yes
Profiles:                             Domain,Private,Public
Action:                               Allow
Program:                              C:\\Programs\\OrbitalDrop\\orbitaldrop.exe
";
        assert_eq!(
            evaluate_firewall_output(both, "orbitaldrop.exe"),
            FirewallStatus::Allowed
        );
    }
}
