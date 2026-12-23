use crate::config::AppConfig;
use crate::util::{detect_lan_interfaces, LanInterface};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, Semaphore};

pub const MAX_CONCURRENT_UPLOADS: usize = 8;
pub const MAX_WS_CLIENTS: usize = 16;
const PAIR_MAX_FAILURES: u32 = 5;
const PAIR_LOCKOUT_SECS: u64 = 60;

/// Constant-time string comparison to avoid timing leaks on PINs and tokens.
pub fn ct_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Clone, Debug, Serialize)]
pub struct SharedFile {
    pub id: String,
    pub name: String,
    pub size: u64,
    #[serde(skip_serializing)]
    pub path: PathBuf,
    #[serde(skip_serializing)]
    pub text_content: Option<String>,
    pub added_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReceivedFile {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub sha256: String,
    pub saved_path: String,
    pub from_ip: String,
    pub source_device: String,
    pub received_at: String,
    #[serde(default)]
    pub pending_approval: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct SentFile {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub sent_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    /// `"rx"` for received payloads/notes, `"tx"` for sent payloads.
    pub direction: String,
    pub name: String,
    pub size: u64,
    pub peer: String,
    #[serde(default)]
    pub saved_path: Option<String>,
    pub at: String,
}

pub const MAX_HISTORY_ENTRIES: usize = 50;

#[derive(Clone, Debug, Serialize)]
pub struct TextSnippet {
    pub id: String,
    pub from: String,
    pub text: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct TransferProgress {
    pub id: String,
    pub direction: String,
    pub name: String,
    pub bytes_done: u64,
    pub total_bytes: u64,
    pub bytes_per_sec: f32,
    pub eta_secs: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type")]
pub enum ServerEvent {
    #[serde(rename = "state_changed")]
    StateChanged,
    #[serde(rename = "push_files")]
    PushFiles { file_ids: Vec<String> },
    #[serde(rename = "progress")]
    Progress { transfer: TransferProgress },
}

#[derive(Clone, Debug, Serialize)]
pub struct PublicStateSnapshot {
    pub device_name: String,
    pub lan_ip: String,
    pub port: u16,
    pub offered_files: Vec<SharedFile>,
    pub received_files: Vec<ReceivedFile>,
    pub messages: Vec<TextSnippet>,
    pub active_transfers: Vec<TransferProgress>,
}

pub struct AppState {
    pub config: RwLock<AppConfig>,
    pub staged_files: RwLock<Vec<SharedFile>>,
    pub offered_files: RwLock<Vec<SharedFile>>,
    pub sent_files: RwLock<Vec<SentFile>>,
    pub received_files: RwLock<Vec<ReceivedFile>>,
    pub messages: RwLock<Vec<TextSnippet>>,
    pub history: RwLock<Vec<HistoryEntry>>,
    pub staging_dir_override: Option<PathBuf>,
    pub history_path_override: Option<PathBuf>,
    pub active_transfers: RwLock<HashMap<String, TransferProgress>>,
    pub activity_log: Mutex<Vec<String>>,
    pub dest_lock: Mutex<()>,
    pub pin_rate_limit: Mutex<HashMap<IpAddr, (u32, Option<Instant>)>>,
    pub upload_sem: Arc<Semaphore>,
    pub ws_sem: Arc<Semaphore>,
    pub last_received_at: Mutex<Option<Instant>>,
    pub last_sent_at: Mutex<Option<Instant>>,
    pub last_rx_rate_bps: Mutex<Option<f32>>,
    pub last_rx_note: Mutex<Option<String>>,
    pub ws_clients: AtomicUsize,
    pub server_bound: AtomicBool,
    pub server_error: RwLock<Option<String>>,
    pub ws_tx: broadcast::Sender<ServerEvent>,
    pub repaint_cb: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
}

impl AppState {
    pub fn new(config: AppConfig) -> Arc<Self> {
        let hist = load_history_from(&AppConfig::history_path());
        Self::new_with_paths(config, None, None, hist)
    }

    #[cfg(test)]
    pub fn new_isolated(
        config: AppConfig,
        staging_dir: PathBuf,
        history_path: PathBuf,
    ) -> Arc<Self> {
        Self::new_with_paths(config, Some(staging_dir), Some(history_path), Vec::new())
    }

    fn new_with_paths(
        config: AppConfig,
        staging_dir_override: Option<PathBuf>,
        history_path_override: Option<PathBuf>,
        initial_history: Vec<HistoryEntry>,
    ) -> Arc<Self> {
        let (ws_tx, _) = broadcast::channel(128);
        Arc::new(Self {
            config: RwLock::new(config),
            staged_files: RwLock::new(Vec::new()),
            offered_files: RwLock::new(Vec::new()),
            sent_files: RwLock::new(Vec::new()),
            received_files: RwLock::new(Vec::new()),
            messages: RwLock::new(Vec::new()),
            history: RwLock::new(initial_history),
            staging_dir_override,
            history_path_override,
            active_transfers: RwLock::new(HashMap::new()),
            activity_log: Mutex::new(vec![format!(
                "[{}] OrbitalDrop initialized",
                Local::now().format("%H:%M:%S")
            )]),
            dest_lock: Mutex::new(()),
            pin_rate_limit: Mutex::new(HashMap::new()),
            upload_sem: Arc::new(Semaphore::new(MAX_CONCURRENT_UPLOADS)),
            ws_sem: Arc::new(Semaphore::new(MAX_WS_CLIENTS)),
            last_received_at: Mutex::new(None),
            last_sent_at: Mutex::new(None),
            last_rx_rate_bps: Mutex::new(None),
            last_rx_note: Mutex::new(None),
            ws_clients: AtomicUsize::new(0),
            server_bound: AtomicBool::new(false),
            server_error: RwLock::new(None),
            ws_tx,
            repaint_cb: Mutex::new(None),
        })
    }

    pub fn staging_dir(&self) -> PathBuf {
        self.staging_dir_override
            .clone()
            .unwrap_or_else(AppConfig::staging_dir)
    }

    pub fn history_path(&self) -> PathBuf {
        self.history_path_override
            .clone()
            .unwrap_or_else(AppConfig::history_path)
    }

    pub fn set_server_listening(&self, port: u16) {
        self.server_bound.store(true, Ordering::Release);
        if let Ok(mut err) = self.server_error.write() {
            *err = None;
        }
        self.log(format!("Server listening on 0.0.0.0:{port}"));
    }

    pub fn set_server_failed(&self, msg: String) {
        self.server_bound.store(false, Ordering::Release);
        if let Ok(mut err) = self.server_error.write() {
            *err = Some(msg.clone());
        }
        self.log(msg);
    }

    pub fn is_server_listening(&self) -> bool {
        self.server_bound.load(Ordering::Acquire)
    }

    pub fn server_error_message(&self) -> Option<String> {
        self.server_error.read().ok().and_then(|g| g.clone())
    }

    pub fn set_repaint_callback(&self, cb: Box<dyn Fn() + Send + Sync>) {
        if let Ok(mut guard) = self.repaint_cb.lock() {
            *guard = Some(cb);
        }
    }

    pub fn trigger_repaint(&self) {
        if let Ok(guard) = self.repaint_cb.lock() {
            if let Some(cb) = guard.as_ref() {
                cb();
            }
        }
    }

    pub fn notify_change(&self) {
        let _ = self.ws_tx.send(ServerEvent::StateChanged);
        self.trigger_repaint();
    }

    pub fn log(&self, msg: impl Into<String>) {
        let line = format!("[{}] {}", Local::now().format("%H:%M:%S"), msg.into());
        if let Ok(mut logs) = self.activity_log.lock() {
            logs.insert(0, line);
            logs.truncate(80);
        }
        self.trigger_repaint();
    }

    pub fn active_lan_ip(&self) -> (String, Vec<LanInterface>) {
        let ifaces = detect_lan_interfaces();
        let preferred = self
            .config
            .read()
            .ok()
            .and_then(|c| c.preferred_ip.clone());

        if let Some(pref) = preferred {
            if ifaces.iter().any(|i| i.ip.to_string() == pref) {
                return (pref, ifaces);
            }
        }

        let ip = ifaces
            .first()
            .map(|i| i.ip.to_string())
            .unwrap_or_else(|| "127.0.0.1".to_string());
        (ip, ifaces)
    }

    pub fn connect_url(&self) -> String {
        let (ip, _) = self.active_lan_ip();
        let cfg = self.config.read().expect("config lock");
        format!("http://{}:{}/?token={}", ip, cfg.port, cfg.qr_token)
    }

    pub fn base_url(&self) -> String {
        let (ip, _) = self.active_lan_ip();
        let cfg = self.config.read().expect("config lock");
        format!("http://{}:{}", ip, cfg.port)
    }

    pub fn is_valid_token(&self, token: &str) -> bool {
        if token.is_empty() {
            return false;
        }
        let cfg = self.config.read().expect("config lock");
        if ct_eq(&cfg.qr_token, token) {
            return true;
        }
        cfg.paired_tokens.iter().any(|t| ct_eq(t, token))
    }

    /// Checks whether `ip` is currently locked out after repeated failed pairing attempts.
    pub fn check_pair_cooldown(&self, ip: IpAddr) -> Option<u64> {
        let mut map = self.pin_rate_limit.lock().expect("pin limit lock");
        if let Some((_, Some(until))) = map.get(&ip).copied() {
            let now = Instant::now();
            if until > now {
                return Some((until - now).as_secs().max(1));
            }
            map.remove(&ip);
        }
        None
    }

    pub fn record_pair_failure(&self, ip: IpAddr) {
        let mut map = self.pin_rate_limit.lock().expect("pin limit lock");
        if map.len() > 512 {
            let now = Instant::now();
            map.retain(|_, (_, until)| until.map(|u| u > now).unwrap_or(true));
        }
        let entry = map.entry(ip).or_insert((0, None));
        entry.0 = entry.0.saturating_add(1);
        if entry.0 >= PAIR_MAX_FAILURES {
            entry.1 = Some(Instant::now() + Duration::from_secs(PAIR_LOCKOUT_SECS));
        }
    }

    pub fn clear_pair_failures(&self, ip: IpAddr) {
        let mut map = self.pin_rate_limit.lock().expect("pin limit lock");
        map.remove(&ip);
    }

    pub fn add_staged_files(&self, paths: Vec<PathBuf>) -> usize {
        let mut added = 0usize;
        if let Ok(mut list) = self.staged_files.write() {
            for path in paths {
                if !path.is_file() || list.iter().any(|f| f.path == path) {
                    continue;
                }
                let Ok(meta) = std::fs::metadata(&path) else {
                    continue;
                };
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("file")
                    .to_string();
                list.push(SharedFile {
                    id: uuid::Uuid::new_v4().to_string(),
                    name,
                    size: meta.len(),
                    path,
                    text_content: None,
                    added_at: Local::now().format("%H:%M:%S").to_string(),
                });
                added += 1;
            }
        }
        if added > 0 {
            self.trigger_repaint();
        }
        added
    }

    /// Stages a text note or URL inside `PAYLOAD STAGING` without transmitting until `LAUNCH`.
    pub fn add_staged_text(&self, raw_text: String) -> bool {
        let trimmed = raw_text.trim().to_string();
        if trimmed.is_empty() {
            return false;
        }
        let preview_chars: String = trimmed.chars().take(26).collect();
        let preview = if trimmed.chars().count() > 26 {
            format!("Note: {preview_chars}...")
        } else {
            format!("Note: {preview_chars}")
        };
        if let Ok(mut list) = self.staged_files.write() {
            if list
                .iter()
                .any(|f| f.text_content.as_deref() == Some(trimmed.as_str()))
            {
                return false;
            }
            list.push(SharedFile {
                id: uuid::Uuid::new_v4().to_string(),
                name: preview,
                size: trimmed.len() as u64,
                path: PathBuf::new(),
                text_content: Some(trimmed),
                added_at: Local::now().format("%H:%M:%S").to_string(),
            });
        }
        self.trigger_repaint();
        true
    }

    pub fn remove_staged_file(&self, id: &str) {
        if let Ok(mut list) = self.staged_files.write() {
            list.retain(|f| f.id != id);
        }
        self.trigger_repaint();
    }

    pub fn clear_staged_files(&self) {
        if let Ok(mut list) = self.staged_files.write() {
            list.clear();
        }
        self.trigger_repaint();
    }

    /// Clears completed `LAUNCHED` confirmations from the Transit view without cancelling `offered_files` or `history`.
    pub fn clear_sent_files(&self) -> usize {
        let cleared = if let Ok(mut sent) = self.sent_files.write() {
            let n = sent.len();
            sent.clear();
            n
        } else {
            0
        };
        if cleared > 0 {
            self.trigger_repaint();
        }
        cleared
    }

    /// Moves staged files into `offered_files`, transmits staged text notes, and notifies phone clients.
    pub fn dispatch_staged_files(&self) -> (usize, usize) {
        let staged: Vec<SharedFile> = {
            let mut lock = self.staged_files.write().expect("staged lock");
            std::mem::take(&mut *lock)
        };
        if staged.is_empty() {
            return (0, 0);
        }
        let mut pushed_ids = Vec::new();
        let mut text_notes = Vec::new();
        {
            let mut offered = self.offered_files.write().expect("offered lock");
            for f in staged {
                if let Some(txt) = f.text_content {
                    text_notes.push((f.id, txt));
                    continue;
                }
                pushed_ids.push(f.id.clone());
                if let Some(pos) = offered.iter().position(|o| o.path == f.path) {
                    offered[pos] = f;
                } else {
                    offered.push(f);
                }
            }
        }
        let note_count = text_notes.len();
        let peer = self
            .config
            .read()
            .ok()
            .and_then(|c| c.paired_device_labels.first().cloned())
            .unwrap_or_else(|| "PEER".to_string());
        for (id, txt) in text_notes {
            let preview: String = txt.chars().take(40).collect();
            let size = txt.len() as u64;
            self.add_text("PC", txt);
            self.push_history(HistoryEntry {
                id,
                direction: "tx".to_string(),
                name: format!("Note: {preview}"),
                size,
                peer: peer.clone(),
                saved_path: None,
                at: Local::now().format("%H:%M:%S").to_string(),
            });
        }
        let count = pushed_ids.len() + note_count;
        let clients = self.ws_clients.load(Ordering::Relaxed);
        self.record_sent_pulse();
        self.log(format!("Launched {count} payload(s) to target"));
        self.notify_change();
        if clients > 0 && !pushed_ids.is_empty() {
            let _ = self.ws_tx.send(ServerEvent::PushFiles {
                file_ids: pushed_ids,
            });
        }
        (count, clients)
    }

    #[allow(dead_code)]
    pub fn add_offered_files(&self, paths: Vec<PathBuf>) -> usize {
        let mut added_ids = Vec::new();
        {
            let mut list = self.offered_files.write().expect("offered lock");
            for path in paths {
                if !path.is_file() {
                    continue;
                }
                if list.iter().any(|f| f.path == path) {
                    continue;
                }
                let Ok(meta) = std::fs::metadata(&path) else {
                    continue;
                };
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("file")
                    .to_string();
                let id = uuid::Uuid::new_v4().to_string();
                list.push(SharedFile {
                    id: id.clone(),
                    name,
                    size: meta.len(),
                    path,
                    text_content: None,
                    added_at: Local::now().format("%H:%M:%S").to_string(),
                });
                added_ids.push(id);
            }
        }
        let added = added_ids.len();
        if added > 0 {
            self.log(format!("Queued {added} file(s) for phone"));
            self.notify_change();
            if self.ws_clients.load(Ordering::Relaxed) > 0 {
                let _ = self.ws_tx.send(ServerEvent::PushFiles {
                    file_ids: added_ids,
                });
            }
        }
        added
    }

    #[allow(dead_code)]
    pub fn push_offered_files(&self, ids: Option<Vec<String>>) -> usize {
        let file_ids = ids.unwrap_or_else(|| {
            self.offered_files
                .read()
                .expect("offered lock")
                .iter()
                .map(|f| f.id.clone())
                .collect()
        });
        if file_ids.is_empty() {
            return 0;
        }
        let clients = self.ws_clients.load(Ordering::Relaxed);
        let count = file_ids.len();
        self.notify_change();
        let _ = self.ws_tx.send(ServerEvent::PushFiles { file_ids });
        if clients > 0 {
            self.log(format!("Pushed {count} file(s) to connected phone"));
        }
        clients
    }

    #[allow(dead_code)]
    pub fn clear_offered_files(&self) {
        if let Ok(mut list) = self.offered_files.write() {
            list.clear();
        }
        self.notify_change();
    }

    pub fn resolve_source_device(&self, explicit: Option<&str>, fallback_ip: &str) -> String {
        if let Some(clean) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
            return clean.to_string();
        }
        if let Ok(cfg) = self.config.read() {
            if let Some(lbl) = cfg.paired_device_labels.first() {
                let trimmed = lbl.trim();
                if !trimmed.is_empty() && trimmed != "Android Phone" {
                    return trimmed.to_string();
                }
            }
        }
        fallback_ip.to_string()
    }

    pub fn record_received_pulse(&self, rate_bps: Option<f32>) {
        if let Ok(mut guard) = self.last_received_at.lock() {
            *guard = Some(Instant::now());
        }
        if let Some(r) = rate_bps.filter(|v| *v > 0.0 && v.is_finite()) {
            if let Ok(mut g) = self.last_rx_rate_bps.lock() {
                *g = Some(r);
            }
        }
        self.trigger_repaint();
    }

    pub fn record_sent_pulse(&self) {
        if let Ok(mut guard) = self.last_sent_at.lock() {
            *guard = Some(Instant::now());
        }
        self.trigger_repaint();
    }

    pub fn record_sent_file(&self, id: &str, name: String, size: u64) {
        let sent_at = Local::now().format("%H:%M:%S").to_string();
        if let Ok(mut sent) = self.sent_files.write() {
            sent.insert(
                0,
                SentFile {
                    id: id.to_string(),
                    name: name.clone(),
                    size,
                    sent_at: sent_at.clone(),
                },
            );
            sent.truncate(100);
        }
        let peer = self
            .config
            .read()
            .ok()
            .and_then(|c| c.paired_device_labels.first().cloned())
            .unwrap_or_else(|| "PEER".to_string());
        self.push_history(HistoryEntry {
            id: id.to_string(),
            direction: "tx".to_string(),
            name: name.clone(),
            size,
            peer,
            saved_path: None,
            at: sent_at,
        });
        self.record_sent_pulse();
        self.log(format!("Sent '{name}' to target"));
        self.trigger_repaint();
    }

    pub fn push_history(&self, entry: HistoryEntry) {
        let snapshot = if let Ok(mut hist) = self.history.write() {
            hist.retain(|h| !(h.id == entry.id && h.direction == entry.direction));
            hist.insert(0, entry);
            hist.truncate(MAX_HISTORY_ENTRIES);
            Some(hist.clone())
        } else {
            None
        };
        if let Some(items) = snapshot {
            save_history_to(&self.history_path(), &items);
        }
    }

    pub fn clear_history(&self) {
        if let Ok(mut hist) = self.history.write() {
            hist.clear();
        }
        save_history_to(&self.history_path(), &[]);
        self.log("Cleared mission history (files kept on disk)");
        self.trigger_repaint();
    }

    /// Moves completed (non-pending) inbox items and notes into metadata-only `history`.
    /// Pending approval items are ALWAYS kept visible so staged payloads are never orphaned on disk.
    pub fn archive_completed_inbox(&self) -> usize {
        let mut to_archive = Vec::new();
        let mut archived = 0usize;
        if let Ok(mut recv) = self.received_files.write() {
            let mut keep = Vec::with_capacity(recv.len());
            for item in recv.drain(..) {
                if item.pending_approval {
                    keep.push(item);
                } else {
                    archived += 1;
                    to_archive.push(HistoryEntry {
                        id: item.id,
                        direction: "rx".to_string(),
                        name: item.name,
                        size: item.size,
                        peer: item.source_device,
                        saved_path: Some(item.saved_path),
                        at: item.received_at,
                    });
                }
            }
            *recv = keep;
        }
        if let Ok(mut msgs) = self.messages.write() {
            for m in msgs.drain(..) {
                archived += 1;
                let preview: String = m.text.chars().take(48).collect();
                to_archive.push(HistoryEntry {
                    id: m.id,
                    direction: if m.from == "PC" { "tx" } else { "rx" }.to_string(),
                    name: format!("Note: {preview}"),
                    size: m.text.len() as u64,
                    peer: m.from,
                    saved_path: None,
                    at: m.created_at,
                });
            }
        }
        if !to_archive.is_empty() {
            let snapshot = if let Ok(mut hist) = self.history.write() {
                for entry in to_archive.into_iter().rev() {
                    hist.retain(|h| !(h.id == entry.id && h.direction == entry.direction));
                    hist.insert(0, entry);
                }
                hist.truncate(MAX_HISTORY_ENTRIES);
                Some(hist.clone())
            } else {
                None
            };
            if let Some(items) = snapshot {
                save_history_to(&self.history_path(), &items);
            }
            self.notify_change();
        }
        archived
    }

    pub fn approve_all_pending(&self) -> (Vec<String>, Option<String>) {
        let ids: Vec<String> = self
            .received_files
            .read()
            .ok()
            .map(|list| {
                list.iter()
                    .filter(|r| r.pending_approval)
                    .map(|r| r.id.clone())
                    .collect()
            })
            .unwrap_or_default();
        let mut accepted = Vec::new();
        let mut first_err = None;
        for id in ids {
            match self.approve_pending_file(&id) {
                Ok(name) => accepted.push(name),
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
        (accepted, first_err)
    }

    /// Migrates legacy `<downloads_dir>\.pending\` payloads into private `staging_dir()`,
    /// removes empty bogus directories left by earlier bugs, and re-surfaces real staged files.
    pub fn load_or_migrate_staging(&self) {
        let downloads_dir = self
            .config
            .read()
            .map(|c| c.downloads_dir.clone())
            .unwrap_or_else(|_| PathBuf::from("."));
        let staging = self.staging_dir();
        let _ = std::fs::create_dir_all(&staging);

        let legacy_pending = downloads_dir.join(".pending");
        if legacy_pending.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&legacy_pending) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with(".orbitaldrop_") && name.ends_with(".part") {
                            let _ = std::fs::remove_file(&path);
                            continue;
                        }
                        let dest = crate::util::unique_dest_path(&staging, &name);
                        let _ = move_file_safe(&path, &dest);
                    } else if path.is_dir() {
                        // remove_dir only succeeds when empty — safe cleanup of bogus empty dirs.
                        let _ = std::fs::remove_dir(&path);
                    }
                }
            }
            // Removes `.pending` itself once empty so Downloads\OrbitalDrop stays spotless.
            let _ = std::fs::remove_dir(&legacy_pending);
        }

        // Surface any real files waiting in private staging so nothing sent is ever silently lost.
        let mut recovered = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&staging) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    let _ = std::fs::remove_dir(&path);
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with(".orbitaldrop_") && name.ends_with(".part") {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                let path_str = path.display().to_string();
                let already_listed = self
                    .received_files
                    .read()
                    .map(|list| list.iter().any(|r| r.saved_path == path_str))
                    .unwrap_or(false);
                if !already_listed {
                    recovered.push(ReceivedFile {
                        id: uuid::Uuid::new_v4().to_string(),
                        name,
                        size,
                        sha256: String::new(),
                        saved_path: path_str,
                        from_ip: "staged".to_string(),
                        source_device: "Queued".to_string(),
                        received_at: Local::now().format("%H:%M:%S").to_string(),
                        pending_approval: true,
                    });
                }
            }
        }
        if !recovered.is_empty() {
            let count = recovered.len();
            if let Ok(mut recv) = self.received_files.write() {
                for item in recovered {
                    recv.insert(0, item);
                }
                recv.truncate(100);
            }
            self.log(format!("Restored {count} pending payload(s) from staging"));
            self.notify_change();
        }
    }

    #[allow(dead_code)]
    pub fn remove_offered_file(&self, id: &str) {
        if let Ok(mut list) = self.offered_files.write() {
            list.retain(|f| f.id != id);
        }
        self.notify_change();
    }

    pub fn add_text(&self, from: &str, text: String) {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if let Ok(mut msgs) = self.messages.write() {
            msgs.insert(
                0,
                TextSnippet {
                    id: uuid::Uuid::new_v4().to_string(),
                    from: from.to_string(),
                    text: trimmed.clone(),
                    created_at: Local::now().format("%H:%M:%S").to_string(),
                },
            );
            msgs.truncate(50);
        }
        self.log(format!("Note from {from} ({} chars)", trimmed.len()));
        if from != "PC" {
            if let Ok(mut note) = self.last_rx_note.lock() {
                *note = Some(trimmed);
            }
            self.record_received_pulse(None);
        }
        self.notify_change();
    }

    pub fn approve_pending_file(&self, id: &str) -> Result<String, String> {
        let (part_path, target_name, downloads_dir) = {
            let recv = self.received_files.read().map_err(|_| "lock poisoned")?;
            let Some(item) = recv.iter().find(|r| r.id == id && r.pending_approval) else {
                return Err("Pending item not found".to_string());
            };
            let dl = self
                .config
                .read()
                .map_err(|_| "config lock")?
                .downloads_dir
                .clone();
            (PathBuf::from(&item.saved_path), item.name.clone(), dl)
        };
        if !part_path.exists() {
            return Err("Staged payload missing on disk".to_string());
        }
        std::fs::create_dir_all(&downloads_dir).map_err(|e| e.to_string())?;
        let final_path = {
            let _lock = self.dest_lock.lock().map_err(|_| "dest lock")?;
            let dest = crate::util::unique_dest_path(&downloads_dir, &target_name);
            move_file_safe(&part_path, &dest).map_err(|e| e.to_string())?;
            dest
        };
        let final_name = final_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&target_name)
            .to_string();
        let mut hist_entry = None;
        if let Ok(mut recv) = self.received_files.write() {
            if let Some(entry) = recv.iter_mut().find(|r| r.id == id) {
                entry.name = final_name.clone();
                entry.saved_path = final_path.display().to_string();
                entry.pending_approval = false;
                hist_entry = Some(HistoryEntry {
                    id: entry.id.clone(),
                    direction: "rx".to_string(),
                    name: final_name.clone(),
                    size: entry.size,
                    peer: entry.source_device.clone(),
                    saved_path: Some(entry.saved_path.clone()),
                    at: entry.received_at.clone(),
                });
            }
        }
        if let Some(h) = hist_entry {
            self.push_history(h);
        }
        self.log(format!("Accepted '{final_name}' into Drop Bay"));
        self.notify_change();
        Ok(final_name)
    }

    pub fn reject_pending_file(&self, id: &str) {
        let mut remove_path: Option<PathBuf> = None;
        if let Ok(mut recv) = self.received_files.write() {
            if let Some(pos) = recv.iter().position(|r| r.id == id && r.pending_approval) {
                let removed = recv.remove(pos);
                remove_path = Some(PathBuf::from(removed.saved_path));
            }
        }
        if let Some(p) = remove_path {
            let _ = std::fs::remove_file(p);
        }
        self.log("Aborted incoming payload");
        self.notify_change();
    }

    /// Declines and removes every pending payload from staging (never touches saved Drop Bay files).
    pub fn reject_all_pending(&self) -> usize {
        let mut paths = Vec::new();
        if let Ok(mut recv) = self.received_files.write() {
            let mut keep = Vec::with_capacity(recv.len());
            for item in recv.drain(..) {
                if item.pending_approval {
                    paths.push(PathBuf::from(item.saved_path));
                } else {
                    keep.push(item);
                }
            }
            *recv = keep;
        }
        let dropped = paths.len();
        for p in paths {
            let _ = std::fs::remove_file(p);
        }
        if dropped > 0 {
            self.log(format!("Dropped {dropped} pending payload(s)"));
            self.notify_change();
        }
        dropped
    }

    pub fn upsert_transfer(&self, tp: TransferProgress) {
        if let Ok(mut map) = self.active_transfers.write() {
            map.insert(tp.id.clone(), tp.clone());
        }
        let _ = self.ws_tx.send(ServerEvent::Progress { transfer: tp });
        self.trigger_repaint();
    }

    pub fn finish_transfer(&self, id: &str) {
        if let Ok(mut map) = self.active_transfers.write() {
            map.remove(id);
        }
        self.notify_change();
    }

    pub fn snapshot(&self) -> PublicStateSnapshot {
        let (lan_ip, _) = self.active_lan_ip();
        let cfg = self.config.read().expect("config lock");
        PublicStateSnapshot {
            device_name: cfg.device_name.clone(),
            lan_ip,
            port: cfg.port,
            offered_files: self.offered_files.read().expect("offered").clone(),
            received_files: self.received_files.read().expect("received").clone(),
            messages: self.messages.read().expect("messages").clone(),
            active_transfers: self
                .active_transfers
                .read()
                .expect("transfers")
                .values()
                .cloned()
                .collect(),
        }
    }
}

