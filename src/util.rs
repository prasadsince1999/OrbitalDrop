use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

const ILLEGAL_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanInterface {
    pub name: String,
    pub ip: Ipv4Addr,
    pub score: i32,
}

/// Sanitizes an untrusted peer-supplied filename so it is safe on Windows NTFS.
pub fn sanitize_filename(raw: &str) -> String {
    let segment = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .nfc()
        .collect::<String>();

    // Preserve valid leading dots (e.g., `.gitignore`, `.env`), while trimming trailing dots/spaces forbidden by NTFS.
    let mut cleaned: String = segment
        .chars()
        .map(|c| {
            if c.is_control() || ILLEGAL_CHARS.contains(&c) {
                '_'
            } else {
                c
            }
        })
        .collect();

    cleaned = cleaned.trim_start_matches(' ').trim_end_matches(|c| c == '.' || c == ' ').to_string();
    if cleaned.is_empty() || cleaned.chars().all(|c| c == '.') {
        return "untitled_file".to_string();
    }

    let stem = cleaned.split('.').next().unwrap_or("").to_ascii_lowercase();
    if RESERVED_WINDOWS_NAMES.contains(&stem.as_str()) {
        cleaned.insert(0, '_');
    }

    if cleaned.len() > 180 {
        let mut cut = 180;
        while !cleaned.is_char_boundary(cut) && cut > 0 {
            cut -= 1;
        }
        cleaned.truncate(cut);
        cleaned = cleaned.trim_matches(|c| c == '.' || c == ' ').to_string();
        if cleaned.is_empty() {
            return "untitled_file".to_string();
        }
    }
    cleaned
}

/// Picks a collision-free destination path inside `dir` for a sanitized filename.
pub fn unique_dest_path(dir: &Path, safe_name: &str) -> PathBuf {
    let candidate = dir.join(safe_name);
    if !candidate.exists() {
        return candidate;
    }

    let path = Path::new(safe_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(safe_name);
    let ext = path.extension().and_then(|e| e.to_str());

    for n in 1..=9999 {
        let next_name = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({n}).{e}"),
            _ => format!("{stem} ({n})"),
        };
        let next_path = dir.join(next_name);
        if !next_path.exists() {
            return next_path;
        }
    }
    dir.join(format!("{}_{}", uuid::Uuid::new_v4(), safe_name))
}

/// Discovers and ranks non-loopback IPv4 LAN interfaces on the host.
pub fn detect_lan_interfaces() -> Vec<LanInterface> {
    let Ok(addrs) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };

    let mut list: Vec<LanInterface> = addrs
        .into_iter()
        .filter_map(|iface| {
            if iface.is_loopback() {
                return None;
            }
            let std::net::IpAddr::V4(ip) = iface.ip() else {
                return None;
            };
            if ip.is_link_local() || ip.is_unspecified() {
                return None;
            }
            let score = score_interface(&iface.name, ip);
            Some(LanInterface {
                name: iface.name,
                ip,
                score,
            })
        })
        .collect();

    list.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name.cmp(&b.name)));
    list
}

fn score_interface(name: &str, ip: Ipv4Addr) -> i32 {
    let lower = name.to_ascii_lowercase();
    let mut score = if ip.is_private() { 50 } else { 10 };

    if ip.octets()[0] == 192 && ip.octets()[1] == 168 {
        score += 30;
        // Windows Mobile Hotspot ICS subnet bypasses external router AP isolation.
        if ip.octets()[2] == 137 {
            score += 20;
        }
    }
    if lower.contains("wi-fi") || lower.contains("wifi") || lower.contains("wlan") {
        score += 40;
    } else if lower.contains("ethernet") {
        score += 30;
    }

    for virtual_kw in [
        "vethernet",
        "wsl",
        "hyper-v",
        "docker",
        "vmware",
        "virtualbox",
        "vbox",
        "tailscale",
        "zerotier",
        "vpn",
        "loopback",
    ] {
        if lower.contains(virtual_kw) {
            score -= 80;
        }
    }
    score
}

/// Formats byte counts cleanly for desktop and mobile displays.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_traversal_and_illegal_chars() {
        assert_eq!(sanitize_filename("../../evil<file>:name?.txt "), "evil_file__name_.txt");
        assert_eq!(sanitize_filename(r"C:\fakepath\CON.txt"), "_CON.txt");
        assert_eq!(sanitize_filename("   ...  "), "untitled_file");
        assert_eq!(sanitize_filename(".gitignore"), ".gitignore");
        assert_eq!(sanitize_filename(".env... "), ".env");
        assert_eq!(sanitize_filename(".."), "untitled_file");
    }

    #[test]
    fn formats_sizes_cleanly() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.0 MB");
    }

    #[test]
    fn hotspot_interface_beats_virtual_vpn() {
        let hotspot = score_interface("Local Area Connection* 10", Ipv4Addr::new(192, 168, 137, 1));
        let vpn = score_interface("vEthernet (WSL)", Ipv4Addr::new(172, 24, 0, 1));
        assert!(hotspot > vpn && hotspot >= 100);
    }
}
