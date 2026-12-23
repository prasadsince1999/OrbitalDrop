use anyhow::{Context, Result};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_PORT: u16 = 54321;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppConfig {
    pub device_name: String,
    pub port: u16,
    pub downloads_dir: PathBuf,
    pub pairing_pin: String,
    pub qr_token: String,
    pub paired_tokens: HashSet<String>,
    pub preferred_ip: Option<String>,
    #[serde(default = "default_theme_dark")]
    pub theme_dark: bool,
    #[serde(default)]
    pub paired_device_labels: Vec<String>,
    #[serde(default)]
    pub auto_accept: bool,
    #[serde(default = "default_true")]
    pub auto_switch_retrieve: bool,
    #[serde(default = "default_true")]
    pub auto_clear_done: bool,
    #[serde(default)]
    pub auto_copy_notes: bool,
    #[serde(default)]
    pub launch_on_login: bool,
    #[serde(default = "default_true")]
    pub ble_beacon_enabled: bool,
}

fn default_true() -> bool {
    true
}

fn default_theme_dark() -> bool {
    true
}

impl AppConfig {
    /// Loads `%APPDATA%\OrbitalDrop\config.json`, migrating legacy `%APPDATA%\SendMe\config.json` seamlessly.
    pub fn load_or_create() -> Result<Self> {
        let cfg_path = Self::config_path();
        let legacy_path = Self::legacy_config_path();
        let new_downloads = default_downloads_dir();
        let legacy_downloads = legacy_downloads_dir();
        Self::load_or_create_from(&cfg_path, &legacy_path, &new_downloads, &legacy_downloads)
    }