/// Renames within the same volume, falling back to verified copy + fsync + delete across drives.
pub fn move_file_safe(src: &std::path::Path, dest: &std::path::Path) -> std::io::Result<()> {
    match std::fs::rename(src, dest) {
        Ok(()) => Ok(()),
        Err(e) => {
            // Fallback for cross-volume moves (e.g. C:\ staging -> D:\ Downloads).
            let src_len = std::fs::metadata(src)?.len();
            let copied = std::fs::copy(src, dest);
            match copied {
                Ok(n) if n == src_len => {
                    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(dest) {
                        let _ = f.sync_all();
                    }
                    std::fs::remove_file(src)?;
                    Ok(())
                }
                Ok(_) => {
                    let _ = std::fs::remove_file(dest);
                    Err(std::io::Error::new(
                        std::io::ErrorKind::WriteZero,
                        "Cross-drive move byte count mismatch",
                    ))
                }
                Err(_) => {
                    let _ = std::fs::remove_file(dest);
                    Err(e)
                }
            }
        }
    }
}

fn load_history_from(path: &std::path::Path) -> Vec<HistoryEntry> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut items: Vec<HistoryEntry> = serde_json::from_str(&raw).unwrap_or_default();
    items.truncate(MAX_HISTORY_ENTRIES);
    items
}

