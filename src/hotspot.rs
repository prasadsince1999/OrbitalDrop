use serde::Deserialize;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HotspotInfo {
    pub capable: bool,
    pub active: bool,
    pub ssid: String,
    pub passphrase: String,
    pub error: Option<String>,
}

#[derive(Deserialize)]
struct RawHotspotPayload {
    #[serde(default)]
    capable: bool,
    #[serde(default)]
    active: bool,
    #[serde(default)]
    ssid: String,
    #[serde(default)]
    passphrase: String,
    #[serde(default)]
    error: Option<String>,
}

/// Parses single-line JSON emitted by the WinRT Mobile Hotspot helper script.
pub fn parse_hotspot_json(raw: &str) -> HotspotInfo {
    let trimmed = raw
        .lines()
        .rev()
        .find(|l| l.trim().starts_with('{'))
        .unwrap_or("")
        .trim();
    if trimmed.is_empty() {
        return HotspotInfo {
            error: Some("Hotspot check unavailable on this PC".to_string()),
            ..Default::default()
        };
    }
    match serde_json::from_str::<RawHotspotPayload>(trimmed) {
        Ok(p) => HotspotInfo {
            capable: p.capable,
            active: p.active,
            ssid: p.ssid,
            passphrase: p.passphrase,
            error: p.error,
        },
        Err(e) => HotspotInfo {
            error: Some(format!("Hotspot parse failed: {e}")),
            ..Default::default()
        },
    }
}

/// Queries current Windows Mobile Hotspot capability, SSID, passphrase, and state.
pub fn query_hotspot_status() -> HotspotInfo {
    run_hotspot_action("status")
}

/// Enables or disables Windows Mobile Hotspot so phones can bypass router AP Isolation directly.
pub fn set_hotspot_enabled(enable: bool) -> HotspotInfo {
    run_hotspot_action(if enable { "start" } else { "stop" })
}

fn run_hotspot_action(action: &str) -> HotspotInfo {
    #[cfg(not(windows))]
    {
        let _ = action;
        HotspotInfo {
            error: Some("Direct PC Hotspot requires Windows 10/11".to_string()),
            ..Default::default()
        }
    }

    #[cfg(windows)]
    {
        let script = format!(
            r#"
$ErrorActionPreference = 'Stop'
try {{
  Add-Type -AssemblyName System.Runtime.WindowsRuntime
  $null = [Windows.Networking.Connectivity.NetworkInformation, Windows.Networking.Connectivity, ContentType=WindowsRuntime]
  $null = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager, Windows.Networking.NetworkOperators, ContentType=WindowsRuntime]
  $null = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringOperationResult, Windows.Networking.NetworkOperators, ContentType=WindowsRuntime]

  $asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
  }})[0]

  function AwaitWinRT($op, $resultType) {{
    $m = $asTaskGeneric.MakeGenericMethod($resultType)
    $t = $m.Invoke($null, @($op))
    $t.Wait(-1) | Out-Null
    return $t.Result
  }}

  $profile = [Windows.Networking.Connectivity.NetworkInformation]::GetInternetConnectionProfile()
  if (-not $profile) {{
    @{{ capable = $false; active = $false; ssid = ''; passphrase = ''; error = 'No active Wi-Fi or Ethernet profile' }} | ConvertTo-Json -Compress
    exit 0
  }}

  $cap = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager]::GetTetheringCapabilityFromConnectionProfile($profile)
  $mgr = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager]::CreateFromConnectionProfile($profile)
  $capable = ($cap.ToString() -eq 'Enabled')
  $err = $null

  if ('{action}' -eq 'start' -and $mgr.TetheringOperationalState.ToString() -ne 'On') {{
    $res = AwaitWinRT ($mgr.StartTetheringAsync()) ([Windows.Networking.NetworkOperators.NetworkOperatorTetheringOperationResult])
    if ($res.Status.ToString() -ne 'Success') {{
      $err = "Start failed: $($res.Status)"
    }}
  }} elseif ('{action}' -eq 'stop' -and $mgr.TetheringOperationalState.ToString() -ne 'Off') {{
    $res = AwaitWinRT ($mgr.StopTetheringAsync()) ([Windows.Networking.NetworkOperators.NetworkOperatorTetheringOperationResult])
    if ($res.Status.ToString() -ne 'Success') {{
      $err = "Stop failed: $($res.Status)"
    }}
  }}

  $cfg = $mgr.GetCurrentAccessPointConfiguration()
  $active = ($mgr.TetheringOperationalState.ToString() -eq 'On')
  @{{
    capable = $capable
    active = $active
    ssid = $cfg.Ssid
    passphrase = $cfg.Passphrase
    error = $err
  }} | ConvertTo-Json -Compress
}} catch {{
  @{{ capable = $false; active = $false; ssid = ''; passphrase = ''; error = $_.Exception.Message }} | ConvertTo-Json -Compress
}}
"#
        );

        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        match out {
            Ok(o) => {
                let stdout = String::from_utf8_lossy(&o.stdout);
                parse_hotspot_json(&stdout)
            }
            Err(e) => HotspotInfo {
                error: Some(format!("Hotspot tool error: {e}")),
                ..Default::default()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hotspot_status_json() {
        let parsed = parse_hotspot_json(
            r#"{"capable":true,"active":true,"ssid":"PRASAD 5824","passphrase":"secret123","error":null}"#,
        );
        assert!(parsed.capable);
        assert!(parsed.active);
        assert_eq!(parsed.ssid, "PRASAD 5824");
        assert_eq!(parsed.passphrase, "secret123");
        assert!(parsed.error.is_none());
    }
}