    pub fn load_or_create_from(
        cfg_path: &Path,
        legacy_path: &Path,
        new_downloads: &Path,
        legacy_downloads: &Path,
    ) -> Result<Self> {
        let backup_path = cfg_path.with_extension("json.bak");
        let candidates = [
            (cfg_path, false),
            (&backup_path, true),
            (legacy_path, true),
        ];

        for (path, migrated_or_recovered) in candidates {
            if !path.exists() {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(path) {
                if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&raw) {
                    let mut dirty = migrated_or_recovered;
                    if cfg.pairing_pin.len() != 6
                        || !cfg.pairing_pin.chars().all(|c| c.is_ascii_digit())
                    {
                        cfg.pairing_pin = generate_pin();
                        dirty = true;
                    }
                    if cfg.qr_token.is_empty() {
                        cfg.qr_token = uuid::Uuid::new_v4().to_string();
                        dirty = true;
                    }
                    if cfg.port == 0 {
                        cfg.port = DEFAULT_PORT;
                        dirty = true;
                    }
                    // Upgrade legacy default Downloads\SendMe to Downloads\OrbitalDrop cleanly.
                    if paths_equal_case_insensitive(&cfg.downloads_dir, legacy_downloads)
                        || cfg.downloads_dir.as_os_str().is_empty()
                    {
                        cfg.downloads_dir = new_downloads.to_path_buf();
                        dirty = true;
                    }
                    if migrated_or_recovered && paths_equal_case_insensitive(path, legacy_path) {
                        cfg.theme_dark = true;
                    }
                    // Clear stale Hotspot preferred_ip if Hotspot adapter is no longer present.
                    if cfg.preferred_ip.as_deref() == Some("192.168.137.1")
                        && !crate::util::detect_lan_interfaces()
                            .iter()
                            .any(|i| i.ip.to_string() == "192.168.137.1")
                    {
                        cfg.preferred_ip = None;
                        dirty = true;
                    }
                    let _ = fs::create_dir_all(&cfg.downloads_dir);
                    if dirty {
                        let _ = cfg.save_to(cfg_path);
                    }
                    return Ok(cfg);
                }
            }
        }

        fs::create_dir_all(new_downloads)
            .with_context(|| format!("creating {}", new_downloads.display()))?;

        let cfg = AppConfig {
            device_name: "TERRA-1".to_string(),
            port: DEFAULT_PORT,
            downloads_dir: new_downloads.to_path_buf(),
            pairing_pin: generate_pin(),
            qr_token: uuid::Uuid::new_v4().to_string(),
            paired_tokens: HashSet::new(),
            preferred_ip: None,
            theme_dark: true,
            paired_device_labels: Vec::new(),
            auto_accept: false,
            auto_switch_retrieve: true,
            auto_clear_done: true,
            auto_copy_notes: false,
            launch_on_login: false,
            ble_beacon_enabled: true,
        };
        cfg.save_to(cfg_path)?;
        Ok(cfg)
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&Self::config_path())
    }

    pub fn save_to(&self, cfg_path: &Path) -> Result<()> {
        if let Some(parent) = cfg_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let data = serde_json::to_string_pretty(self)?;
        let tmp = cfg_path.with_extension("json.tmp");
        let bak = cfg_path.with_extension("json.bak");
        fs::write(&tmp, data)?;
        if cfg_path.exists() {
            let _ = fs::copy(cfg_path, &bak);
            let _ = fs::remove_file(cfg_path);
        }
        fs::rename(&tmp, cfg_path)?;
        Ok(())
    }

    pub fn rotate_pairing(&mut self) -> Result<()> {
        self.pairing_pin = generate_pin();
        self.qr_token = uuid::Uuid::new_v4().to_string();
        self.save()
    }

    pub fn revoke_all_devices(&mut self) -> Result<()> {
        self.paired_tokens.clear();
        self.paired_device_labels.clear();
        self.rotate_pairing()
    }

    pub fn config_path() -> PathBuf {
        let appdata = std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        appdata.join("OrbitalDrop").join("config.json")
    }

    pub fn legacy_config_path() -> PathBuf {
        let appdata = std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        appdata.join("SendMe").join("config.json")
    }

    pub fn staging_dir() -> PathBuf {
        let base = std::env::var("LOCALAPPDATA")
            .or_else(|_| std::env::var("APPDATA"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("OrbitalDrop").join("staging")
    }

    pub fn history_path() -> PathBuf {
        let appdata = std::env::var("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        appdata.join("OrbitalDrop").join("history.json")
    }
}

fn paths_equal_case_insensitive(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches(['\\', '/']))
}

fn default_downloads_dir() -> PathBuf {
    let profile = std::env::var("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    profile.join("Downloads").join("OrbitalDrop")
}

fn legacy_downloads_dir() -> PathBuf {
    let profile = std::env::var("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    profile.join("Downloads").join("SendMe")
}

fn generate_pin() -> String {
    let num: u32 = rand::thread_rng().gen_range(0..1_000_000);
    format!("{num:06}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_sendme_config_preserving_tokens_and_renaming_downloads() {
        let root = std::env::temp_dir().join(format!("od_cfg_{}", uuid::Uuid::new_v4()));
        let legacy_cfg = root.join("SendMe").join("config.json");
        let new_cfg = root.join("OrbitalDrop").join("config.json");
        let legacy_dl = root.join("Downloads").join("SendMe");
        let new_dl = root.join("Downloads").join("OrbitalDrop");
        fs::create_dir_all(legacy_cfg.parent().unwrap()).unwrap();

        let payload = serde_json::json!({
            "device_name": "DESKTOP-TEST",
            "port": 54321,
            "downloads_dir": legacy_dl,
            "pairing_pin": "847291",
            "qr_token": "qr-abc",
            "paired_tokens": ["tok-xyz"],
            "preferred_ip": null,
            "theme_dark": false,
            "paired_device_labels": ["Phone-Test"]
        });
        fs::write(&legacy_cfg, serde_json::to_string(&payload).unwrap()).unwrap();

        let loaded = AppConfig::load_or_create_from(&new_cfg, &legacy_cfg, &new_dl, &legacy_dl)
            .expect("migration succeeds");
        assert_eq!(loaded.pairing_pin, "847291");
        assert!(loaded.paired_tokens.contains("tok-xyz"));
        assert_eq!(loaded.paired_device_labels, vec!["Phone-Test"]);
        assert_eq!(loaded.downloads_dir, new_dl);
        assert!(loaded.theme_dark);
        assert!(new_cfg.exists());
        assert!(new_dl.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn recovers_from_corrupt_main_config_using_bak() {
        let root = std::env::temp_dir().join(format!("od_bak_{}", uuid::Uuid::new_v4()));
        let legacy_cfg = root.join("SendMe").join("config.json");
        let new_cfg = root.join("OrbitalDrop").join("config.json");
        let bak_cfg = root.join("OrbitalDrop").join("config.json.bak");
        let legacy_dl = root.join("Downloads").join("SendMe");
        let new_dl = root.join("Downloads").join("OrbitalDrop");
        fs::create_dir_all(new_cfg.parent().unwrap()).unwrap();
        let valid_bak = serde_json::json!({
            "device_name": "BACKUP-PC",
            "port": 54321,
            "downloads_dir": new_dl,
            "pairing_pin": "654321",
            "qr_token": "qr-bak",
            "paired_tokens": ["kept-tok"],
            "preferred_ip": null
        });
        fs::write(&bak_cfg, serde_json::to_string(&valid_bak).unwrap()).unwrap();
        fs::write(&new_cfg, "{corrupted").unwrap();

        let loaded = AppConfig::load_or_create_from(&new_cfg, &legacy_cfg, &new_dl, &legacy_dl)
            .expect("recovers from bak");
        assert_eq!(loaded.pairing_pin, "654321");
        assert!(loaded.paired_tokens.contains("kept-tok"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn recovers_cleanly_from_corrupt_config_json() {
        let root = std::env::temp_dir().join(format!("od_corrupt_{}", uuid::Uuid::new_v4()));
        let legacy_cfg = root.join("SendMe").join("config.json");
        let new_cfg = root.join("OrbitalDrop").join("config.json");
        let legacy_dl = root.join("Downloads").join("SendMe");
        let new_dl = root.join("Downloads").join("OrbitalDrop");
        fs::create_dir_all(new_cfg.parent().unwrap()).unwrap();
        fs::write(&new_cfg, "{not valid json!!!").unwrap();

        let loaded = AppConfig::load_or_create_from(&new_cfg, &legacy_cfg, &new_dl, &legacy_dl)
            .expect("recovers cleanly");
        assert_eq!(loaded.port, DEFAULT_PORT);
        assert_eq!(loaded.pairing_pin.len(), 6);
        assert_eq!(loaded.downloads_dir, new_dl);
        let _ = fs::remove_dir_all(&root);
    }
}