fn save_history_to(path: &std::path::Path, items: &[HistoryEntry]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let Ok(json) = serde_json::to_string_pretty(items) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, json).is_ok() {
        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&tmp) {
            let _ = f.sync_all();
        }
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        let _ = std::fs::rename(&tmp, path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use std::collections::HashSet;

    fn mk_state(root: &std::path::Path) -> Arc<AppState> {
        let dl = root.join("downloads");
        let st = root.join("staging");
        let hist = root.join("history.json");
        std::fs::create_dir_all(&dl).unwrap();
        let cfg = AppConfig {
            device_name: "TERRA-1".to_string(),
            port: 54321,
            downloads_dir: dl,
            pairing_pin: "123456".to_string(),
            qr_token: "tok".to_string(),
            paired_tokens: HashSet::new(),
            preferred_ip: None,
            theme_dark: true,
            paired_device_labels: vec!["LUNA-1".to_string()],
            auto_accept: false,
            auto_switch_retrieve: true,
            auto_clear_done: true,
            auto_copy_notes: false,
            launch_on_login: false,
            ble_beacon_enabled: false,
        };
        AppState::new_isolated(cfg, st, hist)
    }

    #[test]
    fn migrates_legacy_pending_and_removes_empty_bogus_dir() {
        let root = std::env::temp_dir().join(format!("od_mig_{}", uuid::Uuid::new_v4()));
        let state = mk_state(&root);
        let legacy = root.join("downloads").join(".pending");
        std::fs::create_dir_all(legacy.join("fake_dir.png")).unwrap();
        std::fs::write(legacy.join("shot.png"), b"pngbytes").unwrap();

        state.load_or_migrate_staging();

        assert!(!legacy.exists(), "empty legacy .pending should be removed");
        assert!(root.join("staging").join("shot.png").is_file());
        {
            let recv = state.received_files.read().unwrap();
            assert_eq!(recv.len(), 1);
            assert!(recv[0].pending_approval);
            assert_eq!(recv[0].name, "shot.png");
        }

        let (ok, err) = state.approve_all_pending();
        assert!(err.is_none());
        assert_eq!(ok, vec!["shot.png"]);
        assert!(root.join("downloads").join("shot.png").is_file());
        assert!(!root.join("staging").join("shot.png").exists());
        assert_eq!(state.history.read().unwrap().len(), 1);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn archive_keeps_pending_and_records_completed_metadata_only() {
        let root = std::env::temp_dir().join(format!("od_arc_{}", uuid::Uuid::new_v4()));
        let state = mk_state(&root);
        let saved_file = root.join("downloads").join("done.txt");
        std::fs::write(&saved_file, b"ok").unwrap();
        {
            let mut recv = state.received_files.write().unwrap();
            recv.push(ReceivedFile {
                id: "p1".into(),
                name: "wait.txt".into(),
                size: 4,
                sha256: String::new(),
                saved_path: root.join("staging").join("wait.txt").display().to_string(),
                from_ip: "127.0.0.1".into(),
                source_device: "LUNA-1".into(),
                received_at: "10:00:00".into(),
                pending_approval: true,
            });
            recv.push(ReceivedFile {
                id: "d1".into(),
                name: "done.txt".into(),
                size: 2,
                sha256: String::new(),
                saved_path: saved_file.display().to_string(),
                from_ip: "127.0.0.1".into(),
                source_device: "LUNA-1".into(),
                received_at: "10:01:00".into(),
                pending_approval: false,
            });
        }
        let n = state.archive_completed_inbox();
        assert_eq!(n, 1);
        assert_eq!(state.received_files.read().unwrap().len(), 1);
        assert_eq!(state.received_files.read().unwrap()[0].id, "p1");
        assert!(saved_file.exists(), "archiving must never delete files");
        assert_eq!(state.history.read().unwrap().len(), 1);

        state.clear_history();
        assert!(state.history.read().unwrap().is_empty());
        assert!(saved_file.exists(), "clearing history must never delete files");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn staged_text_waits_for_dispatch_and_reject_all_drops_only_pending() {
        let root = std::env::temp_dir().join(format!("od_st_{}", uuid::Uuid::new_v4()));
        let state = mk_state(&root);
        let staged_file = root.join("staging").join("drop_me.png");
        let saved_file = root.join("downloads").join("keep.png");
        std::fs::create_dir_all(root.join("staging")).unwrap();
        std::fs::write(&staged_file, b"tmp").unwrap();
        std::fs::write(&saved_file, b"keep").unwrap();

        assert!(state.add_staged_text("https://orbitaldrop.local".into()));
        assert!(!state.add_staged_text("https://orbitaldrop.local".into()));
        assert_eq!(state.staged_files.read().unwrap().len(), 1);
        assert!(state.messages.read().unwrap().is_empty(), "must not transmit before LAUNCH");

        let (count, _) = state.dispatch_staged_files();
        assert_eq!(count, 1);
        assert!(state.staged_files.read().unwrap().is_empty());
        assert!(state.offered_files.read().unwrap().is_empty(), "notes must not enter file offers");
        assert_eq!(state.messages.read().unwrap().len(), 1);
        assert_eq!(state.history.read().unwrap().len(), 1);

        {
            let mut recv = state.received_files.write().unwrap();
            recv.push(ReceivedFile {
                id: "pend".into(),
                name: "drop_me.png".into(),
                size: 3,
                sha256: String::new(),
                saved_path: staged_file.display().to_string(),
                from_ip: "127.0.0.1".into(),
                source_device: "LUNA-1".into(),
                received_at: "12:00:00".into(),
                pending_approval: true,
            });
            recv.push(ReceivedFile {
                id: "done".into(),
                name: "keep.png".into(),
                size: 4,
                sha256: String::new(),
                saved_path: saved_file.display().to_string(),
                from_ip: "127.0.0.1".into(),
                source_device: "LUNA-1".into(),
                received_at: "12:00:01".into(),
                pending_approval: false,
            });
        }
        assert_eq!(state.reject_all_pending(), 1);
        assert!(!staged_file.exists());
        assert!(saved_file.exists());
        assert_eq!(state.received_files.read().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn clear_sent_files_keeps_offered_and_history_intact() {
        let root = std::env::temp_dir().join(format!("od_sent_{}", uuid::Uuid::new_v4()));
        let state = mk_state(&root);
        let offered_path = root.join("queued.txt");
        std::fs::write(&offered_path, b"hello").unwrap();
        state.add_offered_files(vec![offered_path.clone()]);
        state.record_sent_file("s1", "done.png".into(), 2048);

        assert_eq!(state.sent_files.read().unwrap().len(), 1);
        assert_eq!(state.history.read().unwrap().len(), 1);
        assert_eq!(state.offered_files.read().unwrap().len(), 1);

        assert_eq!(state.clear_sent_files(), 1);
        assert!(state.sent_files.read().unwrap().is_empty());
        assert_eq!(state.offered_files.read().unwrap().len(), 1);
        assert_eq!(state.history.read().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }
}
