use crate::ble_beacon::{
    BleBeaconHandle, BleBeaconStatus, FLAG_HOST_LISTENING, FLAG_HOTSPOT_ACTIVE,
};
use crate::firewall::{check_firewall_rule, request_allow_firewall, FirewallStatus};
use crate::galaxy_qr::{
    palette_accents_for_seed, random_galaxy_seed, render_galaxy_backdrop, render_galaxy_qr,
};
use crate::orbital_cloud::{render_orbital_cloud, ORB_RADIUS_FRAC};
use crate::orbital_icons::{paint_orbital_icon, paint_orbital_icon_animated, OrbitalIcon};
use crate::hotspot::{query_hotspot_status, set_hotspot_enabled, HotspotInfo};
use crate::single_instance::{bring_hwnd_to_front, SingleInstanceGuard};
use crate::state::AppState;
use crate::util::format_bytes;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect,
    Sense, Stroke, TextStyle, Vec2,
};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PopoverTab {
    Retrieve,
    Transit,
    Control,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OrbitalStage {
    Staged,
    Orbit,
    Deploy,
    Return,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RetrieveCapsuleMode {
    SkyStandby,
    PendingHold,
    Entry,
    ChuteDeploy,
    ChuteDescend,
    Touchdown,
    Secured,
}

/// Pure mission-logic classifier for `ORBITAL-RX` descent capsule (tested directly!).
/// Never shows the capsule landed before a payload has actually arrived/saved.
pub fn retrieve_capsule_mode(
    active: bool,
    progress: f32,
    has_pending: bool,
    has_saved: bool,
) -> RetrieveCapsuleMode {
    let p = progress.clamp(0.0, 1.0);
    if active {
        if p < 0.34 {
            RetrieveCapsuleMode::Entry
        } else if p < 0.48 {
            RetrieveCapsuleMode::ChuteDeploy
        } else if p < 0.90 {
            RetrieveCapsuleMode::ChuteDescend
        } else {
            RetrieveCapsuleMode::Touchdown
        }
    } else if has_pending {
        RetrieveCapsuleMode::PendingHold
    } else if has_saved {
        RetrieveCapsuleMode::Secured
    } else {
        RetrieveCapsuleMode::SkyStandby
    }
}

/// Maps real transfer progress (0.0..=1.0) and dispatch pulse elapsed seconds onto the 4-stage strip.
pub fn orbital_stage_from_progress(progress: f32, active: bool, pulse_secs: Option<f32>) -> OrbitalStage {
    if active {
        if progress < 0.16 {
            OrbitalStage::Staged
        } else if progress < 0.50 {
            OrbitalStage::Orbit
        } else if progress < 0.76 {
            OrbitalStage::Deploy
        } else {
            OrbitalStage::Return
        }
    } else if let Some(t) = pulse_secs {
        let p = (t / 6.8).clamp(0.0, 1.0);
        if t >= 6.8 {
            OrbitalStage::Staged
        } else if p < 0.16 {
            OrbitalStage::Staged
        } else if p < 0.50 {
            OrbitalStage::Orbit
        } else if p < 0.76 {
            OrbitalStage::Deploy
        } else {
            OrbitalStage::Return
        }
    } else {
        OrbitalStage::Staged
    }
}

fn ease_in_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) * 0.5
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

#[derive(Clone, Copy)]
struct Palette {
    bay: Color32,
    shell: Color32,
    bar: Color32,
    card: Color32,
    well: Color32,
    tile: Color32,
    border: Color32,
    tile_border: Color32,
    text: Color32,
    muted: Color32,
    subtle: Color32,
    orange: Color32,
    cyan: Color32,
    green: Color32,
    amber: Color32,
    purple: Color32,
    error: Color32,
    error_bg: Color32,
}

impl Palette {
    fn orbital() -> Self {
        Self {
            bay: Color32::from_rgb(6, 9, 15),
            shell: Color32::from_rgb(11, 14, 20),
            bar: Color32::from_rgb(7, 10, 15),
            card: Color32::from_rgb(13, 19, 31),
            well: Color32::from_rgb(7, 11, 18),
            tile: Color32::from_rgb(18, 23, 34),
            border: Color32::from_rgb(30, 37, 50),
            tile_border: Color32::from_rgb(34, 43, 59),
            text: Color32::from_rgb(244, 246, 250),
            muted: Color32::from_rgb(138, 150, 170),
            subtle: Color32::from_rgb(138, 150, 170),
            orange: Color32::from_rgb(255, 90, 31),
            cyan: Color32::from_rgb(56, 189, 248),
            green: Color32::from_rgb(34, 197, 94),
            amber: Color32::from_rgb(245, 158, 11),
            purple: Color32::from_rgb(192, 132, 252),
            error: Color32::from_rgb(248, 113, 113),
            error_bg: Color32::from_rgb(48, 16, 18),
        }
    }
}

pub struct SendMeApp {
    state: Arc<AppState>,
    logo_texture: Option<egui::TextureHandle>,
    qr_texture: Option<egui::TextureHandle>,
    qr_nebula_texture: Option<egui::TextureHandle>,
    cloud_texture: Option<egui::TextureHandle>,
    cloud_cached_key: String,
    cloud_palette_name: &'static str,
    cloud_accent: Color32,
    cloud_accent2: Color32,
    qr_mode_classic: bool,
    qr_cached_url: String,
    qr_galaxy_seed: u64,
    qr_cached_seed: u64,
    qr_galaxy_name: &'static str,
    note_draft: String,
    show_text_composer: bool,
    log_expanded: bool,
    show_qr_modal: bool,
    show_history_modal: bool,
    native_ppp: f32,
    device_name_draft: String,
    was_rx_active: bool,
    firewall_status: FirewallStatus,
    status_banner: String,
    status_banner_at: Option<Instant>,
    status_is_error: bool,
    active_tab: PopoverTab,
    always_on_top: bool,
    quitting: Arc<AtomicBool>,
    launch_pulse_at: Option<Instant>,
    last_launched_colors: Vec<Color32>,
    retrieve_pulse_at: Option<Instant>,
    usb_bridged: Arc<AtomicBool>,
    wake_requested: Arc<AtomicBool>,
    tray_banner: Arc<Mutex<Option<String>>>,
    adb_wake_tx: Option<Sender<()>>,
    hotspot: Arc<Mutex<HotspotInfo>>,
    hotspot_busy: Arc<AtomicBool>,
    ble_beacon: Arc<BleBeaconHandle>,
    ble_nonce: u32,
    _instance_guard: Option<Arc<SingleInstanceGuard>>,
    hwnd: Option<isize>,
    _tray: Option<TrayIcon>,
}

impl SendMeApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        state: Arc<AppState>,
        instance_guard: Option<Arc<SingleInstanceGuard>>,
    ) -> Self {
        setup_fonts(&cc.egui_ctx);

        let ctx_clone = cc.egui_ctx.clone();
        state.set_repaint_callback(Box::new(move || {
            ctx_clone.request_repaint();
        }));

        let port = state.config.read().expect("config").port;
        let initial_alias = state.config.read().expect("config").device_name.clone();
        apply_theme(&cc.egui_ctx, Palette::orbital());

        let hwnd = extract_win32_hwnd(cc);
        let native_ppp = hwnd
            .and_then(query_hwnd_dpi_scale)
            .unwrap_or_else(|| cc.egui_ctx.pixels_per_point().max(1.0));
        if let Some(h) = hwnd {
            apply_win11_rounded_style(h);
            install_aspect_lock_subclass(h);
            if let Some(ref guard) = instance_guard {
                guard.record_hwnd(h);
            }
        }

        let firewall_status = check_firewall_rule(port);

        let id_open = MenuId::new("open");
        let id_folder = MenuId::new("folder");
        let id_copy = MenuId::new("copy");
        let id_quit = MenuId::new("quit");

        let quitting = Arc::new(AtomicBool::new(false));
        let wake_requested = Arc::new(AtomicBool::new(false));
        let tray_banner = Arc::new(Mutex::new(None));

        let tray = build_tray(&id_open, &id_folder, &id_copy, &id_quit);
        let (adb_wake_tx, adb_wake_rx) = mpsc::channel::<()>();

        // CRITICAL: Register OS-thread tray callbacks because Windows stops delivering WM_PAINT
        // (and thus eframe's App::update()) whenever the window is hidden with SW_HIDE.
        if tray.is_some() {
            let ctx_icon = cc.egui_ctx.clone();
            let wake_icon = Arc::clone(&wake_requested);
            let adb_icon = adb_wake_tx.clone();
            TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = ev
                {
                    if let Some(h) = hwnd {
                        show_hwnd_from_tray(h);
                        bring_hwnd_to_front(h);
                        apply_win11_rounded_style(h);
                    }
                    wake_icon.store(true, Ordering::Release);
                    let _ = adb_icon.send(());
                    ctx_icon.request_repaint();
                }
            }));

            let ctx_menu = cc.egui_ctx.clone();
            let wake_menu = Arc::clone(&wake_requested);
            let quit_menu = Arc::clone(&quitting);
            let banner_menu = Arc::clone(&tray_banner);
            let state_menu = Arc::clone(&state);
            let adb_menu = adb_wake_tx.clone();
            let open_id = id_open.clone();
            let folder_id = id_folder.clone();
            let copy_id = id_copy.clone();
            let quit_id = id_quit.clone();
            MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
                if ev.id == open_id {
                    if let Some(h) = hwnd {
                        show_hwnd_from_tray(h);
                        bring_hwnd_to_front(h);
                        apply_win11_rounded_style(h);
                    }
                    wake_menu.store(true, Ordering::Release);
                    let _ = adb_menu.send(());
                    ctx_menu.request_repaint();
                } else if ev.id == folder_id {
                    let dir = state_menu
                        .config
                        .read()
                        .expect("config")
                        .downloads_dir
                        .clone();
                    open_folder_in_explorer(&dir);
                } else if ev.id == copy_id {
                    let url = state_menu.connect_url();
                    let ok = copy_text_to_clipboard(&url);
                    if let Ok(mut b) = banner_menu.lock() {
                        *b = Some(if ok {
                            "Pair link copied".to_string()
                        } else {
                            "Could not access clipboard".to_string()
                        });
                    }
                    ctx_menu.request_repaint();
                } else if ev.id == quit_id {
                    quit_menu.store(true, Ordering::Release);
                    if let Some(h) = hwnd {
                        request_close_from_tray(h);
                    }
                    ctx_menu.request_repaint();
                }
            }));
        }

        let usb_bridged = Arc::new(AtomicBool::new(false));
        let usb_flag = Arc::clone(&usb_bridged);
        let usb_state = Arc::clone(&state);
        std::thread::spawn(move || {
            let mut was_ok = false;
            loop {
                let bridged = match run_adb_reverse(port) {
                    Ok(msg) => {
                        usb_flag.store(true, Ordering::Relaxed);
                        if !was_ok {
                            usb_state.log(msg);
                            usb_state.trigger_repaint();
                        }
                        was_ok = true;
                        true
                    }
                    Err(_) => {
                        usb_flag.store(false, Ordering::Relaxed);
                        if was_ok {
                            usb_state.trigger_repaint();
                        }
                        was_ok = false;
                        false
                    }
                };
                let wait = if bridged {
                    std::time::Duration::from_secs(5)
                } else {
                    std::time::Duration::from_secs(2)
                };
                let _ = adb_wake_rx.recv_timeout(wait);
                while adb_wake_rx.try_recv().is_ok() {}
            }
        });

        if let Some(ref guard) = instance_guard {
            let wake_flag = Arc::clone(&wake_requested);
            let ctx_wake = cc.egui_ctx.clone();
            let adb_tx = adb_wake_tx.clone();
            guard.start_wake_listener(move || {
                if let Some(h) = hwnd {
                    show_hwnd_from_tray(h);
                    bring_hwnd_to_front(h);
                    apply_win11_rounded_style(h);
                }
                wake_flag.store(true, Ordering::Release);
                let _ = adb_tx.send(());
                ctx_wake.request_repaint();
            });
        }

        let hotspot = Arc::new(Mutex::new(HotspotInfo::default()));
        let hotspot_busy = Arc::new(AtomicBool::new(true));
        {
            let hs_ref = Arc::clone(&hotspot);
            let busy_ref = Arc::clone(&hotspot_busy);
            let st_ref = Arc::clone(&state);
            std::thread::spawn(move || {
                let info = query_hotspot_status();
                if let Ok(mut guard) = hs_ref.lock() {
                    *guard = info;
                }
                busy_ref.store(false, Ordering::Release);
                st_ref.trigger_repaint();
            });
        }

        let ble_beacon = Arc::new(BleBeaconHandle::spawn());
        let ble_nonce: u32 = rand::random();
        // Background 5s watchdog keeps BLE discovery beacon updated after DHCP changes / sleep-wake
        // even while the desktop window is hidden in the system tray (SW_HIDE).
        {
            let st_ble = Arc::clone(&state);
            let hs_ble = Arc::clone(&hotspot);
            let handle_ble = Arc::clone(&ble_beacon);
            std::thread::Builder::new()
                .name("orbitaldrop-ble-watchdog".to_string())
                .spawn(move || loop {
                    let (enabled, port) = st_ble
                        .config
                        .read()
                        .map(|c| (c.ble_beacon_enabled, c.port))
                        .unwrap_or((false, 54321));
                    let server_ok = st_ble.is_server_listening();
                    if enabled && server_ok {
                        let (lan_ip_str, _) = st_ble.active_lan_ip();
                        if let Ok(ip) = lan_ip_str.parse::<std::net::Ipv4Addr>() {
                            if !ip.is_loopback() && !ip.is_unspecified() {
                                let hs_on = hs_ble.lock().map(|g| g.active).unwrap_or(false);
                                let flags = FLAG_HOST_LISTENING
                                    | if hs_on { FLAG_HOTSPOT_ACTIVE } else { 0 };
                                handle_ble.sync(true, ip, port, ble_nonce, flags);
                            } else {
                                handle_ble.stop();
                            }
                        } else {
                            handle_ble.stop();
                        }
                    } else {
                        handle_ble.stop();
                    }
                    std::thread::sleep(std::time::Duration::from_secs(5));
                })
                .ok();
        }

        Self {
            state,
            logo_texture: None,
            qr_texture: None,
            qr_nebula_texture: None,
            cloud_texture: None,
            cloud_cached_key: String::new(),
            cloud_palette_name: "AZURE CLOUD",
            cloud_accent: Color32::from_rgb(56, 168, 255),
            cloud_accent2: Color32::from_rgb(96, 112, 255),
            qr_mode_classic: false,
            qr_cached_url: String::new(),
            qr_galaxy_seed: random_galaxy_seed(),
            qr_cached_seed: 0,
            qr_galaxy_name: "ANDROMEDA",
            note_draft: String::new(),
            show_text_composer: false,
            log_expanded: false,
            show_qr_modal: false,
            show_history_modal: false,
            native_ppp,
            device_name_draft: initial_alias,
            was_rx_active: false,
            firewall_status,
            status_banner: String::new(),
            status_banner_at: None,
            status_is_error: false,
            active_tab: PopoverTab::Transit,
            always_on_top: false,
            quitting,
            launch_pulse_at: None,
            last_launched_colors: Vec::new(),
            retrieve_pulse_at: None,
            usb_bridged,
            wake_requested,
            tray_banner,
            adb_wake_tx: Some(adb_wake_tx),
            hotspot,
            hotspot_busy,
            ble_beacon,
            ble_nonce,
            _instance_guard: instance_guard,
            hwnd,
            _tray: tray,
        }
    }

    fn set_banner(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_banner = msg.into();
        self.status_banner_at = Some(Instant::now());
        self.status_is_error = is_error;
    }

    fn ensure_logo_texture(&mut self, ctx: &egui::Context) {
        if self.logo_texture.is_some() {
            return;
        }
        let rgba = include_bytes!("../assets/orbitaldrop_64.rgba");
        let image = egui::ColorImage::from_rgba_unmultiplied([64, 64], rgba);
        self.logo_texture = Some(ctx.load_texture("od_logo", image, egui::TextureOptions::LINEAR));
    }

    fn ensure_cloud_texture(&mut self, ctx: &egui::Context, lan_ip: &str, pin: &str) {
        let key = format!("{lan_ip}|{pin}|{}", self.qr_galaxy_seed);
        if self.cloud_cached_key == key && self.cloud_texture.is_some() {
            return;
        }
        if let Ok(out) = render_orbital_cloud(lan_ip, pin, self.qr_galaxy_seed, 512) {
            let image = egui::ColorImage::from_rgba_unmultiplied([out.width, out.width], &out.rgba);
            self.cloud_texture =
                Some(ctx.load_texture("orbital_cloud_orb", image, egui::TextureOptions::LINEAR));
            self.cloud_cached_key = key;
            self.cloud_palette_name = out.palette_name;
            self.cloud_accent = Color32::from_rgb(out.accent_rgb[0], out.accent_rgb[1], out.accent_rgb[2]);
            self.cloud_accent2 = Color32::from_rgb(out.accent2_rgb[0], out.accent2_rgb[1], out.accent2_rgb[2]);
        }
    }

    fn ensure_qr_texture(&mut self, ctx: &egui::Context, url: &str) {
        if self.qr_cached_url == url
            && self.qr_cached_seed == self.qr_galaxy_seed
            && self.qr_texture.is_some()
        {
            return;
        }
        if let Ok(out) = render_galaxy_qr(url, self.qr_galaxy_seed, 512) {
            let image = egui::ColorImage::from_rgba_unmultiplied([out.width, out.width], &out.rgba);
            self.qr_texture =
                Some(ctx.load_texture("orbital_galaxy_qr", image, egui::TextureOptions::LINEAR));
            let neb_rgba = render_galaxy_backdrop(self.qr_galaxy_seed, 308, 252);
            let neb_img = egui::ColorImage::from_rgba_unmultiplied([308, 252], &neb_rgba);
            self.qr_nebula_texture =
                Some(ctx.load_texture("orbital_galaxy_neb", neb_img, egui::TextureOptions::LINEAR));
            self.qr_cached_url = url.to_string();
            self.qr_cached_seed = self.qr_galaxy_seed;
            self.qr_galaxy_name = out.galaxy_name;
        }
    }

    fn restore_and_focus(&self, ctx: &egui::Context) {
        if let Some(h) = self.hwnd {
            show_hwnd_from_tray(h);
            bring_hwnd_to_front(h);
            apply_win11_rounded_style(h);
        }
        restore_window(ctx);
        if let Some(tx) = &self.adb_wake_tx {
            let _ = tx.send(());
        }
    }

    fn hide_to_tray(&self, ctx: &egui::Context) {
        #[cfg(windows)]
        if let Some(h) = self.hwnd {
            hide_hwnd_to_tray(h);
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn process_tray_events(&mut self, ctx: &egui::Context) {
        if self.quitting.load(Ordering::Acquire) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.wake_requested.swap(false, Ordering::AcqRel) {
            self.restore_and_focus(ctx);
        }
        let pending_banner = self.tray_banner.lock().ok().and_then(|mut b| b.take());
        if let Some(msg) = pending_banner {
            self.set_banner(msg, false);
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        let mut files = Vec::new();
        for f in dropped {
            if let Some(path) = f.path {
                collect_paths_recursive(&path, &mut files);
            }
        }
        if !files.is_empty() {
            self.stage_picked_files(files);
        }
    }

    fn stage_picked_files(&mut self, files: Vec<PathBuf>) {
        let added = self.state.add_staged_files(files);
        if added > 0 {
            self.active_tab = PopoverTab::Transit;
            self.set_banner(format!("Staged {added} payload(s)"), false);
        }
    }

    fn target_device_name(&self, cfg: &crate::config::AppConfig) -> String {
        cfg.paired_device_labels
            .first()
            .cloned()
            .unwrap_or_else(|| "UNPAIRED".to_string())
    }

    fn active_transfer_metrics(&self, direction: &str) -> Option<(f32, String, f32, Option<u64>)> {
        let map = self.state.active_transfers.read().ok()?;
        let item = map.values().find(|t| t.direction == direction)?;
        let prog = if item.total_bytes > 0 {
            (item.bytes_done as f32 / item.total_bytes as f32).clamp(0.0, 1.0)
        } else {
            0.5
        };
        Some((prog, item.name.clone(), item.bytes_per_sec, item.eta_secs))
    }
}

impl eframe::App for SendMeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_tray_events(ctx);
        self.handle_dropped_files(ctx);

        let pal = Palette::orbital();
        let (lan_ip, ifaces) = self.state.active_lan_ip();
        let connect_url = self.state.connect_url();
        self.ensure_logo_texture(ctx);
        self.ensure_qr_texture(ctx, &connect_url);

        // Proportional fixed-aspect scaling when user resizes the window (physical px -> zero feedback loop)
        if let Some(h) = self.hwnd {
            if let Some(client_w) = query_hwnd_client_width(h) {
                let base_px = 408.0 * self.native_ppp.max(0.5);
                let target_zoom = (client_w as f32 / base_px).clamp(0.83, 1.33);
                if (ctx.zoom_factor() - target_zoom).abs() > 0.005 {
                    ctx.set_zoom_factor(target_zoom);
                }
            }
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting.load(Ordering::Acquire) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_to_tray(ctx);
        }

        let cfg_snapshot = self.state.config.read().expect("config").clone();
        let ws_count = self.state.ws_clients.load(Ordering::Relaxed);
        let usb_ok = self.usb_bridged.load(Ordering::Relaxed);
        let server_ok = self.state.is_server_listening();
        let server_err = self.state.server_error_message();
        let is_dragging = ctx.input(|i| !i.raw.hovered_files.is_empty());

        // Keep BLE discovery beacon synchronized with active IPv4 & hotspot state (zero secrets advertised).
        if cfg_snapshot.ble_beacon_enabled && server_ok {
            let (lan_ip_str, _) = self.state.active_lan_ip();
            if let Ok(ip) = lan_ip_str.parse::<std::net::Ipv4Addr>() {
                if !ip.is_loopback() && !ip.is_unspecified() {
                    let hs_on = self.hotspot.lock().map(|g| g.active).unwrap_or(false);
                    let flags = FLAG_HOST_LISTENING | if hs_on { FLAG_HOTSPOT_ACTIVE } else { 0 };
                    self.ble_beacon
                        .sync(true, ip, cfg_snapshot.port, self.ble_nonce, flags);
                } else {
                    self.ble_beacon.stop();
                }
            } else {
                self.ble_beacon.stop();
            }
        } else {
            self.ble_beacon.stop();
        }

        // Auto-switch Transit/Control -> Retrieve on incoming transfer start or completion + auto-copy incoming notes
        let rx_active_now = self.active_transfer_metrics("upload").is_some();
        let rx_started = rx_active_now && !self.was_rx_active;
        self.was_rx_active = rx_active_now;
        if rx_started && cfg_snapshot.auto_switch_retrieve && self.active_tab != PopoverTab::Retrieve
        {
            self.active_tab = PopoverTab::Retrieve;
            if cfg_snapshot.auto_accept {
                self.retrieve_pulse_at = Some(Instant::now());
            }
            self.set_banner("Incoming payload — switched to Retrieve", false);
        }

        // Sync automatic propulsion & parachute animations from real backend transfers
        if let Ok(mut last_s) = self.state.last_sent_at.lock() {
            if let Some(t) = last_s.take() {
                self.launch_pulse_at = Some(t);
            }
        }
        let received_evt = self
            .state
            .last_received_at
            .lock()
            .ok()
            .and_then(|mut g| g.take());
        if let Some(t) = received_evt {
            let newest_pending = self
                .state
                .received_files
                .read()
                .ok()
                .and_then(|list| list.first().map(|r| r.pending_approval))
                .unwrap_or(false);
            // Only play splashdown immediately when auto-accepted; pending payloads hover at DROP RDY
            // until the user clicks DOCK / RETRIEVE so the capsule never lands and snaps back up!
            if !newest_pending {
                self.retrieve_pulse_at = Some(t);
            }
            if cfg_snapshot.auto_switch_retrieve && self.active_tab != PopoverTab::Retrieve {
                self.active_tab = PopoverTab::Retrieve;
                self.set_banner(
                    if newest_pending {
                        "Payload awaiting DOCK / ABORT"
                    } else {
                        "Payload captured in Drop Bay"
                    },
                    false,
                );
            }
        }
        let rx_note_evt = self
            .state
            .last_rx_note
            .lock()
            .ok()
            .and_then(|mut g| g.take());
        if let Some(note_txt) = rx_note_evt {
            if cfg_snapshot.auto_copy_notes {
                ctx.copy_text(note_txt);
                self.set_banner("Incoming note copied to clipboard", false);
            }
        }
        if (self.show_qr_modal || self.show_history_modal)
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.show_qr_modal = false;
            self.show_history_modal = false;
        }

        // Smooth 30fps aerospace telemetry animation for 6.8s launch / 5.8s EDL physics
        // + gentle ~12fps ambient pulse for animated vector icons when visible!
        let pulse_secs = self.launch_pulse_at.map(|t| t.elapsed().as_secs_f32());
        let mut need_fast_repaint = false;
        if let Some(secs) = pulse_secs {
            if secs >= 6.8 {
                self.launch_pulse_at = None;
            } else {
                need_fast_repaint = true;
            }
        }
        let ret_pulse = self.retrieve_pulse_at.map(|t| t.elapsed().as_secs_f32());
        if let Some(secs) = ret_pulse {
            if secs >= 5.8 {
                self.retrieve_pulse_at = None;
            } else {
                need_fast_repaint = true;
            }
        }
        if need_fast_repaint {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(90));
        }

        // Auto-expire floating toast after 2.6s (zero layout shift!)
        if let Some(at) = self.status_banner_at {
            if at.elapsed().as_secs_f32() >= 2.6 {
                self.status_banner.clear();
                self.status_banner_at = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }

        // 1. Compact Header Bar (OrbitalDrop)
        egui::TopBottomPanel::top("od_header")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(pal.bar)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .stroke(Stroke::new(1.0_f32, pal.border)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let (badge_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                    if let Some(tex) = &self.logo_texture {
                        ui.painter().image(
                            tex.id(),
                            badge_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        paint_rocket_badge(ui.painter(), badge_rect, pal);
                    }

                    // Exact 8px gap between rocket mark and ORBITALDROP (matching Android header rhythm)
                    ui.add_space(8.0);
                    let title_resp = ui
                        .allocate_ui_with_layout(
                            Vec2::new(204.0, 30.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 7.0;
                                // Prominent ExtraBold (800) wordmark aligned visually to the 30px rocket badge height
                                ui.label(
                                    egui::RichText::new("ORBITALDROP")
                                        .family(FontFamily::Name("display_extrabold".into()))
                                        .size(18.0)
                                        .color(pal.text),
                                );
                                let (pill_txt, pill_fg, pill_bg) = if server_err.is_some() {
                                    ("ERR", pal.error, pal.error_bg)
                                } else if !server_ok {
                                    ("BOOT", pal.muted, pal.tile)
                                } else if ws_count > 0 {
                                    ("LIVE", pal.green, Color32::from_rgba_unmultiplied(34, 197, 94, 34))
                                } else {
                                    ("READY", pal.green, Color32::from_rgba_unmultiplied(34, 197, 94, 28))
                                };
                                // Keep LIVE badge compact & crisp right beside the taller wordmark
                                let (pr, _) = ui.allocate_exact_size(Vec2::new(52.0, 15.5), Sense::hover());
                                paint_chamfered_node_badge(
                                    ui.painter(),
                                    pr,
                                    pill_txt,
                                    pill_fg,
                                    pill_bg,
                                    pill_fg,
                                );
                            },
                        )
                        .response;

                    let right_controls_w = 132.0;
                    let drag_w = (ui.available_width() - right_controls_w).max(8.0);
                    let drag_area =
                        ui.allocate_exact_size(Vec2::new(drag_w, 30.0), Sense::click_and_drag());
                    if drag_area.1.drag_started() || title_resp.interact(Sense::drag()).drag_started()
                    {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        // Close hides to system tray so clicking X never accidentally stops the server!
                        if header_icon_btn(ui, pal, false, true, false, "Close to Tray (Server Stays Running)", OrbitalIcon::Close)
                            .clicked()
                        {
                            self.hide_to_tray(ctx);
                        }
                        if header_icon_btn(ui, pal, false, false, false, "Minimize to Tray (Keep Running)", OrbitalIcon::Minimize)
                            .clicked()
                        {
                            self.hide_to_tray(ctx);
                        }
                        // Windows displays QR / Orbital Cloud code -> bespoke QrDisplay icon (distinct from Android scanner!)
                        if header_icon_btn(
                            ui,
                            pal,
                            self.show_qr_modal,
                            false,
                            true,
                            "Show Pairing QR & Orbital Cloud",
                            OrbitalIcon::QrDisplay,
                        )
                        .clicked()
                        {
                            self.show_qr_modal = !self.show_qr_modal;
                        }
                        if header_icon_btn(ui, pal, self.always_on_top, false, false, "Pin on Top", OrbitalIcon::Pin)
                            .clicked()
                        {
                            self.always_on_top = !self.always_on_top;
                            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                                if self.always_on_top {
                                    egui::WindowLevel::AlwaysOnTop
                                } else {
                                    egui::WindowLevel::Normal
                                },
                            ));
                        }
                    });
                });
            });

        // 2. Minimalist Footer / Clean Non-Overlapping Status Notification Slot (zero overlap, zero shift!)
        let footer_toast = if !self.status_banner.is_empty() {
            Some((self.status_banner.clone(), self.status_is_error))
        } else {
            None
        };
        let footer_fill = match &footer_toast {
            Some((_, true)) => Color32::from_rgb(44, 15, 19),
            Some((_, false)) => Color32::from_rgb(10, 24, 38),
            None => pal.bar,
        };
        let footer_stroke = match &footer_toast {
            Some((_, true)) => Stroke::new(1.0_f32, pal.error),
            Some((_, false)) => Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 160)),
            None => Stroke::new(1.0_f32, pal.border),
        };
        egui::TopBottomPanel::bottom("od_footer")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(footer_fill)
                    .inner_margin(egui::Margin::symmetric(12, 7))
                    .stroke(footer_stroke),
            )
            .show(ctx, |ui| {
                if let Some((msg, is_err)) = footer_toast {
                    let fg = if is_err { pal.error } else { pal.cyan };
                    let mut dismiss = false;
                    ui.horizontal(|ui| {
                        let (dr, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                        ui.painter().circle_filled(dr.center(), 3.0, fg);
                        ui.label(
                            egui::RichText::new(truncate_label(&msg, 42))
                                .monospace()
                                .size(9.2)
                                .strong()
                                .color(fg),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Label::new(
                                        egui::RichText::new("×").size(12.0).color(fg),
                                    )
                                    .sense(Sense::click()),
                                )
                                .clicked()
                            {
                                dismiss = true;
                            }
                        });
                    });
                    if dismiss {
                        self.status_banner.clear();
                        self.status_banner_at = None;
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Orbital Drop Bay")
                                .monospace()
                                .size(9.5)
                                .color(pal.muted),
                        );
                        if small_link_button(ui, pal.text, "Open").clicked() {
                            open_folder_in_explorer(&cfg_snapshot.downloads_dir);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (sig_color, sig_text) = if server_err.is_some() {
                                (pal.error, "PORT BUSY".to_string())
                            } else if !server_ok {
                                (pal.muted, "STARTING".to_string())
                            } else if ws_count > 0 {
                                (pal.green, format!("{lan_ip}:{} • {ws_count} LIVE", cfg_snapshot.port))
                            } else if usb_ok {
                                (pal.cyan, format!("{lan_ip}:{} • USB", cfg_snapshot.port))
                            } else {
                                (pal.cyan, format!("{lan_ip}:{} • TCP", cfg_snapshot.port))
                            };
                            let resp = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&sig_text)
                                        .monospace()
                                        .size(9.5)
                                        .strong()
                                        .color(sig_color),
                                )
                                .sense(Sense::click()),
                            );
                            if resp.on_hover_text("Click to copy URL").clicked() {
                                let url = self.state.base_url();
                                ctx.copy_text(url.clone());
                                self.set_banner(format!("Copied {url}"), false);
                            }
                        });
                    });
                }
            });

        // 3. Central 3-Way Tab Deck + Content
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(pal.shell)
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ctx, |ui| {
                // 3-Way Segmented Nav: Retrieve | Transit | Control
                egui::Frame::new()
                    .fill(pal.card)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(3))
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .show(ui, |ui| {
                        ui.columns(3, |cols| {
                            let tabs = [
                                (PopoverTab::Retrieve, "Retrieve"),
                                (PopoverTab::Transit, "Transit"),
                                (PopoverTab::Control, "Control"),
                            ];
                            for (idx, (tab, label)) in tabs.into_iter().enumerate() {
                                let selected = self.active_tab == tab;
                                let bg = if selected {
                                    Color32::from_rgba_unmultiplied(56, 189, 248, 38)
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let fg = if selected { pal.cyan } else { pal.muted };
                                let stroke = if selected {
                                    Stroke::new(
                                        1.0_f32,
                                        Color32::from_rgba_unmultiplied(56, 189, 248, 95),
                                    )
                                } else {
                                    Stroke::NONE
                                };
                                let btn = egui::Button::new(
                                    egui::RichText::new(label)
                                        .monospace()
                                        .size(10.5)
                                        .strong()
                                        .color(fg),
                                )
                                .fill(bg)
                                .stroke(stroke)
                                .corner_radius(CornerRadius::same(7));
                                if cols[idx]
                                    .add_sized([cols[idx].available_width(), 26.0], btn)
                                    .clicked()
                                {
                                    // Auto-archive completed Retrieve / Transit rows when enabled in Control
                                    if cfg_snapshot.auto_clear_done {
                                        if self.active_tab == PopoverTab::Retrieve
                                            && tab != PopoverTab::Retrieve
                                            && self.retrieve_pulse_at.is_none()
                                            && !rx_active_now
                                        {
                                            self.state.archive_completed_inbox();
                                        }
                                        if self.active_tab == PopoverTab::Transit
                                            && tab != PopoverTab::Transit
                                            && self.launch_pulse_at.is_none()
                                            && self.active_transfer_metrics("download").is_none()
                                        {
                                            self.state.clear_sent_files();
                                        }
                                    }
                                    self.active_tab = tab;
                                }
                            }
                        });
                    });

                if let Some(ref err) = server_err {
                    ui.add_space(6.0);
                    status_pill_bar(ui, pal, err, true, false);
                }

                ui.add_space(8.0);
                match self.active_tab {
                    PopoverTab::Transit => {
                        self.render_transit_panel(
                            ui,
                            ctx,
                            pal,
                            &cfg_snapshot,
                            &lan_ip,
                            ws_count,
                            is_dragging,
                            pulse_secs,
                        );
                    }
                    PopoverTab::Retrieve => {
                        self.render_retrieve_panel(
                            ui,
                            ctx,
                            pal,
                            &cfg_snapshot,
                            ws_count,
                            usb_ok,
                            server_ok,
                            ret_pulse,
                        );
                    }
                    PopoverTab::Control => {
                        self.render_control_panel(
                            ui,
                            ctx,
                            pal,
                            &cfg_snapshot,
                            &connect_url,
                            &lan_ip,
                            &ifaces,
                        );
                    }
                }
            });

        // Floating Orbital Sync Beacon Modal (Default: Apple-style non-square Particle Cloud; toggleable to Classic Galaxy QR!)
        if self.show_qr_modal {
            self.ensure_cloud_texture(ctx, &lan_ip, &cfg_snapshot.pairing_pin);
            self.render_qr_modal(ctx, pal, &cfg_snapshot, &connect_url, &lan_ip);
        }

        // Floating Mission History Modal (metadata-only RX/TX ring buffer)
        if self.show_history_modal {
            self.render_history_modal(ctx, pal);
        }

        // Subtle bottom-right frameless resize grip (aspect ratio locked natively via WM_SIZING)
        egui::Area::new(egui::Id::new("od_resize_grip"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-1.0, -1.0))
            .show(ctx, |ui| {
                let (gr, gresp) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::drag());
                let gcol = if gresp.hovered() || gresp.dragged() {
                    pal.cyan
                } else {
                    Color32::from_rgba_unmultiplied(148, 163, 184, 90)
                };
                for off in [3.0_f32, 7.0] {
                    ui.painter().line_segment(
                        [
                            Pos2::new(gr.right() - off, gr.bottom() - 1.5),
                            Pos2::new(gr.right() - 1.5, gr.bottom() - off),
                        ],
                        Stroke::new(1.0_f32, gcol),
                    );
                }
                if gresp.hovered() || gresp.dragged() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                }
                if gresp.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(
                        egui::ResizeDirection::SouthEast,
                    ));
                }
            });
    }
}

impl SendMeApp {
    #[allow(clippy::too_many_arguments)]
    fn render_transit_panel(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: Palette,
        cfg: &crate::config::AppConfig,
        lan_ip: &str,
        ws_count: usize,
        is_dragging: bool,
        pulse_secs: Option<f32>,
    ) {
        let target = self.target_device_name(cfg);
        let dl_active = self.active_transfer_metrics("download");
        let (progress, active_bool) = if let Some((p, _, _, _)) = dl_active {
            (p, true)
        } else if let Some(t) = pulse_secs {
            ((t / 6.8).clamp(0.0, 1.0), false)
        } else {
            (0.0, false)
        };
        let stage = orbital_stage_from_progress(progress, active_bool, pulse_secs);

        let staged = self.state.staged_files.read().expect("staged").clone();
        let sent = self
            .state
            .sent_files
            .read()
            .expect("sent")
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>();
        let can_clear_transit = !staged.is_empty() || !sent.is_empty();
        let staged_colors: Vec<Color32> = staged
            .iter()
            .map(|f| payload_file_visual(&f.name, pal).1)
            .collect();
        if !staged_colors.is_empty() {
            self.last_launched_colors = staged_colors.clone();
        }
        let display_colors: Vec<Color32> = if !staged_colors.is_empty() {
            staged_colors
        } else if active_bool || pulse_secs.is_some() {
            self.last_launched_colors.clone()
        } else {
            Vec::new()
        };
        let total_bytes: u64 = staged.iter().map(|f| f.size).sum();
        let avail_h = (ui.available_height() - 4.0).max(390.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;

            // LEFT COLUMN (134px): Anchored Vertical Rocket & Trajectory Bay
            let (bay_rect, _) = ui.allocate_exact_size(Vec2::new(134.0, avail_h), Sense::hover());
            paint_rocket_launch_bay(
                ui.painter(),
                bay_rect,
                pal,
                &target,
                lan_ip,
                ws_count > 0,
                stage,
                progress,
                staged.len(),
                &display_colors,
            );

            // RIGHT COLUMN: Pixel-locked 3-tier stack matching Retrieve 1:1
            // [PAYLOAD STAGING card] -> gap(7) -> [4-stage strip(24)] -> gap(7) -> [LAUNCH CTA(36)]
            let right_w = ui.available_width();
            ui.vertical(|ui| {
                ui.set_width(right_w);
                let gap = 7.0_f32;
                let cta_h = 36.0_f32;
                let strip_h = 24.0_f32;
                ui.spacing_mut().item_spacing.y = gap;

                let outer_card_h = (avail_h - gap - strip_h - gap - cta_h).max(250.0);
                let inner_pad = 9.0_f32;
                let inner_w = (right_w - inner_pad * 2.0 - 2.0).max(160.0);
                let inner_h = (outer_card_h - inner_pad * 2.0 - 2.0).max(200.0);
                let bottom_controls_h = if self.show_text_composer { 132.0 } else { 102.0 };
                let list_h = (inner_h - 24.0 - bottom_controls_h).max(60.0);

                let border_col = if is_dragging {
                    pal.orange
                } else {
                    Color32::from_rgba_unmultiplied(56, 189, 248, 88)
                };

                egui::Frame::new()
                    .fill(pal.card)
                    .corner_radius(CornerRadius::same(12))
                    .stroke(Stroke::new(1.0_f32, border_col))
                    .inner_margin(egui::Margin::same(inner_pad as i8))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(inner_w, inner_h));
                        ui.set_max_size(Vec2::new(inner_w, inner_h));
                        ui.spacing_mut().item_spacing.y = 4.0;

                        // Staging header (with N STAGED pill, dynamic Clear, and History icon matching Android!)
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("PAYLOAD STAGING")
                                    .monospace()
                                    .size(9.5)
                                    .strong()
                                    .color(pal.cyan),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    orbital_status_pill(
                                        ui,
                                        &format!("{} STAGED", staged.len()),
                                        pal.cyan,
                                    );
                                    if can_clear_transit
                                        && ctrl_chip_btn_accent(
                                            ui,
                                            pal,
                                            "Clear",
                                            pal.orange,
                                            pal.orange,
                                        )
                                        .on_hover_text("Clear staged & launched rows (keeps History)")
                                        .clicked()
                                    {
                                        self.state.clear_staged_files();
                                        self.state.clear_sent_files();
                                        self.set_banner("Cleared Transit bay (history kept)", false);
                                    }
                                    let (hr, hresp) =
                                        ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                    ui.painter().rect_filled(
                                        hr,
                                        CornerRadius::same(5),
                                        if hresp.hovered() {
                                            Color32::from_rgba_unmultiplied(56, 189, 248, 36)
                                        } else {
                                            pal.tile
                                        },
                                    );
                                    ui.painter().rect_stroke(
                                        hr,
                                        CornerRadius::same(5),
                                        Stroke::new(
                                            1.0_f32,
                                            if hresp.hovered() { pal.cyan } else { pal.border },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    paint_orbital_icon(
                                        ui.painter(),
                                        hr.center(),
                                        12.0,
                                        OrbitalIcon::History,
                                        if hresp.hovered() { pal.cyan } else { pal.muted },
                                    );
                                    if hresp.on_hover_text("Mission History").clicked() {
                                        self.show_history_modal = true;
                                    }
                                },
                            );
                        });

                        // Staged list / Launched rows / Drop prompt (strictly bounded height)
                        ui.allocate_ui(Vec2::new(ui.available_width(), list_h), |ui| {
                            orbital_scroll_area(ui, pal, "od_staged_list", Some(list_h), |ui| {
                                    if staged.is_empty() && sent.is_empty() {
                                        let empty_h = (list_h - 4.0).max(88.0);
                                        let (empty_r, _) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width(), empty_h),
                                            Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            empty_r,
                                            CornerRadius::same(10),
                                            pal.well,
                                        );
                                        ui.painter().rect_stroke(
                                            empty_r,
                                            CornerRadius::same(10),
                                            Stroke::new(
                                                1.0_f32,
                                                if is_dragging { pal.orange } else { pal.border },
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        let cc = empty_r.center();
                                        let badge_c = Pos2::new(cc.x, cc.y - 20.0);
                                        let ac = if is_dragging { pal.orange } else { pal.cyan };
                                        ui.painter().circle_filled(
                                            badge_c,
                                            16.0,
                                            Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 26),
                                        );
                                        ui.painter().circle_stroke(
                                            badge_c,
                                            16.0,
                                            Stroke::new(
                                                1.0_f32,
                                                Color32::from_rgba_unmultiplied(ac.r(), ac.g(), ac.b(), 95),
                                            ),
                                        );
                                        let anim_t = ui.ctx().input(|i| i.time as f32);
                                        paint_orbital_icon_animated(
                                            ui.painter(),
                                            badge_c,
                                            16.0,
                                            OrbitalIcon::Upload,
                                            ac,
                                            Some(anim_t),
                                        );
                                        ui.painter().text(
                                            Pos2::new(cc.x, cc.y + 10.0),
                                            Align2::CENTER_CENTER,
                                            if is_dragging { "Drop into fairing" } else { "Drop files here" },
                                            FontId::proportional(11.5),
                                            if is_dragging { pal.orange } else { pal.text },
                                        );
                                        ui.painter().text(
                                            Pos2::new(cc.x, cc.y + 25.0),
                                            Align2::CENTER_CENTER,
                                            "or pick payload below",
                                            FontId::monospace(8.4),
                                            pal.muted,
                                        );
                                    } else {
                                        let mut remove_id: Option<String> = None;
                                        for item in staged.iter() {
                                            let (row_ic, dot_col) = payload_file_visual(&item.name, pal);
                                            egui::Frame::new()
                                                .fill(pal.well)
                                                .corner_radius(CornerRadius::same(9))
                                                .stroke(Stroke::new(1.0_f32, pal.border))
                                                .inner_margin(egui::Margin::symmetric(7, 6))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 6.0;
                                                        let (ic_r, _) = ui.allocate_exact_size(
                                                            Vec2::splat(22.0),
                                                            Sense::hover(),
                                                        );
                                                        ui.painter().rect_filled(
                                                            ic_r,
                                                            CornerRadius::same(5),
                                                            Color32::from_rgba_unmultiplied(
                                                                dot_col.r(),
                                                                dot_col.g(),
                                                                dot_col.b(),
                                                                36,
                                                            ),
                                                        );
                                                        paint_orbital_icon(
                                                            ui.painter(),
                                                            ic_r.center(),
                                                            13.0,
                                                            row_ic,
                                                            dot_col,
                                                        );
                                                        let action_w = 18.0_f32;
                                                        let text_w = (ui.available_width()
                                                            - action_w
                                                            - 6.0)
                                                            .max(40.0);
                                                        ui.allocate_ui_with_layout(
                                                            Vec2::new(text_w, 26.0),
                                                            egui::Layout::top_down(
                                                                egui::Align::LEFT,
                                                            ),
                                                            |ui| {
                                                                ui.set_width(text_w);
                                                                ui.set_clip_rect(
                                                                    ui.clip_rect()
                                                                        .intersect(ui.max_rect()),
                                                                );
                                                                ui.spacing_mut().item_spacing.y =
                                                                    0.0;
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        egui::RichText::new(
                                                                            &item.name,
                                                                        )
                                                                        .size(10.5)
                                                                        .strong()
                                                                        .color(pal.text),
                                                                    )
                                                                    .truncate(),
                                                                )
                                                                .on_hover_text(&item.name);
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        egui::RichText::new(
                                                                            format_bytes(item.size),
                                                                        )
                                                                        .monospace()
                                                                        .size(8.6)
                                                                        .color(pal.muted),
                                                                    )
                                                                    .truncate(),
                                                                );
                                                            },
                                                        );
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                if ui
                                                                    .add(
                                                                        egui::Label::new(
                                                                            egui::RichText::new("×")
                                                                                .size(13.0)
                                                                                .color(pal.subtle),
                                                                        )
                                                                        .sense(Sense::click()),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    remove_id =
                                                                        Some(item.id.clone());
                                                                }
                                                            },
                                                        );
                                                    });
                                                });
                                            ui.add_space(3.0);
                                        }
                                        if let Some(id) = remove_id {
                                            self.state.remove_staged_file(&id);
                                        }
                                        for s in sent.iter() {
                                            egui::Frame::new()
                                                .fill(pal.well)
                                                .corner_radius(CornerRadius::same(9))
                                                .stroke(Stroke::new(
                                                    1.0_f32,
                                                    Color32::from_rgba_unmultiplied(
                                                        pal.green.r(),
                                                        pal.green.g(),
                                                        pal.green.b(),
                                                        115,
                                                    ),
                                                ))
                                                .inner_margin(egui::Margin::symmetric(7, 6))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 6.0;
                                                        let (ic_r, _) = ui.allocate_exact_size(
                                                            Vec2::splat(22.0),
                                                            Sense::hover(),
                                                        );
                                                        ui.painter().rect_filled(
                                                            ic_r,
                                                            CornerRadius::same(5),
                                                            Color32::from_rgba_unmultiplied(
                                                                pal.green.r(),
                                                                pal.green.g(),
                                                                pal.green.b(),
                                                                36,
                                                            ),
                                                        );
                                                        paint_orbital_icon(
                                                            ui.painter(),
                                                            ic_r.center(),
                                                            13.0,
                                                            OrbitalIcon::Check,
                                                            pal.green,
                                                        );
                                                        let text_w =
                                                            (ui.available_width() - 6.0).max(40.0);
                                                        let sub = format!(
                                                            "{} • LAUNCHED",
                                                            format_bytes(s.size)
                                                        );
                                                        ui.allocate_ui_with_layout(
                                                            Vec2::new(text_w, 26.0),
                                                            egui::Layout::top_down(
                                                                egui::Align::LEFT,
                                                            ),
                                                            |ui| {
                                                                ui.set_width(text_w);
                                                                ui.set_clip_rect(
                                                                    ui.clip_rect()
                                                                        .intersect(ui.max_rect()),
                                                                );
                                                                ui.spacing_mut().item_spacing.y =
                                                                    0.0;
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        egui::RichText::new(
                                                                            &s.name,
                                                                        )
                                                                        .size(10.5)
                                                                        .strong()
                                                                        .color(pal.text),
                                                                    )
                                                                    .truncate(),
                                                                )
                                                                .on_hover_text(&s.name);
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        egui::RichText::new(sub)
                                                                            .monospace()
                                                                            .size(8.4)
                                                                            .color(pal.muted),
                                                                    )
                                                                    .truncate(),
                                                                );
                                                            },
                                                        );
                                                    });
                                                });
                                            ui.add_space(3.0);
                                        }
                                    }
                            });
                        });

                        if self.show_text_composer {
                            ui.horizontal(|ui| {
                                let te = egui::TextEdit::singleline(&mut self.note_draft)
                                    .hint_text("Type note or URL...")
                                    .desired_width((ui.available_width() - 48.0).max(80.0));
                                let enter = ui.add(te).lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                let send = ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Stage")
                                                .monospace()
                                                .size(9.5)
                                                .strong()
                                                .color(pal.text),
                                        )
                                        .fill(pal.tile)
                                        .stroke(Stroke::new(1.0_f32, pal.cyan))
                                        .corner_radius(CornerRadius::same(4)),
                                    )
                                    .clicked();
                                if enter || send {
                                    let txt = self.note_draft.trim().to_string();
                                    if !txt.is_empty() {
                                        if self.state.add_staged_text(txt) {
                                            self.set_banner("Staged note into fairing", false);
                                        } else {
                                            self.set_banner("Note already staged", false);
                                        }
                                        self.note_draft.clear();
                                        self.show_text_composer = false;
                                    }
                                }
                            });
                        }

                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{} STAGED", staged.len()))
                                    .monospace()
                                    .size(9.0)
                                    .color(pal.muted),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format_bytes(total_bytes))
                                            .monospace()
                                            .size(9.0)
                                            .color(pal.muted),
                                    );
                                },
                            );
                        });
                        // Top-down 2x2 Matrix matching canonical payload category colors
                        ui.columns(2, |cols| {
                            if matrix_tile(&mut cols[0], pal, OrbitalIcon::File, "FILE", Color32::from_rgb(239, 68, 68)).clicked()
                            {
                                if let Some(files) = rfd::FileDialog::new().pick_files() {
                                    self.stage_picked_files(files);
                                }
                            }
                            if matrix_tile(&mut cols[1], pal, OrbitalIcon::Folder, "FOLDER", pal.amber)
                                .clicked()
                            {
                                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                    let mut collected = Vec::new();
                                    collect_paths_recursive(&folder, &mut collected);
                                    self.stage_picked_files(collected);
                                }
                            }
                        });
                        ui.columns(2, |cols| {
                            if matrix_tile(&mut cols[0], pal, OrbitalIcon::TextLink, "TEXT", pal.green)
                                .clicked()
                            {
                                self.show_text_composer = !self.show_text_composer;
                            }
                            if matrix_tile(&mut cols[1], pal, OrbitalIcon::Paste, "PASTE", pal.purple)
                                .clicked()
                            {
                                match read_windows_clipboard_payload() {
                                    ClipboardPayload::Files(paths) => {
                                        let count = paths.len();
                                        self.stage_picked_files(paths);
                                        self.set_banner(
                                            format!("Pasted {count} file/image into fairing"),
                                            false,
                                        );
                                    }
                                    ClipboardPayload::Text(txt) => {
                                        if self.state.add_staged_text(txt) {
                                            self.set_banner("Pasted text into fairing", false);
                                        } else {
                                            self.set_banner("Clipboard text already staged", false);
                                        }
                                    }
                                    ClipboardPayload::Empty => {
                                        self.set_banner("Clipboard is empty", true);
                                    }
                                }
                            }
                        });
                    });

                // 4-Stage Synced Aerospace Mission Sequencer (exact width = right_w)
                render_stage_strip_synced(
                    ui,
                    pal,
                    stage,
                    ["STAGED", "ORBIT", "DEPLOY", "RTN"],
                    progress,
                    active_bool || pulse_secs.is_some(),
                    right_w,
                );

                // Primary Launch CTA — LAUNCH ONLY (never re-picks files); clearly inactive slate until payload staged!
                let can_launch = !staged.is_empty();
                let launch_label = if staged.is_empty() {
                    "LAUNCH".to_string()
                } else if staged.len() == 1 {
                    "LAUNCH 1 PAYLOAD".to_string()
                } else {
                    format!("LAUNCH {} PAYLOADS", staged.len())
                };
                let (l_rect, l_resp) = ui.allocate_exact_size(
                    Vec2::new(right_w, cta_h),
                    if can_launch { Sense::click() } else { Sense::hover() },
                );
                let (l_bg, l_stroke, l_fg) = if can_launch {
                    (
                        if l_resp.hovered() {
                            Color32::from_rgb(255, 108, 48)
                        } else {
                            pal.orange
                        },
                        Stroke::NONE,
                        Color32::WHITE,
                    )
                } else {
                    (
                        pal.well,
                        Stroke::new(1.0_f32, pal.border),
                        pal.muted,
                    )
                };
                ui.painter()
                    .rect_filled(l_rect, CornerRadius::same(11), l_bg);
                if l_stroke != Stroke::NONE {
                    ui.painter().rect_stroke(
                        l_rect,
                        CornerRadius::same(11),
                        l_stroke,
                        egui::StrokeKind::Inside,
                    );
                }
                let gl = ui.painter().layout_no_wrap(
                    launch_label.clone(),
                    FontId::monospace(10.6),
                    l_fg,
                );
                let l_start_x = l_rect.center().x - (14.0 + 7.0 + gl.size().x) * 0.5;
                paint_orbital_icon(
                    ui.painter(),
                    Pos2::new(l_start_x + 7.0, l_rect.center().y),
                    14.0,
                    OrbitalIcon::Transit,
                    l_fg,
                );
                ui.painter().text(
                    Pos2::new(l_start_x + 21.0, l_rect.center().y),
                    Align2::LEFT_CENTER,
                    launch_label,
                    FontId::monospace(10.6),
                    l_fg,
                );
                if can_launch && l_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if !can_launch {
                    l_resp.on_hover_text("Stage files above to arm launch");
                } else if l_resp.clicked() {
                    let (count, live) = self.state.dispatch_staged_files();
                    self.launch_pulse_at = Some(Instant::now());
                    if live > 0 {
                        self.set_banner(
                            format!("Launched {count} payload(s) to {target}"),
                            false,
                        );
                    } else {
                        self.set_banner(
                            format!("Queued {count} payload(s) — open phone to pull"),
                            false,
                        );
                    }
                }
                let _ = ctx;
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn render_retrieve_panel(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: Palette,
        cfg: &crate::config::AppConfig,
        ws_count: usize,
        usb_ok: bool,
        server_ok: bool,
        ret_pulse: Option<f32>,
    ) {
        let recv = self.state.received_files.read().expect("received").clone();
        let msgs = self.state.messages.read().expect("messages").clone();
        let up_active = self.active_transfer_metrics("upload");
        let total_recv_bytes: u64 = recv.iter().map(|r| r.size).sum();
        let last_rx_rate = self
            .state
            .last_rx_rate_bps
            .lock()
            .ok()
            .and_then(|g| *g);
        let peer_name = recv
            .first()
            .map(|r| r.source_device.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.target_device_name(cfg));
        let link_short = if ws_count > 0 {
            "LIVE WS"
        } else if usb_ok {
            "USB"
        } else {
            "TCP LAN"
        };
        let (rx_rate_text, eta_text) = if let Some((_, _, bps, eta_opt)) = &up_active {
            let rate_s = if *bps > 0.0 {
                compact_rate(*bps)
            } else {
                link_short.to_string()
            };
            let eta_s = eta_opt
                .map(|s| format!("{:02}:{:02}", s / 60, s % 60))
                .unwrap_or_else(|| "00:01".to_string());
            (rate_s, eta_s)
        } else if let Some(last_bps) = last_rx_rate.filter(|_| !recv.is_empty()) {
            (
                compact_rate(last_bps),
                if ret_pulse.is_some() {
                    "00:00".to_string()
                } else {
                    "READY".to_string()
                },
            )
        } else {
            (link_short.to_string(), "—".to_string())
        };
        let has_pending = recv.iter().any(|r| r.pending_approval);
        let has_saved = recv.iter().any(|r| !r.pending_approval) || !msgs.is_empty();
        let rx_stage = if let Some((prog, _, _, _)) = &up_active {
            if *prog < 0.04 {
                OrbitalStage::Staged
            } else if *prog < 0.36 {
                OrbitalStage::Orbit
            } else if *prog < 0.88 {
                OrbitalStage::Deploy
            } else {
                OrbitalStage::Return
            }
        } else if let Some(t) = ret_pulse {
            let p = (t / 5.8).clamp(0.0, 1.0);
            if p < 0.04 {
                OrbitalStage::Staged
            } else if p < 0.36 {
                OrbitalStage::Orbit
            } else if p < 0.88 {
                OrbitalStage::Deploy
            } else {
                OrbitalStage::Return
            }
        } else if has_saved && !has_pending {
            OrbitalStage::Return
        } else {
            OrbitalStage::Staged
        };
        let rx_prog = up_active
            .as_ref()
            .map(|(p, _, _, _)| *p)
            .or_else(|| ret_pulse.map(|t| (t / 5.8).clamp(0.0, 1.0)))
            .unwrap_or(0.0);
        let avail_h = (ui.available_height() - 4.0).max(390.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;

            // LEFT COLUMN (134px): Full-Height Deep-Space Reentry Capsule & Animated Parachute Bay
            let (bay_rect, _) = ui.allocate_exact_size(Vec2::new(134.0, avail_h), Sense::hover());
            paint_parachute_descent_bay(
                ui.painter(),
                bay_rect,
                pal,
                &peer_name,
                link_short,
                ws_count > 0 || usb_ok || server_ok,
                up_active.is_some() || ret_pulse.is_some(),
                has_pending,
                has_saved,
                rx_stage,
                rx_prog,
                ret_pulse.unwrap_or(rx_prog * 3.2),
            );

            // RIGHT COLUMN: Pixel-locked 3-tier stack matching Transit 1:1
            // [ORBITAL INBOX card] -> gap(7) -> [4-stage strip(24)] -> gap(7) -> [CTA(36)]
            let right_w = ui.available_width();
            ui.vertical(|ui| {
                ui.set_width(right_w);
                let gap = 7.0_f32;
                let cta_h = 36.0_f32;
                let strip_h = 24.0_f32;
                ui.spacing_mut().item_spacing.y = gap;

                let outer_card_h = (avail_h - gap - strip_h - gap - cta_h).max(250.0);
                let inner_pad = 9.0_f32;
                let inner_w = (right_w - inner_pad * 2.0 - 2.0).max(160.0);
                let inner_h = (outer_card_h - inner_pad * 2.0 - 2.0).max(200.0);
                // Fixed heights inside card: header(32) + telemetry(38) + divider(10) + dest(36) + gaps(28) = 144
                let ret_list_h = (inner_h - 146.0).max(80.0);

                egui::Frame::new()
                    .fill(pal.card)
                    .corner_radius(CornerRadius::same(12))
                    .stroke(Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(56, 189, 248, 72),
                    ))
                    .inner_margin(egui::Margin::same(inner_pad as i8))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(inner_w, inner_h));
                        ui.set_max_size(Vec2::new(inner_w, inner_h));
                        ui.spacing_mut().item_spacing.y = 6.0;

                        // Header Row: ORBITAL INBOX + prominent bordered Clear chip + slim 20px READY pill
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(
                                    egui::RichText::new("ORBITAL INBOX")
                                        .monospace()
                                        .size(8.2)
                                        .strong()
                                        .color(pal.cyan),
                                );
                                ui.label(
                                    egui::RichText::new("Payloads")
                                        .size(12.6)
                                        .strong()
                                        .color(pal.text),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let pend_n = recv.iter().filter(|r| r.pending_approval).count();
                                    let (badge_txt, badge_col) = if up_active.is_some() {
                                        ("RX LIVE".to_string(), pal.cyan)
                                    } else if pend_n > 0 {
                                        (
                                            format!("{pend_n} READY"),
                                            Color32::from_rgb(255, 146, 102),
                                        )
                                    } else if !recv.is_empty() {
                                        (format!("{} SAVED", recv.len()), pal.green)
                                    } else {
                                        ("0 READY".to_string(), pal.muted)
                                    };
                                    orbital_status_pill(ui, &badge_txt, badge_col);
                                    if pend_n > 0 {
                                        if ctrl_chip_btn_accent(
                                            ui,
                                            pal,
                                            "Abort All",
                                            pal.error,
                                            pal.error,
                                        )
                                        .on_hover_text("Abort all pending payloads")
                                        .clicked()
                                        {
                                            let n = self.state.reject_all_pending();
                                            self.set_banner(
                                                if n == 1 {
                                                    "Aborted 1 pending payload".to_string()
                                                } else {
                                                    format!("Aborted {n} pending payloads")
                                                },
                                                false,
                                            );
                                        }
                                    } else if !recv.is_empty() || !msgs.is_empty() {
                                        if ctrl_chip_btn_accent(
                                            ui,
                                            pal,
                                            "Clear",
                                            pal.orange,
                                            pal.orange,
                                        )
                                        .on_hover_text("Clear finished inbox rows (keeps files & History)")
                                        .clicked()
                                        {
                                            let n = self.state.archive_completed_inbox();
                                            if n > 0 {
                                                self.set_banner(
                                                    "Archived to History (files kept)",
                                                    false,
                                                );
                                            }
                                        }
                                    }
                                    let (hr, hresp) =
                                        ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                    ui.painter().rect_filled(
                                        hr,
                                        CornerRadius::same(5),
                                        if hresp.hovered() {
                                            Color32::from_rgba_unmultiplied(56, 189, 248, 36)
                                        } else {
                                            pal.tile
                                        },
                                    );
                                    ui.painter().rect_stroke(
                                        hr,
                                        CornerRadius::same(5),
                                        Stroke::new(
                                            1.0_f32,
                                            if hresp.hovered() { pal.cyan } else { pal.border },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    paint_orbital_icon(
                                        ui.painter(),
                                        hr.center(),
                                        12.0,
                                        OrbitalIcon::History,
                                        if hresp.hovered() { pal.cyan } else { pal.muted },
                                    );
                                    if hresp.on_hover_text("Mission History").clicked() {
                                        self.show_history_modal = true;
                                    }
                                },
                            );
                        });

                        // 3-Cell Real Telemetry Strip (TOTAL MASS / LINK RATE / ETA)
                        ui.columns(3, |cols| {
                            let cells = [
                                ("TOTAL MASS", format_bytes(total_recv_bytes), pal.text),
                                ("LINK RATE", rx_rate_text.clone(), pal.cyan),
                                ("ETA", eta_text.clone(), pal.green),
                            ];
                            for (idx, (k, v, vc)) in cells.into_iter().enumerate() {
                                egui::Frame::new()
                                    .fill(pal.well)
                                    .corner_radius(CornerRadius::same(8))
                                    .stroke(Stroke::new(1.0_f32, pal.border))
                                    .inner_margin(egui::Margin::symmetric(2, 5))
                                    .show(&mut cols[idx], |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.vertical_centered(|ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                egui::RichText::new(k)
                                                    .monospace()
                                                    .size(7.0)
                                                    .color(pal.muted),
                                            );
                                            ui.label(
                                                egui::RichText::new(truncate_label(&v, 11))
                                                    .monospace()
                                                    .size(8.6)
                                                    .strong()
                                                    .color(vc),
                                            );
                                        });
                                    });
                            }
                        });

                        // Scrollable Incoming Payloads & Active RX List
                        ui.allocate_ui(Vec2::new(ui.available_width(), ret_list_h), |ui| {
                            orbital_scroll_area(ui, pal, "od_retrieve_list", Some(ret_list_h), |ui| {
                                    if let Some((prog, ref fname, bps, _)) = up_active {
                                        egui::Frame::new()
                                            .fill(pal.well)
                                            .corner_radius(CornerRadius::same(9))
                                            .stroke(Stroke::new(1.0_f32, pal.cyan))
                                            .inner_margin(egui::Margin::symmetric(8, 6))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                let rate_lbl = if bps > 0.0 {
                                                    format!(" • {}/s", format_bytes(bps as u64))
                                                } else {
                                                    String::new()
                                                };
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "RX {} ({}%){rate_lbl}",
                                                        truncate_label(fname, 15),
                                                        (prog * 100.0).round()
                                                    ))
                                                    .monospace()
                                                    .size(8.4)
                                                    .color(pal.cyan),
                                                );
                                                ui.add(
                                                    egui::ProgressBar::new(prog)
                                                        .desired_height(4.0)
                                                        .fill(pal.orange),
                                                );
                                            });
                                        ui.add_space(5.0);
                                    }
                                    if recv.is_empty() && msgs.is_empty() && up_active.is_none() {
                                        let empty_h = (ret_list_h - 4.0).max(112.0);
                                        let (empty_r, _) = ui.allocate_exact_size(
                                            Vec2::new(ui.available_width(), empty_h),
                                            Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            empty_r,
                                            CornerRadius::same(10),
                                            pal.well,
                                        );
                                        ui.painter().rect_stroke(
                                            empty_r,
                                            CornerRadius::same(10),
                                            Stroke::new(1.0_f32, pal.border),
                                            egui::StrokeKind::Inside,
                                        );
                                        let cc = empty_r.center();
                                        let badge_c = Pos2::new(cc.x, cc.y - 24.0);
                                        ui.painter().circle_filled(
                                            badge_c,
                                            17.0,
                                            Color32::from_rgba_unmultiplied(56, 189, 248, 24),
                                        );
                                        ui.painter().circle_stroke(
                                            badge_c,
                                            17.0,
                                            Stroke::new(
                                                1.0_f32,
                                                Color32::from_rgba_unmultiplied(56, 189, 248, 86),
                                            ),
                                        );
                                        let anim_t = ui.ctx().input(|i| i.time as f32);
                                        paint_orbital_icon_animated(
                                            ui.painter(),
                                            badge_c,
                                            17.0,
                                            OrbitalIcon::Inbox,
                                            pal.cyan,
                                            Some(anim_t),
                                        );
                                        ui.painter().text(
                                            Pos2::new(cc.x, cc.y + 8.0),
                                            Align2::CENTER_CENTER,
                                            "Drop bay armed",
                                            FontId::proportional(11.5),
                                            pal.text,
                                        );
                                        ui.painter().text(
                                            Pos2::new(cc.x, cc.y + 23.0),
                                            Align2::CENTER_CENTER,
                                            "Waiting for incoming payload",
                                            FontId::monospace(8.0),
                                            pal.muted,
                                        );
                                        let pill = Rect::from_center_size(
                                            Pos2::new(cc.x, cc.y + 44.0),
                                            Vec2::new(112.0, 17.0),
                                        );
                                        ui.painter().rect_filled(
                                            pill,
                                            CornerRadius::same(5),
                                            Color32::from_rgba_unmultiplied(34, 197, 94, 24),
                                        );
                                        ui.painter().rect_stroke(
                                            pill,
                                            CornerRadius::same(5),
                                            Stroke::new(
                                                1.0_f32,
                                                Color32::from_rgba_unmultiplied(34, 197, 94, 90),
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                        ui.painter().text(
                                            pill.center(),
                                            Align2::CENTER_CENTER,
                                            format!("{link_short} • ARMED"),
                                            FontId::monospace(7.2),
                                            pal.green,
                                        );
                                    }
                                    for (idx, r) in recv.iter().take(12).enumerate() {
                                        let (ic_glyph, accent) = payload_file_visual(&r.name, pal);
                                        let pkt = format!("PKT-{:02}", idx + 1);
                                        let src_short = short_node_label(&r.source_device, 7);
                                        egui::Frame::new()
                                            .fill(pal.well)
                                            .corner_radius(CornerRadius::same(9))
                                            .stroke(Stroke::new(1.0_f32, pal.border))
                                            .inner_margin(egui::Margin::symmetric(7, 6))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 6.0;
                                                    let (ic_rect, _) = ui.allocate_exact_size(
                                                        Vec2::splat(24.0),
                                                        Sense::hover(),
                                                    );
                                                    ui.painter().rect_filled(
                                                        ic_rect,
                                                        CornerRadius::same(6),
                                                        Color32::from_rgba_unmultiplied(
                                                            accent.r(),
                                                            accent.g(),
                                                            accent.b(),
                                                            34,
                                                        ),
                                                    );
                                                    paint_orbital_icon(
                                                        ui.painter(),
                                                        ic_rect.center(),
                                                        14.0,
                                                        ic_glyph,
                                                        accent,
                                                    );
                                                    let action_w = if r.pending_approval {
                                                        88.0_f32
                                                    } else {
                                                        74.0_f32
                                                    };
                                                    let text_w = (ui.available_width()
                                                        - action_w
                                                        - 6.0)
                                                        .max(40.0);
                                                    let sub_text = if r.pending_approval {
                                                        format!(
                                                            "{} • PENDING",
                                                            format_bytes(r.size)
                                                        )
                                                    } else {
                                                        format!(
                                                            "{} • {src_short} • {pkt}",
                                                            format_bytes(r.size)
                                                        )
                                                    };
                                                    ui.allocate_ui_with_layout(
                                                        Vec2::new(text_w, 26.0),
                                                        egui::Layout::top_down(egui::Align::LEFT),
                                                        |ui| {
                                                            ui.set_width(text_w);
                                                            ui.set_clip_rect(
                                                                ui.clip_rect()
                                                                    .intersect(ui.max_rect()),
                                                            );
                                                            ui.spacing_mut().item_spacing.y = 0.0;
                                                            ui.add(
                                                                egui::Label::new(
                                                                    egui::RichText::new(&r.name)
                                                                        .size(10.0)
                                                                        .strong()
                                                                        .color(pal.text),
                                                                )
                                                                .truncate(),
                                                            )
                                                            .on_hover_text(&r.name);
                                                            ui.add(
                                                                egui::Label::new(
                                                                    egui::RichText::new(&sub_text)
                                                                        .monospace()
                                                                        .size(7.4)
                                                                        .color(
                                                                            if r.pending_approval {
                                                                                pal.amber
                                                                            } else {
                                                                                pal.muted
                                                                            },
                                                                        ),
                                                                )
                                                                .truncate(),
                                                            )
                                                            .on_hover_text(&sub_text);
                                                        },
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if r.pending_approval {
                                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                                if ctrl_chip_btn_accent(
                                                                    ui,
                                                                    pal,
                                                                    "ABORT",
                                                                    pal.error,
                                                                    pal.error,
                                                                )
                                                                .on_hover_text("Abort payload")
                                                                .clicked()
                                                                {
                                                                    self.state.reject_pending_file(&r.id);
                                                                    self.set_banner("Aborted payload", false);
                                                                }
                                                                if ctrl_chip_btn_accent(
                                                                    ui,
                                                                    pal,
                                                                    "DOCK",
                                                                    pal.green,
                                                                    pal.green,
                                                                )
                                                                .on_hover_text("Dock into Drop Bay")
                                                                .clicked()
                                                                {
                                                                    match self.state.approve_pending_file(&r.id) {
                                                                        Ok(nm) => {
                                                                            self.retrieve_pulse_at = Some(Instant::now());
                                                                            self.set_banner(format!("Docked {nm}"), false);
                                                                        }
                                                                        Err(e) => self.set_banner(e, true),
                                                                    }
                                                                }
                                                            } else {
                                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                                let p = PathBuf::from(&r.saved_path);
                                                                let (fr, fresp) = ui.allocate_exact_size(
                                                                    Vec2::splat(20.0),
                                                                    Sense::click(),
                                                                );
                                                                ui.painter().rect_filled(
                                                                    fr,
                                                                    CornerRadius::same(5),
                                                                    if fresp.hovered() {
                                                                        Color32::from_rgba_unmultiplied(56, 189, 248, 30)
                                                                    } else {
                                                                        pal.tile
                                                                    },
                                                                );
                                                                ui.painter().rect_stroke(
                                                                    fr,
                                                                    CornerRadius::same(5),
                                                                    Stroke::new(
                                                                        1.0_f32,
                                                                        if fresp.hovered() { pal.cyan } else { pal.border },
                                                                    ),
                                                                    egui::StrokeKind::Inside,
                                                                );
                                                                paint_orbital_icon(
                                                                    ui.painter(),
                                                                    fr.center(),
                                                                    11.5,
                                                                    OrbitalIcon::Folder,
                                                                    if fresp.hovered() { pal.cyan } else { pal.muted },
                                                                );
                                                                if fresp.on_hover_text("Reveal in Explorer").clicked() {
                                                                    open_in_explorer(&p);
                                                                }
                                                                if ctrl_chip_btn(
                                                                    ui,
                                                                    pal,
                                                                    "OPEN",
                                                                    pal.cyan,
                                                                )
                                                                .on_hover_text("Open file")
                                                                .clicked()
                                                                {
                                                                    open_file_in_default_app(&p);
                                                                }
                                                            }
                                                        },
                                                    );
                                                });
                                            });
                                        ui.add_space(5.0);
                                    }
                                    for m in msgs.iter().take(6) {
                                        egui::Frame::new()
                                            .fill(pal.well)
                                            .corner_radius(CornerRadius::same(9))
                                            .stroke(Stroke::new(1.0_f32, pal.border))
                                            .inner_margin(egui::Margin::symmetric(8, 5))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "{} • {}",
                                                            short_node_label(&m.from, 8),
                                                            m.created_at
                                                        ))
                                                        .monospace()
                                                        .size(8.0)
                                                        .color(pal.muted),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            if small_link_button(
                                                                ui, pal.cyan, "Copy",
                                                            )
                                                            .clicked()
                                                            {
                                                                ctx.copy_text(m.text.clone());
                                                                self.set_banner(
                                                                    "Note copied",
                                                                    false,
                                                                );
                                                            }
                                                        },
                                                    );
                                                });
                                                ui.label(
                                                    egui::RichText::new(truncate_label(
                                                        &m.text, 40,
                                                    ))
                                                    .size(9.8)
                                                    .color(pal.text),
                                                );
                                            });
                                        ui.add_space(5.0);
                                    }
                            });
                        });

                        ui.separator();

                        // Drop Bay Destination Row
                        let dest_display = match (
                            cfg.downloads_dir
                                .parent()
                                .and_then(|p| p.file_name())
                                .and_then(|n| n.to_str()),
                            cfg.downloads_dir.file_name().and_then(|n| n.to_str()),
                        ) {
                            (Some(parent), Some(leaf)) => format!("{parent}\\{leaf}"),
                            (None, Some(leaf)) => leaf.to_string(),
                            _ => cfg.downloads_dir.display().to_string(),
                        };
                        egui::Frame::new()
                            .fill(pal.well)
                            .corner_radius(CornerRadius::same(8))
                            .stroke(Stroke::new(1.0_f32, pal.border))
                            .inner_margin(egui::Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.label(
                                            egui::RichText::new("DROP BAY DESTINATION")
                                                .monospace()
                                                .size(7.0)
                                                .color(pal.muted),
                                        );
                                        ui.label(
                                            egui::RichText::new(truncate_label(&dest_display, 23))
                                                .monospace()
                                                .size(8.8)
                                                .color(pal.text),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.x = 7.0;
                                            if small_link_button(ui, pal.cyan, "Change").clicked() {
                                                if let Some(folder) =
                                                    rfd::FileDialog::new().pick_folder()
                                                {
                                                    if let Ok(mut wcfg) = self.state.config.write()
                                                    {
                                                        wcfg.downloads_dir = folder.clone();
                                                        let _ = wcfg.save();
                                                    }
                                                    self.set_banner(
                                                        format!(
                                                            "Drop Bay: {}",
                                                            folder
                                                                .file_name()
                                                                .and_then(|n| n.to_str())
                                                                .unwrap_or("updated")
                                                        ),
                                                        false,
                                                    );
                                                }
                                            }
                                            if small_link_button(ui, pal.text, "Open").clicked() {
                                                open_folder_in_explorer(&cfg.downloads_dir);
                                            }
                                        },
                                    );
                                });
                            });
                    });

                // 4-Stage Synced EDL Descent Sequencer (exact width = right_w, matches Transit 1:1)
                render_stage_strip_synced(
                    ui,
                    pal,
                    rx_stage,
                    ["ARMED", "ENTRY", "CHUTE", "BAY"],
                    rx_prog,
                    up_active.is_some() || ret_pulse.is_some(),
                    right_w,
                );

                // Primary CTA outside card (exact width = right_w, flush with left bay bottom!)
                let pending_count = recv.iter().filter(|r| r.pending_approval).count();
                let (cta_lbl, cta_icon, cta_mode) = if pending_count == 1 {
                    ("RETRIEVE 1 PAYLOAD".to_string(), OrbitalIcon::Download, 2u8)
                } else if pending_count > 1 {
                    (format!("RETRIEVE {pending_count} PAYLOADS"), OrbitalIcon::Download, 2u8)
                } else if !recv.is_empty() {
                    ("OPEN DROP BAY".to_string(), OrbitalIcon::Folder, 1u8)
                } else {
                    ("SYNC DROP".to_string(), OrbitalIcon::Download, 0u8)
                };
                let (cta_r, cta_resp) = ui.allocate_exact_size(
                    Vec2::new(right_w, cta_h),
                    Sense::click(),
                );
                let (cta_fill, cta_stroke, cta_fg) = match cta_mode {
                    2 => (
                        if cta_resp.hovered() {
                            Color32::from_rgb(255, 108, 48)
                        } else {
                            pal.orange
                        },
                        Stroke::NONE,
                        Color32::WHITE,
                    ),
                    1 => (
                        if cta_resp.hovered() {
                            Color32::from_rgba_unmultiplied(56, 189, 248, 36)
                        } else {
                            pal.tile
                        },
                        Stroke::new(1.0_f32, pal.cyan),
                        pal.cyan,
                    ),
                    _ => (
                        if cta_resp.hovered() {
                            Color32::from_rgb(20, 28, 42)
                        } else {
                            pal.well
                        },
                        Stroke::new(
                            1.0_f32,
                            if cta_resp.hovered() {
                                Color32::from_rgba_unmultiplied(56, 189, 248, 95)
                            } else {
                                pal.border
                            },
                        ),
                        if cta_resp.hovered() { pal.text } else { pal.muted },
                    ),
                };
                ui.painter()
                    .rect_filled(cta_r, CornerRadius::same(10), cta_fill);
                if cta_stroke != Stroke::NONE {
                    ui.painter().rect_stroke(
                        cta_r,
                        CornerRadius::same(10),
                        cta_stroke,
                        egui::StrokeKind::Inside,
                    );
                }
                if cta_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let g_cta = ui.painter().layout_no_wrap(
                    cta_lbl.clone(),
                    FontId::monospace(10.0),
                    cta_fg,
                );
                let total_w = 14.0 + 7.0 + g_cta.size().x;
                let start_x = cta_r.center().x - total_w * 0.5;
                paint_orbital_icon(
                    ui.painter(),
                    Pos2::new(start_x + 7.0, cta_r.center().y),
                    14.0,
                    cta_icon,
                    cta_fg,
                );
                ui.painter().text(
                    Pos2::new(start_x + 21.0, cta_r.center().y),
                    Align2::LEFT_CENTER,
                    cta_lbl,
                    FontId::monospace(10.0),
                    cta_fg,
                );
                if cta_resp.clicked() {
                    if pending_count > 0 {
                        let (accepted, err) = self.state.approve_all_pending();
                        if !accepted.is_empty() {
                            self.retrieve_pulse_at = Some(Instant::now());
                            self.set_banner(
                                if accepted.len() == 1 {
                                    format!("Retrieved {}", accepted[0])
                                } else {
                                    format!("Retrieved {} payloads", accepted.len())
                                },
                                false,
                            );
                        } else if let Some(e) = err {
                            self.set_banner(e, true);
                        }
                    } else if !recv.is_empty() {
                        open_folder_in_explorer(&cfg.downloads_dir);
                    } else {
                        if let Some(ref tx) = self.adb_wake_tx {
                            let _ = tx.send(());
                        }
                        self.set_banner("Drop Bay synced & armed", false);
                    }
                }
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn render_control_panel(
        &mut self,
        ui: &mut egui::Ui,
        _ctx: &egui::Context,
        pal: Palette,
        cfg: &crate::config::AppConfig,
        _connect_url: &str,
        lan_ip: &str,
        ifaces: &[crate::util::LanInterface],
    ) {
        // 1. Compact PAIRING PIN telemetry strip (QR / Orbital Cloud lives exclusively in the top header)
        egui::Frame::new()
            .fill(pal.card)
            .corner_radius(CornerRadius::same(13))
            .stroke(Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(56, 189, 248, 64),
            ))
            .inner_margin(egui::Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    orbital_icon_badge(ui, OrbitalIcon::CircleDot, pal.cyan);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            egui::RichText::new("PAIRING PIN")
                                .monospace()
                                .size(7.2)
                                .strong()
                                .color(pal.cyan),
                        );
                        ui.label(
                            egui::RichText::new(&cfg.pairing_pin)
                                .monospace()
                                .size(12.2)
                                .strong()
                                .color(pal.text),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let count_label = format!("{} PAIRED", cfg.paired_tokens.len());
                        let chip_col = if cfg.paired_tokens.is_empty() {
                            pal.muted
                        } else {
                            pal.green
                        };
                        orbital_status_pill(ui, &count_label, chip_col);
                    });
                });
            });

        ui.add_space(6.0);

        // 2. Single-Box UPLINK & MESH Card (Alias + Port + LAN + 2x2 Toggle Grid — zero scrolling!)
        egui::Frame::new()
            .fill(pal.card)
            .corner_radius(CornerRadius::same(13))
            .stroke(Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(56, 189, 248, 56),
            ))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 6.0;
                orbital_card_eyebrow(
                    ui,
                    pal,
                    OrbitalIcon::Control,
                    "UPLINK & MESH",
                    pal.cyan,
                    Some((&format!("TCP {}", cfg.port), pal.cyan)),
                );

                // Row 1 & 2 share one fixed left label column (`ui.set_width` forces exact width!)
                // so both controls sit close to their labels AND end flush with the card right edge.
                let row_w = ui.available_width();
                let label_w = 68.0;
                let col_gap = 8.0;
                let ctrl_w = (row_w - label_w - col_gap).max(160.0);
                let save_w = 46.0;
                let ctrl_gap = 6.0;
                let edit_w = (ctrl_w - save_w - ctrl_gap).max(100.0);
                let row_h = 24.0;

                // Row 1: Device Alias + Save
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let (lbl_r, _) =
                        ui.allocate_exact_size(Vec2::new(label_w, row_h), Sense::hover());
                    ui.painter().text(
                        Pos2::new(lbl_r.left(), lbl_r.center().y),
                        Align2::LEFT_CENTER,
                        "Host Alias",
                        FontId::proportional(10.4),
                        pal.text,
                    );
                    ui.add_space(col_gap);
                    let te = egui::TextEdit::singleline(&mut self.device_name_draft)
                        .margin(egui::Margin::symmetric(8, 5))
                        .vertical_align(egui::Align::Center)
                        .font(FontId::monospace(9.0));
                    let resp = ui.add_sized([edit_w, row_h], te);
                    ui.add_space(ctrl_gap);
                    let save_clicked = ui
                        .add_sized(
                            [save_w, row_h],
                            egui::Button::new(
                                egui::RichText::new("Save")
                                    .monospace()
                                    .size(8.4)
                                    .strong()
                                    .color(pal.cyan),
                            )
                            .fill(pal.tile)
                            .stroke(Stroke::new(
                                1.0_f32,
                                Color32::from_rgba_unmultiplied(
                                    pal.cyan.r(),
                                    pal.cyan.g(),
                                    pal.cyan.b(),
                                    145,
                                ),
                            ))
                            .corner_radius(CornerRadius::same(6)),
                        )
                        .clicked();
                    let enter =
                        resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if save_clicked || enter {
                        let clean = self.device_name_draft.trim().to_string();
                        if !clean.is_empty() {
                            if let Ok(mut wcfg) = self.state.config.write() {
                                wcfg.device_name = clean.clone();
                                let _ = wcfg.save();
                            }
                            self.set_banner(format!("Renamed host to {clean}"), false);
                        }
                    }
                });

                // Row 2: Wi-Fi / LAN selector
                if !ifaces.is_empty() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let (lbl_r, _) =
                            ui.allocate_exact_size(Vec2::new(label_w, row_h), Sense::hover());
                        ui.painter().text(
                            Pos2::new(lbl_r.left(), lbl_r.center().y),
                            Align2::LEFT_CENTER,
                            "Wi-Fi / LAN",
                            FontId::proportional(10.4),
                            pal.text,
                        );
                        ui.add_space(col_gap);
                        let mut selected = lan_ip.to_string();
                        ui.scope(|ui| {
                            ui.spacing_mut().interact_size.y = row_h;
                            let v = ui.visuals_mut();
                            v.widgets.inactive.bg_fill = pal.well;
                            v.widgets.inactive.weak_bg_fill = pal.well;
                            v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal.tile_border);
                            v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, pal.cyan);
                            v.widgets.inactive.corner_radius = CornerRadius::same(7);
                            v.widgets.hovered.bg_fill = pal.tile;
                            v.widgets.hovered.weak_bg_fill = pal.tile;
                            v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.cyan);
                            v.widgets.hovered.corner_radius = CornerRadius::same(7);
                            v.widgets.open.bg_fill = pal.tile;
                            v.widgets.open.weak_bg_fill = pal.tile;
                            v.widgets.open.bg_stroke = Stroke::new(1.0_f32, pal.cyan);
                            v.widgets.open.corner_radius = CornerRadius::same(7);
                            egui::ComboBox::from_id_salt("od_lan_iface")
                                .width(ctrl_w)
                                .selected_text(
                                    egui::RichText::new(&selected)
                                        .monospace()
                                        .size(9.0)
                                        .color(pal.text),
                                )
                                .show_ui(ui, |ui| {
                                    for iface in ifaces {
                                        let ip_s = iface.ip.to_string();
                                        let label = format!("{ip_s} ({})", iface.name);
                                        if ui
                                            .selectable_value(
                                                &mut selected,
                                                ip_s.clone(),
                                                egui::RichText::new(label)
                                                    .monospace()
                                                    .size(8.8),
                                            )
                                            .clicked()
                                        {
                                            if let Ok(mut wcfg) = self.state.config.write() {
                                                wcfg.preferred_ip = Some(ip_s);
                                                let _ = wcfg.save();
                                            }
                                        }
                                    }
                                });
                        });
                    });
                }

                ui.separator();

                // 2x2 Compact Toggle Grid (saves ~110px vertically vs stacked rows!)
                ui.columns(2, |cols| {
                    if compact_toggle_cell(
                        &mut cols[0],
                        pal,
                        OrbitalIcon::AutoAccept,
                        "Auto-Accept",
                        if cfg.auto_accept { "Save instant" } else { "Hold DOCK/ABORT" },
                        cfg.auto_accept,
                    ) {
                        if let Ok(mut wcfg) = self.state.config.write() {
                            wcfg.auto_accept = !wcfg.auto_accept;
                            let _ = wcfg.save();
                        }
                    }
                    if compact_toggle_cell(
                        &mut cols[1],
                        pal,
                        OrbitalIcon::AutoSwitch,
                        "Auto-Switch",
                        "Jump to Inbox",
                        cfg.auto_switch_retrieve,
                    ) {
                        if let Ok(mut wcfg) = self.state.config.write() {
                            wcfg.auto_switch_retrieve = !wcfg.auto_switch_retrieve;
                            let _ = wcfg.save();
                        }
                    }
                });
                ui.columns(2, |cols| {
                    if compact_toggle_cell(
                        &mut cols[0],
                        pal,
                        OrbitalIcon::AutoCopy,
                        "Auto-Copy",
                        "Copy notes/URL",
                        cfg.auto_copy_notes,
                    ) {
                        if let Ok(mut wcfg) = self.state.config.write() {
                            wcfg.auto_copy_notes = !wcfg.auto_copy_notes;
                            let _ = wcfg.save();
                        }
                    }
                    if compact_toggle_cell(
                        &mut cols[1],
                        pal,
                        OrbitalIcon::Bolt,
                        "Login Start",
                        "Launch on boot",
                        cfg.launch_on_login,
                    ) {
                        let target = !cfg.launch_on_login;
                        match set_windows_autostart(target) {
                            Ok(()) => {
                                if let Ok(mut wcfg) = self.state.config.write() {
                                    wcfg.launch_on_login = target;
                                    let _ = wcfg.save();
                                }
                                self.set_banner(
                                    if target {
                                        "Auto-launch enabled"
                                    } else {
                                        "Auto-launch disabled"
                                    },
                                    false,
                                );
                            }
                            Err(e) => self.set_banner(e, true),
                        }
                    }
                });
                if compact_toggle_cell(
                    ui,
                    pal,
                    OrbitalIcon::History,
                    "Auto-Clear Completed",
                    if cfg.auto_clear_done {
                        "Clear finished rows on tab switch"
                    } else {
                        "Keep rows until you tap Clear"
                    },
                    cfg.auto_clear_done,
                ) {
                    if let Ok(mut wcfg) = self.state.config.write() {
                        wcfg.auto_clear_done = !wcfg.auto_clear_done;
                        let _ = wcfg.save();
                    }
                }
            });

        ui.add_space(6.0);

        // 3. Compact 3-Column TRANSPORT & SECURITY Card (Firewall | USB Bridge | Hotspot in 1 row!)
        let usb_ok = self.usb_bridged.load(Ordering::Relaxed);
        let fw_ok = matches!(self.firewall_status, FirewallStatus::Allowed);
        egui::Frame::new()
            .fill(pal.card)
            .corner_radius(CornerRadius::same(13))
            .stroke(Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(56, 189, 248, 56),
            ))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 6.0;
                let ble_st = self.ble_beacon.status();
                let (ble_lbl, ble_col, ble_tip) = if !cfg.ble_beacon_enabled {
                    (
                        "BLE OFF".to_string(),
                        pal.muted,
                        "Enable BLE discovery beacon (no PIN/tokens broadcast)".to_string(),
                    )
                } else {
                    match &ble_st {
                        BleBeaconStatus::Advertising { ip, port, nonce } => (
                            "BLE ON".to_string(),
                            pal.green,
                            format!("Advertising {ip}:{port} (nonce {nonce:08x}) — click to pause"),
                        ),
                        BleBeaconStatus::Starting => (
                            "BLE...".to_string(),
                            pal.cyan,
                            "Starting BLE discovery beacon...".to_string(),
                        ),
                        BleBeaconStatus::Unsupported(msg) | BleBeaconStatus::Error(msg) => (
                            "BLE N/A".to_string(),
                            pal.amber,
                            msg.clone(),
                        ),
                        BleBeaconStatus::Off => (
                            "BLE ON".to_string(),
                            pal.muted,
                            "Waiting for active LAN IPv4 interface".to_string(),
                        ),
                    }
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
                    paint_orbital_icon(
                        ui.painter(),
                        ic_r.center(),
                        12.0,
                        OrbitalIcon::Shield,
                        pal.cyan,
                    );
                    ui.label(
                        egui::RichText::new("TRANSPORT & SECURITY")
                            .monospace()
                            .size(8.2)
                            .strong()
                            .color(pal.cyan),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ctrl_chip_btn_accent(ui, pal, &ble_lbl, ble_col, ble_col)
                            .on_hover_text(ble_tip)
                            .clicked()
                        {
                            let target = !cfg.ble_beacon_enabled;
                            if let Ok(mut wcfg) = self.state.config.write() {
                                wcfg.ble_beacon_enabled = target;
                                let _ = wcfg.save();
                            }
                            if !target {
                                self.ble_beacon.stop();
                                self.set_banner("BLE discovery beacon paused", false);
                            } else {
                                self.ble_nonce = rand::random();
                                self.set_banner("BLE discovery beacon enabled", false);
                            }
                        }
                    });
                });

                ui.columns(3, |cols| {
                    // Column 1: Windows Firewall
                    let fw_col = if fw_ok { pal.green } else { pal.amber };
                    egui::Frame::new()
                        .fill(pal.well)
                        .corner_radius(CornerRadius::same(9))
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .inner_margin(egui::Margin::symmetric(6, 7))
                        .show(&mut cols[0], |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                orbital_icon_badge(
                                    ui,
                                    if fw_ok {
                                        OrbitalIcon::ShieldVerified
                                    } else {
                                        OrbitalIcon::Shield
                                    },
                                    fw_col,
                                );
                                ui.label(
                                    egui::RichText::new("Firewall")
                                        .size(9.5)
                                        .strong()
                                        .color(pal.text),
                                );
                                if fw_ok {
                                    orbital_status_pill(ui, "OPEN", pal.green);
                                } else if ctrl_chip_btn_accent(
                                    ui, pal, "Allow", pal.amber, pal.amber,
                                )
                                .clicked()
                                {
                                    match request_allow_firewall(cfg.port) {
                                        Ok(()) => {
                                            self.firewall_status = check_firewall_rule(cfg.port);
                                            self.set_banner("Firewall rule added", false);
                                        }
                                        Err(e) => self.set_banner(e, true),
                                    }
                                }
                            });
                        });

                    // Column 2: USB ADB Bridge
                    let u_col = if usb_ok { pal.green } else { pal.cyan };
                    egui::Frame::new()
                        .fill(pal.well)
                        .corner_radius(CornerRadius::same(9))
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .inner_margin(egui::Margin::symmetric(6, 7))
                        .show(&mut cols[1], |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                orbital_icon_badge(ui, OrbitalIcon::Usb, u_col);
                                ui.label(
                                    egui::RichText::new("USB Bridge")
                                        .size(9.5)
                                        .strong()
                                        .color(pal.text),
                                );
                                if ctrl_chip_btn_accent(
                                    ui,
                                    pal,
                                    if usb_ok { "Re-sync" } else { "Bridge" },
                                    u_col,
                                    u_col,
                                )
                                .clicked()
                                {
                                    match run_adb_reverse(cfg.port) {
                                        Ok(msg) => {
                                            self.usb_bridged.store(true, Ordering::Relaxed);
                                            self.set_banner(msg, false);
                                        }
                                        Err(e) => {
                                            self.usb_bridged.store(false, Ordering::Relaxed);
                                            self.set_banner(e, true);
                                        }
                                    }
                                }
                            });
                        });

                    // Column 3: Direct PC Hotspot
                    let info = self.hotspot.lock().map(|g| g.clone()).unwrap_or_default();
                    let busy = self.hotspot_busy.load(Ordering::Acquire);
                    let hs_col = if info.active {
                        pal.green
                    } else if info.capable {
                        pal.cyan
                    } else {
                        pal.muted
                    };
                    egui::Frame::new()
                        .fill(pal.well)
                        .corner_radius(CornerRadius::same(9))
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .inner_margin(egui::Margin::symmetric(6, 7))
                        .show(&mut cols[2], |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                orbital_icon_badge(ui, OrbitalIcon::Hotspot, hs_col);
                                ui.label(
                                    egui::RichText::new("Hotspot")
                                        .size(9.5)
                                        .strong()
                                        .color(if info.active { pal.green } else { pal.text }),
                                );
                                if busy {
                                    orbital_status_pill(ui, "CHECK", pal.muted);
                                } else if info.capable {
                                    let label = if info.active { "Stop" } else { "Start" };
                                    let col = if info.active { pal.error } else { pal.cyan };
                                    if ctrl_chip_btn_accent(ui, pal, label, col, col)
                                        .on_hover_text(if info.active {
                                            format!("{} • {}", info.ssid, info.passphrase)
                                        } else {
                                            format!("SSID \"{}\"", info.ssid)
                                        })
                                        .clicked()
                                    {
                                        let target_on = !info.active;
                                        self.hotspot_busy.store(true, Ordering::Release);
                                        let hs_ref = Arc::clone(&self.hotspot);
                                        let busy_ref = Arc::clone(&self.hotspot_busy);
                                        let st_ref = Arc::clone(&self.state);
                                        std::thread::spawn(move || {
                                            let next = set_hotspot_enabled(target_on);
                                            if next.active {
                                                std::thread::sleep(
                                                    std::time::Duration::from_millis(900),
                                                );
                                            }
                                            if let Ok(mut wcfg) = st_ref.config.write() {
                                                if next.active {
                                                    wcfg.preferred_ip =
                                                        Some("192.168.137.1".to_string());
                                                } else if wcfg.preferred_ip.as_deref()
                                                    == Some("192.168.137.1")
                                                {
                                                    wcfg.preferred_ip = None;
                                                }
                                                let _ = wcfg.save();
                                            }
                                            if let Ok(mut guard) = hs_ref.lock() {
                                                *guard = next;
                                            }
                                            busy_ref.store(false, Ordering::Release);
                                            st_ref.trigger_repaint();
                                        });
                                    }
                                } else {
                                    orbital_status_pill(ui, "OFF", pal.muted);
                                }
                            });
                        });
                });
            });

        ui.add_space(6.0);

        // 4. Collapsible MISSION LOG bar (fits neatly at bottom with zero scroll when collapsed!)
        let logs = self.state.activity_log.lock().expect("logs").clone();
        egui::Frame::new()
            .fill(pal.card)
            .corner_radius(CornerRadius::same(13))
            .stroke(Stroke::new(1.0_f32, pal.border))
            .inner_margin(egui::Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let (hdr_r, hdr_resp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 20.0),
                    Sense::click(),
                );
                let ic_col = if self.log_expanded { pal.cyan } else { pal.muted };
                paint_orbital_icon(
                    ui.painter(),
                    Pos2::new(hdr_r.left() + 10.0, hdr_r.center().y),
                    13.5,
                    OrbitalIcon::Terminal,
                    ic_col,
                );
                ui.painter().text(
                    Pos2::new(hdr_r.left() + 24.0, hdr_r.center().y),
                    Align2::LEFT_CENTER,
                    "MISSION LOG",
                    FontId::monospace(8.4),
                    if self.log_expanded { pal.cyan } else { pal.muted },
                );
                let count_txt = format!("{}", logs.len());
                let pill_r = Rect::from_center_size(
                    Pos2::new(hdr_r.right() - 13.0, hdr_r.center().y),
                    Vec2::new(26.0, 15.0),
                );
                ui.painter()
                    .rect_filled(pill_r, CornerRadius::same(4), pal.well);
                ui.painter().rect_stroke(
                    pill_r,
                    CornerRadius::same(4),
                    Stroke::new(1.0_f32, pal.border),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    pill_r.center(),
                    Align2::CENTER_CENTER,
                    count_txt,
                    FontId::monospace(7.5),
                    pal.muted,
                );
                if hdr_resp.on_hover_text("Click to expand or collapse full log").clicked() {
                    self.log_expanded = !self.log_expanded;
                }

                if self.log_expanded {
                    ui.add_space(6.0);
                    let log_h = (ui.available_height() - 48.0).clamp(80.0, 200.0);
                    egui::Frame::new()
                        .fill(pal.well)
                        .corner_radius(CornerRadius::same(8))
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            orbital_scroll_area(ui, pal, "od_mission_log_well", Some(log_h), |ui| {
                                if logs.is_empty() {
                                    ui.label(
                                        egui::RichText::new("No telemetry events yet.")
                                            .monospace()
                                            .size(8.4)
                                            .color(pal.muted),
                                    );
                                } else {
                                    for line in logs.iter().take(24) {
                                        ui.label(
                                            egui::RichText::new(line)
                                                .monospace()
                                                .size(8.2)
                                                .color(pal.muted),
                                        );
                                    }
                                    ui.add_space(4.0);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if small_link_button(ui, pal.error, "Clear Log").clicked() {
                                                if let Ok(mut g) = self.state.activity_log.lock() {
                                                    g.clear();
                                                }
                                            }
                                        },
                                    );
                                }
                            });
                        });
                } else {
                    // Subtle live telemetry spacer card fills remaining tall-window height with zero empty gap
                    let rem = ui.available_height() - 32.0;
                    if rem > 36.0 {
                        ui.add_space(6.0);
                        let (fill_r, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), (rem - 16.0).max(24.0)),
                            Sense::click(),
                        );
                        ui.painter().rect_filled(fill_r, CornerRadius::same(8), pal.well);
                        ui.painter().rect_stroke(
                            fill_r,
                            CornerRadius::same(8),
                            Stroke::new(1.0_f32, pal.border),
                            egui::StrokeKind::Inside,
                        );
                        if logs.is_empty() {
                            ui.painter().text(
                                fill_r.center(),
                                Align2::CENTER_CENTER,
                                "TELEMETRY NOMINAL • NO EVENTS",
                                FontId::monospace(7.6),
                                pal.muted,
                            );
                        } else {
                            let max_lines = ((fill_r.height() - 14.0) / 14.0).floor().max(1.0) as usize;
                            for (i, line) in logs.iter().take(max_lines).enumerate() {
                                ui.painter().text(
                                    Pos2::new(fill_r.left() + 9.0, fill_r.top() + 10.0 + i as f32 * 14.0),
                                    Align2::LEFT_TOP,
                                    truncate_label(line, 54),
                                    FontId::monospace(7.6),
                                    pal.muted,
                                );
                            }
                        }
                    }
                }
                ui.add_space(6.0);
                // Intentional Stop Server / Quit button with authentic IEC ⏻ power symbol
                let (qr, qresp) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 24.0),
                    Sense::click(),
                );
                let qbg = if qresp.hovered() {
                    pal.error_bg
                } else {
                    pal.well
                };
                let qstroke = if qresp.hovered() {
                    pal.error
                } else {
                    Color32::from_rgba_unmultiplied(248, 113, 113, 95)
                };
                ui.painter().rect_filled(qr, CornerRadius::same(7), qbg);
                ui.painter().rect_stroke(
                    qr,
                    CornerRadius::same(7),
                    Stroke::new(1.0_f32, qstroke),
                    egui::StrokeKind::Inside,
                );
                let q_lbl = "QUIT ORBITALDROP (STOP SERVER)";
                let gq = ui.painter().layout_no_wrap(
                    q_lbl.to_string(),
                    FontId::monospace(8.2),
                    pal.error,
                );
                let q_start = qr.center().x - (13.0 + 6.0 + gq.size().x) * 0.5;
                paint_orbital_icon(
                    ui.painter(),
                    Pos2::new(q_start + 6.5, qr.center().y),
                    13.0,
                    OrbitalIcon::Power,
                    pal.error,
                );
                ui.painter().text(
                    Pos2::new(q_start + 19.0, qr.center().y),
                    Align2::LEFT_CENTER,
                    q_lbl,
                    FontId::monospace(8.2),
                    pal.error,
                );
                if qresp.on_hover_text("Fully stop server and exit app").clicked() {
                    self.quitting.store(true, Ordering::Release);
                    _ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
    }

    fn render_history_modal(&mut self, ctx: &egui::Context, pal: Palette) {
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("od_hist_scrim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    r,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(3, 5, 11, 212),
                );
                if resp.clicked() {
                    self.show_history_modal = false;
                }
            });

        let items = self
            .state
            .history
            .read()
            .map(|h| h.clone())
            .unwrap_or_default();
        egui::Area::new(egui::Id::new("od_hist_modal"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.card)
                    .corner_radius(CornerRadius::same(16))
                    .stroke(Stroke::new(
                        1.1_f32,
                        Color32::from_rgba_unmultiplied(56, 189, 248, 125),
                    ))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(326.0);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.horizontal(|ui| {
                            paint_orbital_icon(
                                ui.painter(),
                                ui.cursor().min + Vec2::new(7.0, 9.0),
                                14.0,
                                OrbitalIcon::History,
                                pal.cyan,
                            );
                            ui.add_space(18.0);
                            ui.label(
                                egui::RichText::new("MISSION HISTORY")
                                    .monospace()
                                    .size(10.5)
                                    .strong()
                                    .color(pal.text),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if small_link_button(ui, pal.muted, "Close").clicked() {
                                        self.show_history_modal = false;
                                    }
                                    if !items.is_empty()
                                        && ctrl_chip_btn_accent(
                                            ui,
                                            pal,
                                            "Clear",
                                            pal.error,
                                            pal.error,
                                        )
                                        .on_hover_text("Clear history log (keeps saved files)")
                                        .clicked()
                                    {
                                        self.state.clear_history();
                                        self.set_banner("History cleared (files kept)", false);
                                    }
                                },
                            );
                        });
                        ui.separator();
                        orbital_scroll_area(ui, pal, "od_hist_list", Some(280.0), |ui| {
                            if items.is_empty() {
                                ui.vertical_centered(|ui| {
                                    ui.add_space(28.0);
                                    ui.label(
                                        egui::RichText::new("No archived transfers yet.")
                                            .monospace()
                                            .size(9.0)
                                            .color(pal.muted),
                                    );
                                    ui.label(
                                        egui::RichText::new("Metadata only — saved files stay in Drop Bay.")
                                            .monospace()
                                            .size(7.6)
                                            .color(pal.muted),
                                    );
                                    ui.add_space(28.0);
                                });
                            } else {
                                for h in items.iter() {
                                    let is_tx = h.direction == "tx";
                                    let dir_col = if is_tx { pal.orange } else { pal.green };
                                    let dir_tag = if is_tx { "TX" } else { "RX" };
                                    egui::Frame::new()
                                        .fill(pal.well)
                                        .corner_radius(CornerRadius::same(8))
                                        .stroke(Stroke::new(1.0_f32, pal.border))
                                        .inner_margin(egui::Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                let (br, _) = ui.allocate_exact_size(
                                                    Vec2::new(22.0, 15.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect_filled(
                                                    br,
                                                    CornerRadius::same(4),
                                                    Color32::from_rgba_unmultiplied(
                                                        dir_col.r(),
                                                        dir_col.g(),
                                                        dir_col.b(),
                                                        34,
                                                    ),
                                                );
                                                ui.painter().text(
                                                    br.center(),
                                                    Align2::CENTER_CENTER,
                                                    dir_tag,
                                                    FontId::monospace(7.0),
                                                    dir_col,
                                                );
                                                let has_file = h
                                                    .saved_path
                                                    .as_ref()
                                                    .map(|sp| PathBuf::from(sp).is_file())
                                                    .unwrap_or(false);
                                                let action_w = if has_file { 62.0_f32 } else { 0.0_f32 };
                                                let text_w = (ui.available_width()
                                                    - action_w
                                                    - if has_file { 6.0 } else { 0.0 })
                                                    .max(40.0);
                                                let h_sub = format!(
                                                    "{} • {} • {}",
                                                    format_bytes(h.size),
                                                    short_node_label(&h.peer, 8),
                                                    h.at
                                                );
                                                ui.allocate_ui_with_layout(
                                                    Vec2::new(text_w, 25.0),
                                                    egui::Layout::top_down(egui::Align::LEFT),
                                                    |ui| {
                                                        ui.set_width(text_w);
                                                        ui.set_clip_rect(
                                                            ui.clip_rect()
                                                                .intersect(ui.max_rect()),
                                                        );
                                                        ui.spacing_mut().item_spacing.y = 0.0;
                                                        ui.add(
                                                            egui::Label::new(
                                                                egui::RichText::new(&h.name)
                                                                    .size(9.4)
                                                                    .strong()
                                                                    .color(pal.text),
                                                            )
                                                            .truncate(),
                                                        )
                                                        .on_hover_text(&h.name);
                                                        ui.add(
                                                            egui::Label::new(
                                                                egui::RichText::new(&h_sub)
                                                                    .monospace()
                                                                    .size(7.2)
                                                                    .color(pal.muted),
                                                            )
                                                            .truncate(),
                                                        )
                                                        .on_hover_text(&h_sub);
                                                    },
                                                );
                                                if let Some(ref sp) = h.saved_path {
                                                    let p = PathBuf::from(sp);
                                                    if p.is_file() {
                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(egui::Align::Center),
                                                            |ui| {
                                                                ui.spacing_mut().item_spacing.x = 5.0;
                                                                if small_link_button(ui, pal.muted, "Dir").on_hover_text("Reveal in Explorer").clicked() {
                                                                    open_in_explorer(&p);
                                                                }
                                                                if small_link_button(ui, pal.cyan, "Open").on_hover_text("Open file").clicked() {
                                                                    open_file_in_default_app(&p);
                                                                }
                                                            },
                                                        );
                                                    }
                                                }
                                            });
                                        });
                                    ui.add_space(4.0);
                                }
                            }
                        });
                    });
            });
    }

    fn render_qr_modal(
        &mut self,
        ctx: &egui::Context,
        pal: Palette,
        cfg: &crate::config::AppConfig,
        connect_url: &str,
        lan_ip: &str,
    ) {
        // Gentle ambient orbital animation only while QR modal is open (0% CPU when closed)
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
        let t = ctx.input(|i| i.time) as f32;
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("od_qr_scrim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    r,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(3, 5, 11, 212),
                );
                if resp.clicked() {
                    self.show_qr_modal = false;
                }
            });

        let (ga_rgb, gb_rgb, gc_rgb) = palette_accents_for_seed(self.qr_galaxy_seed);
        let (ga, gb, gc) = if self.qr_mode_classic {
            (
                Color32::from_rgb(ga_rgb[0], ga_rgb[1], ga_rgb[2]),
                Color32::from_rgb(gb_rgb[0], gb_rgb[1], gb_rgb[2]),
                Color32::from_rgb(gc_rgb[0], gc_rgb[1], gc_rgb[2]),
            )
        } else {
            (self.cloud_accent, self.cloud_accent2, Color32::from_rgb(224, 245, 255))
        };
        let active_name = if self.qr_mode_classic {
            self.qr_galaxy_name
        } else {
            self.cloud_palette_name
        };

        egui::Area::new(egui::Id::new("od_qr_modal"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(Color32::from_rgb(5, 8, 16))
                    .corner_radius(CornerRadius::same(24))
                    .stroke(Stroke::new(
                        1.2_f32,
                        Color32::from_rgba_unmultiplied(ga.r(), ga.g(), ga.b(), 145),
                    ))
                    .inner_margin(egui::Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_width(310.0);
                        ui.spacing_mut().item_spacing.y = 8.0;

                        ui.horizontal(|ui| {
                            let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            paint_orbital_icon(ui.painter(), ic_r.center(), 14.0, OrbitalIcon::CloudBeacon, ga);
                            ui.label(
                                egui::RichText::new(if self.qr_mode_classic {
                                    "GALAXY QR"
                                } else {
                                    "ORBITAL CLOUD"
                                })
                                .monospace()
                                .size(9.4)
                                .strong()
                                .color(pal.text),
                            );
                            // Toggle chip between non-square Apple-style Particle Cloud & standard QR fallback
                            if ctrl_chip_btn_accent(
                                ui,
                                pal,
                                if self.qr_mode_classic { "Cloud" } else { "QR" },
                                ga,
                                ga,
                            )
                            .on_hover_text(if self.qr_mode_classic {
                                "Switch to Orbital Particle Cloud"
                            } else {
                                "Switch to standard camera-scannable QR"
                            })
                            .clicked()
                            {
                                self.qr_mode_classic = !self.qr_mode_classic;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if header_icon_btn(ui, pal, false, true, false, "Close Beacon", OrbitalIcon::Close)
                                    .clicked()
                                {
                                    self.show_qr_modal = false;
                                }
                            });
                        });

                        ui.vertical_centered(|ui| {
                            let (frame_r, _) =
                                ui.allocate_exact_size(Vec2::new(292.0, 246.0), Sense::hover());
                            let center = frame_r.center();
                            let p = ui.painter();

                            if self.qr_mode_classic {
                                // Silky anti-aliased spiral galaxy nebula texture behind Classic Galaxy QR
                                if let Some(neb) = &self.qr_nebula_texture {
                                    p.image(
                                        neb.id(),
                                        frame_r,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                }
                                if let Some(tex) = &self.qr_texture {
                                    let qr_rect = Rect::from_center_size(center, Vec2::splat(198.0));
                                    p.image(
                                        tex.id(),
                                        qr_rect,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                }
                            } else {
                                // Apple-style animated breathing Spherical Particle Cloud Orb (ZERO squares!)
                                let orb_px = 232.0_f32;
                                let orb_r = orb_px * ORB_RADIUS_FRAC;
                                // Soft ambient spherical aura radiating gently behind the particle cloud
                                let breathe = 0.94 + 0.06 * (t * 1.4).sin();
                                for (mul, col, a) in [
                                    (1.18_f32, gb, 20u8),
                                    (1.08_f32, ga, 32u8),
                                ] {
                                    p.circle_filled(
                                        center,
                                        orb_r * mul * breathe,
                                        Color32::from_rgba_unmultiplied(
                                            col.r(),
                                            col.g(),
                                            col.b(),
                                            a,
                                        ),
                                    );
                                }
                                // Rendered high-DPI 2,100-particle swirling sphere with embedded 64-bit star rings
                                if let Some(cloud_tex) = &self.cloud_texture {
                                    let orb_rect = Rect::from_center_size(center, Vec2::splat(orb_px));
                                    p.image(
                                        cloud_tex.id(),
                                        orb_rect,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                }
                                // Gently swirling outer corona particles strictly outside the calibrated ring (`r > 1.02 * orb_r`)
                                for i in 0..42u64 {
                                    let h = (self.qr_galaxy_seed.wrapping_mul(6364136223846793005))
                                        .wrapping_add(i.wrapping_mul(1442695040888963407));
                                    let base_a = ((h >> 32) & 0xFFFF) as f32 / 65535.0 * std::f32::consts::TAU;
                                    let r_frac = 1.02 + (((h >> 16) & 0xFFFF) as f32 / 65535.0) * 0.24;
                                    let speed = if i % 2 == 0 { 0.14 } else { -0.10 };
                                    let ang = base_a + t * speed + (t * 0.9 + i as f32).sin() * 0.05;
                                    let pr = orb_r * r_frac;
                                    let pt = Pos2::new(center.x + ang.cos() * pr, center.y + ang.sin() * pr);
                                    let twinkle = 0.35 + 0.65 * (t * 2.0 + i as f32 * 0.7).sin().abs();
                                    let col = match i % 3 {
                                        0 => gc,
                                        1 => ga,
                                        _ => gb,
                                    };
                                    p.circle_filled(
                                        pt,
                                        if i % 6 == 0 { 1.7 } else { 1.0 },
                                        Color32::from_rgba_unmultiplied(
                                            col.r(),
                                            col.g(),
                                            col.b(),
                                            (twinkle * 180.0) as u8,
                                        ),
                                    );
                                }
                            }

                            ui.add_space(5.0);
                            ui.label(
                                egui::RichText::new(&cfg.pairing_pin)
                                    .monospace()
                                    .size(25.0)
                                    .strong()
                                    .color(pal.text),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "FREQ {lan_ip}:{}  •  {active_name}",
                                    cfg.port
                                ))
                                .monospace()
                                .size(8.2)
                                .color(pal.muted),
                            );
                        });

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let third = (ui.available_width() - 10.0) / 3.0;
                            if ui
                                .add_sized(
                                    [third, 29.0],
                                    egui::Button::new(
                                        egui::RichText::new("New Galaxy")
                                            .monospace()
                                            .size(8.4)
                                            .strong()
                                            .color(pal.purple),
                                    )
                                    .fill(pal.tile)
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        Color32::from_rgba_unmultiplied(192, 132, 252, 150),
                                    ))
                                    .corner_radius(CornerRadius::same(8)),
                                )
                                .on_hover_text("Morph into a new random galaxy QR (same PIN)")
                                .clicked()
                            {
                                self.qr_galaxy_seed = random_galaxy_seed();
                            }
                            if ui
                                .add_sized(
                                    [third, 29.0],
                                    egui::Button::new(
                                        egui::RichText::new("Copy Link")
                                            .monospace()
                                            .size(8.4)
                                            .strong()
                                            .color(pal.cyan),
                                    )
                                    .fill(pal.tile)
                                    .stroke(Stroke::new(1.0_f32, pal.cyan))
                                    .corner_radius(CornerRadius::same(8)),
                                )
                                .clicked()
                            {
                                ctx.copy_text(connect_url.to_string());
                                self.set_banner("Pair link copied", false);
                            }
                            if ui
                                .add_sized(
                                    [third, 29.0],
                                    egui::Button::new(
                                        egui::RichText::new("New PIN")
                                            .monospace()
                                            .size(8.4)
                                            .strong()
                                            .color(pal.text),
                                    )
                                    .fill(pal.tile)
                                    .stroke(Stroke::new(1.0_f32, pal.tile_border))
                                    .corner_radius(CornerRadius::same(8)),
                                )
                                .clicked()
                            {
                                if let Ok(mut wcfg) = self.state.config.write() {
                                    let _ = wcfg.rotate_pairing();
                                }
                                self.qr_galaxy_seed = random_galaxy_seed();
                                self.set_banner("Rotated PIN & galaxy QR", false);
                            }
                        });

                        ui.horizontal(|ui| {
                            let count = cfg.paired_tokens.len();
                            orbital_status_pill(
                                ui,
                                &format!("{count} PAIRED"),
                                if count > 0 { pal.green } else { pal.muted },
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if count > 0
                                    && small_link_button(ui, pal.error, "Revoke All").clicked()
                                {
                                    if let Ok(mut wcfg) = self.state.config.write() {
                                        let _ = wcfg.revoke_all_devices();
                                    }
                                    self.qr_galaxy_seed = random_galaxy_seed();
                                    self.set_banner("Revoked all paired phones", false);
                                }
                            });
                        });
                    });
            });
    }
}

// ---------- Painter Graphics (Matches OrbitalRocketWin.html & WindowsTrayPopover.html) ----------

fn paint_rocket_badge(painter: &egui::Painter, rect: Rect, pal: Palette) {
    painter.rect_filled(rect, CornerRadius::same(7), Color32::from_rgb(21, 27, 38));
    painter.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, Color32::from_rgb(40, 50, 68)),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let tip = Pos2::new(c.x + 4.0, c.y - 6.0);
    let left = Pos2::new(c.x - 5.0, c.y + 1.0);
    let right = Pos2::new(c.x + 1.0, c.y + 7.0);
    painter.add(egui::Shape::convex_polygon(
        vec![tip, Pos2::new(c.x + 4.0, c.y + 1.0), right, Pos2::new(c.x - 1.0, c.y + 3.0), left],
        pal.orange,
        Stroke::NONE,
    ));
    painter.circle_filled(Pos2::new(c.x + 1.0, c.y - 1.0), 1.8, pal.bar);
}

#[allow(clippy::too_many_arguments)]
fn paint_rocket_launch_bay(
    painter: &egui::Painter,
    rect: Rect,
    pal: Palette,
    target_label: &str,
    lan_ip: &str,
    linked: bool,
    stage: OrbitalStage,
    progress: f32,
    staged_count: usize,
    staged_colors: &[Color32],
) {
    painter.rect_filled(rect, CornerRadius::same(12), pal.bay);
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0_f32, pal.border),
        egui::StrokeKind::Inside,
    );

    // Subtle cyan grid (18px)
    let grid_col = Color32::from_rgba_unmultiplied(56, 189, 248, 11);
    let mut gx = rect.left() + 18.0;
    while gx < rect.right() {
        painter.line_segment([Pos2::new(gx, rect.top() + 2.0), Pos2::new(gx, rect.bottom() - 2.0)], Stroke::new(1.0_f32, grid_col));
        gx += 18.0;
    }
    let mut gy = rect.top() + 18.0;
    while gy < rect.bottom() {
        painter.line_segment([Pos2::new(rect.left() + 2.0, gy), Pos2::new(rect.right() - 2.0, gy)], Stroke::new(1.0_f32, grid_col));
        gy += 18.0;
    }

    // Starfield dots
    for (fx, fy, col) in [
        (0.20, 0.18, Color32::from_rgba_unmultiplied(255, 255, 255, 130)),
        (0.76, 0.14, Color32::from_rgba_unmultiplied(56, 189, 248, 150)),
        (0.84, 0.48, Color32::from_rgba_unmultiplied(255, 255, 255, 95)),
        (0.26, 0.58, Color32::from_rgba_unmultiplied(255, 90, 31, 110)),
    ] {
        painter.circle_filled(
            Pos2::new(rect.left() + rect.width() * fx, rect.top() + rect.height() * fy),
            1.2,
            col,
        );
    }

    // Top readout
    let pct = (progress.clamp(0.0, 1.0) * 100.0).round() as u32;
    painter.text(
        Pos2::new(rect.left() + 9.0, rect.top() + 9.0),
        Align2::LEFT_TOP,
        "● ORBIT",
        FontId::monospace(8.5),
        if linked { pal.green } else { pal.muted },
    );
    painter.text(
        Pos2::new(rect.right() - 9.0, rect.top() + 9.0),
        Align2::RIGHT_TOP,
        format!("{pct}%"),
        FontId::monospace(8.5),
        pal.muted,
    );
    let stage_txt = match stage {
        OrbitalStage::Staged => "T-00:00 • STAGED",
        OrbitalStage::Orbit => "T+00:02 • ORBIT",
        OrbitalStage::Deploy => "T+00:04 • DEPLOY",
        OrbitalStage::Return => "T+00:06 • RETURN",
    };
    painter.text(
        Pos2::new(rect.left() + 9.0, rect.top() + 21.0),
        Align2::LEFT_TOP,
        stage_txt,
        FontId::monospace(8.5),
        pal.cyan,
    );

    let cx = rect.left() + rect.width() * 0.60;
    let target_y = rect.top() + 62.0;
    let pad_y = rect.bottom() - 28.0;

    // Target planetary destination orb (shaded planet + ring + crisp callsign band!)
    let ring_col = if linked { pal.green } else { pal.muted };
    let planet_call = orbital_planet_callsign(target_label, false);
    paint_planet_orb(
        painter,
        Pos2::new(cx, target_y),
        20.0,
        planet_kind_for(&planet_call),
        ring_col,
        linked,
    );
    let name_r = Rect::from_center_size(Pos2::new(cx, target_y + 12.0), Vec2::new(50.0, 13.5));
    painter.rect_filled(name_r, CornerRadius::same(4), Color32::from_rgba_unmultiplied(10, 15, 25, 228));
    painter.rect_stroke(
        name_r,
        CornerRadius::same(4),
        Stroke::new(0.85_f32, Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 150)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        name_r.center(),
        Align2::CENTER_CENTER,
        &planet_call,
        FontId::monospace(6.9),
        pal.text,
    );

    // Vertical dashed trajectory
    let mut y = target_y + 24.0;
    while y < pad_y - 125.0 {
        painter.line_segment(
            [Pos2::new(cx, y), Pos2::new(cx, (y + 4.0).min(pad_y - 125.0))],
            Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 150)),
        );
        y += 8.5;
    }

    // LC-39A / Mechazilla-style steel truss launch tower
    let tx = rect.left() + 12.0;
    let tw = 16.0_f32;
    let tower_top = pad_y - 148.0;
    let rail_col = Color32::from_rgb(71, 85, 105);
    let rail_hi = Color32::from_rgb(148, 163, 184);
    let truss_col = Color32::from_rgb(51, 65, 85);
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(tx + 1.5, tower_top), Pos2::new(tx + tw - 1.5, pad_y)),
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(12, 18, 28, 170),
    );
    for cx_col in [tx, tx + tw - 2.6] {
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(cx_col, tower_top), Pos2::new(cx_col + 2.6, pad_y)),
            CornerRadius::ZERO,
            rail_col,
        );
    }
    painter.line_segment(
        [Pos2::new(tx, tower_top), Pos2::new(tx, pad_y)],
        Stroke::new(0.7_f32, rail_hi),
    );
    let bay_h = (pad_y - tower_top) / 6.0;
    for i in 0..6 {
        let y0 = tower_top + i as f32 * bay_h;
        let y1 = y0 + bay_h;
        painter.line_segment(
            [Pos2::new(tx + 1.5, y0), Pos2::new(tx + tw - 1.5, y0)],
            Stroke::new(1.0_f32, rail_hi),
        );
        painter.line_segment(
            [Pos2::new(tx + 2.2, y0 + 1.0), Pos2::new(tx + tw - 2.2, y1 - 1.0)],
            Stroke::new(0.85_f32, truss_col),
        );
        painter.line_segment(
            [Pos2::new(tx + tw - 2.2, y0 + 1.0), Pos2::new(tx + 2.2, y1 - 1.0)],
            Stroke::new(0.85_f32, truss_col),
        );
    }
    let mast_x = tx + tw * 0.5;
    painter.line_segment(
        [Pos2::new(mast_x, tower_top), Pos2::new(mast_x, tower_top - 14.0)],
        Stroke::new(1.2_f32, rail_hi),
    );
    painter.circle_filled(Pos2::new(mast_x, tower_top - 15.0), 1.9, pal.orange);
    let arm_y = tower_top + 42.0;
    let arm_x0 = tx + tw;
    let arm_x1 = arm_x0 + 17.0;
    painter.line_segment(
        [Pos2::new(arm_x0, arm_y - 2.0), Pos2::new(arm_x1, arm_y - 2.0)],
        Stroke::new(1.2_f32, rail_hi),
    );
    painter.line_segment(
        [Pos2::new(arm_x0, arm_y + 2.5), Pos2::new(arm_x1, arm_y + 1.0)],
        Stroke::new(1.0_f32, rail_col),
    );
    painter.line_segment(
        [Pos2::new(arm_x0 + 6.0, arm_y - 2.0), Pos2::new(arm_x0 + 11.0, arm_y + 1.8)],
        Stroke::new(0.8_f32, truss_col),
    );
    painter.circle_filled(Pos2::new(arm_x1 + 0.5, arm_y - 0.5), 1.7, pal.cyan);
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(rect.left() + 8.0, pad_y), Pos2::new(rect.right() - 8.0, pad_y + 6.0)),
        CornerRadius::same(2),
        Color32::from_rgb(35, 44, 61),
    );
    painter.line_segment(
        [Pos2::new(rect.left() + 9.0, pad_y + 0.5), Pos2::new(rect.right() - 9.0, pad_y + 0.5)],
        Stroke::new(0.8_f32, Color32::from_rgb(100, 116, 139)),
    );
    for sx in [tx - 1.0, tx + 6.0, tx + 13.0] {
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(sx, pad_y + 1.5), Vec2::new(4.0, 3.0)),
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(245, 158, 11, 135),
        );
    }
    let short_ip = if lan_ip.starts_with("192.168.137.") {
        "TERRA-PAD • HOT"
    } else if lan_ip == "127.0.0.1" {
        "TERRA-PAD • USB"
    } else {
        "TERRA-PAD • LAN"
    };
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 12.0),
        Align2::CENTER_CENTER,
        short_ip,
        FontId::monospace(7.2),
        pal.muted,
    );

    // SpaceX Falcon 9 Block 5 6.8s Choreographed Launch → Fairing Jettison → Payload Dissolve → RTN!
    // Stops rocket nose just ~4px below target ring rim so payloads visibly glide UP into the green ring!
    let p_norm = progress.clamp(0.0, 1.0);
    let max_lift = (pad_y - target_y - 196.0).max(52.0);
    let start_open = if staged_count > 0 { 1.0_f32 } else { 0.72_f32 };
    let (
        lift,
        flame_alpha,
        fairing_open,
        fairing_drift,
        fairing_alpha,
        leg_deploy,
        fin_angle,
        show_payload,
        payload_t,
        dock_ripple,
        retro_burn,
    ) = if stage == OrbitalStage::Staged && p_norm <= 0.005 {
        (0.0, 0.0, start_open, 0.0, 1.0, 1.0, 0.0, false, 0.0, 0.0, false)
    } else if p_norm < 0.16 {
        let t = ease_in_out_cubic((p_norm / 0.16).clamp(0.0, 1.0));
        (0.0, 0.56 * t, start_open * (1.0 - t), 0.0, 1.0, 1.0, 0.0, false, 0.0, 0.0, false)
    } else if p_norm < 0.50 {
        let t = ((p_norm - 0.16) / 0.34).clamp(0.0, 1.0);
        let eased = ease_in_out_cubic(t);
        let legs = (1.0 - (t / 0.20).clamp(0.0, 1.0)).max(0.0);
        let meco = if t > 0.80 { 1.0 - (t - 0.80) / 0.20 } else { 1.0 };
        let throttle = (0.74 + 0.26 * (1.0 - (t - 0.4).abs().min(0.6))) * meco;
        (max_lift * eased, throttle, 0.0, 0.0, 1.0, legs, 0.0, false, 0.0, 0.0, false)
    } else if p_norm < 0.76 {
        let t = ((p_norm - 0.50) / 0.26).clamp(0.0, 1.0);
        let f_open = ease_out_cubic((t / 0.42).clamp(0.0, 1.0));
        let f_drift = ease_in_out_cubic(t);
        let f_alpha = (1.0 - ((t - 0.28) / 0.72).clamp(0.0, 1.0)).powf(1.25);
        let ripple = if t > 0.48 { (t - 0.48) / 0.52 } else { 0.0 };
        (max_lift, 0.14 * (1.0 - t), f_open, f_drift, f_alpha, 0.0, 0.40 * t, true, t, ripple, false)
    } else {
        let t = ((p_norm - 0.76) / 0.24).clamp(0.0, 1.0);
        let desc = ease_in_out_cubic(t);
        let legs = ((t - 0.56) / 0.36).clamp(0.0, 1.0);
        let burn = if t > 0.88 {
            ((1.0 - t) / 0.12).clamp(0.0, 1.0) * 0.82
        } else {
            0.72
        };
        let reset_fairing = if t > 0.80 { (t - 0.80) / 0.20 } else { 0.0 };
        (
            max_lift * (1.0 - desc),
            burn,
            0.70 * reset_fairing,
            0.0,
            reset_fairing,
            legs,
            (1.0 - legs) * 0.9,
            false,
            1.0,
            (1.0 - t * 1.5).clamp(0.0, 1.0),
            true,
        )
    };

    // Dual concentric green orbital absorption ripples inside target ring when payloads dissolve!
    if dock_ripple > 0.02 {
        for off in [0.0_f32, 0.25] {
            let rt = ((dock_ripple - off) / (1.0 - off)).clamp(0.0, 1.0);
            if rt <= 0.01 {
                continue;
            }
            let rr = 21.0 + rt * 22.0;
            let ra = ((1.0 - rt) * 200.0) as u8;
            painter.circle_stroke(
                Pos2::new(cx, target_y),
                rr,
                Stroke::new(
                    1.6_f32,
                    Color32::from_rgba_unmultiplied(pal.green.r(), pal.green.g(), pal.green.b(), ra),
                ),
            );
        }
        painter.circle_filled(
            Pos2::new(cx, target_y),
            19.0,
            Color32::from_rgba_unmultiplied(
                pal.green.r(),
                pal.green.g(),
                pal.green.b(),
                ((1.0 - dock_ripple) * 56.0) as u8,
            ),
        );
    }

    let base_y = pad_y - lift;

    // Liftoff / landing launchpad exhaust smoke plume near pad
    if flame_alpha > 0.25 && lift < 62.0 {
        let smoke_a = ((1.0 - lift / 62.0) * flame_alpha * 135.0) as u8;
        for (ox, oy, rad) in [(-24.0, -4.0, 9.0), (24.0, -4.0, 9.5), (-35.0, 0.0, 6.5), (35.0, 0.0, 6.5), (0.0, -2.0, 11.0)] {
            painter.circle_filled(
                Pos2::new(cx + ox + (p_norm * 20.0).sin() * 2.5, pad_y + oy),
                rad * (0.82 + p_norm * 0.42),
                Color32::from_rgba_unmultiplied(203, 213, 225, smoke_a),
            );
        }
    }

    // Multi-layer Merlin 1D plume with pulsing Mach shock diamonds!
    let nozzle_y = base_y - 12.0;
    if flame_alpha > 0.05 {
        let flicker = 0.88 + 0.22 * ((p_norm * 58.0).sin().abs());
        let f_h = (36.0 + 28.0 * flame_alpha) * flicker;
        let a_outer = (flame_alpha * 225.0) as u8;
        let outer_col = if retro_burn {
            Color32::from_rgba_unmultiplied(56, 189, 248, a_outer / 2)
        } else {
            Color32::from_rgba_unmultiplied(255, 90, 31, a_outer)
        };
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(cx - 10.5, nozzle_y),
                Pos2::new(cx + 10.5, nozzle_y),
                Pos2::new(cx + 4.0, nozzle_y + f_h * 0.52),
                Pos2::new(cx, nozzle_y + f_h),
                Pos2::new(cx - 4.0, nozzle_y + f_h * 0.52),
            ],
            outer_col,
            Stroke::NONE,
        ));
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(cx - 6.8, nozzle_y),
                Pos2::new(cx + 6.8, nozzle_y),
                Pos2::new(cx, nozzle_y + f_h * 0.74),
            ],
            Color32::from_rgba_unmultiplied(251, 191, 36, a_outer),
            Stroke::NONE,
        ));
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(cx - 3.6, nozzle_y),
                Pos2::new(cx + 3.6, nozzle_y),
                Pos2::new(cx, nozzle_y + f_h * 0.45),
            ],
            Color32::from_rgba_unmultiplied(255, 255, 245, a_outer),
            Stroke::NONE,
        ));
        // 3 pulsing Mach shock diamonds down supersonic core
        for d_frac in [0.24_f32, 0.44, 0.64] {
            let dy = nozzle_y + f_h * d_frac;
            let dw = 2.6 * (1.1 - d_frac * 0.65);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(cx, dy - dw * 1.5),
                    Pos2::new(cx + dw, dy),
                    Pos2::new(cx, dy + dw * 1.5),
                    Pos2::new(cx - dw, dy),
                ],
                Color32::from_rgba_unmultiplied(255, 250, 210, (flame_alpha * 215.0) as u8),
                Stroke::NONE,
            ));
        }
    }

    // Retractable carbon-composite SpaceX landing legs (deploy cleanly for pad/landing, tuck flat in ascent!)
    let leg_spread = 9.5 * leg_deploy;
    let leg_drop = 15.0 * leg_deploy;
    for sign in [-1.0_f32, 1.0_f32] {
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(cx + sign * 11.2, base_y - 31.0),
                Pos2::new(cx + sign * (12.5 + leg_spread), base_y - 16.0 + leg_drop),
                Pos2::new(cx + sign * (9.0 + leg_spread * 0.85), base_y - 16.0 + leg_drop),
                Pos2::new(cx + sign * 7.8, base_y - 20.0),
            ],
            Color32::from_rgb(38, 49, 68),
            Stroke::new(0.6_f32, Color32::from_rgb(71, 85, 105)),
        ));
    }

    // Merlin Octaweb engine skirt + nozzle bells
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(cx - 11.5, base_y - 19.0), Pos2::new(cx + 11.5, base_y - 14.5)),
        CornerRadius::same(1),
        Color32::from_rgb(15, 23, 42),
    );
    for nx in [-6.5_f32, 0.0, 6.5] {
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(cx + nx - 2.6, base_y - 14.5),
                Pos2::new(cx + nx + 2.6, base_y - 14.5),
                Pos2::new(cx + nx + 3.4, nozzle_y),
                Pos2::new(cx + nx - 3.4, nozzle_y),
            ],
            Color32::from_rgb(51, 65, 85),
            Stroke::new(0.5_f32, Color32::from_rgb(148, 163, 184)),
        ));
    }

    // 7-band 3D cylindrical shaded booster body (`ORBITAL-9`, identical on Windows & Android!)
    let body_top = base_y - 102.0;
    let body_bot = base_y - 19.0;
    let cyl_bands: [(f32, f32, Color32); 7] = [
        (-12.0, -9.2, Color32::from_rgb(112, 128, 152)),
        (-9.2, -5.8, Color32::from_rgb(184, 198, 214)),
        (-5.8, -1.6, Color32::from_rgb(241, 245, 249)),
        (-1.6, 2.2, Color32::from_rgb(255, 255, 255)),
        (2.2, 6.0, Color32::from_rgb(214, 224, 236)),
        (6.0, 9.4, Color32::from_rgb(148, 163, 184)),
        (9.4, 12.0, Color32::from_rgb(84, 100, 124)),
    ];
    for (x0, x1, col) in cyl_bands {
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(cx + x0, body_top), Pos2::new(cx + x1, body_bot)),
            CornerRadius::ZERO,
            col,
        );
    }
    // Carbon cable raceway stripe & interstage trim
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(cx - 10.6, body_top + 4.0), Pos2::new(cx - 8.8, body_bot)),
        CornerRadius::ZERO,
        Color32::from_rgb(24, 34, 52),
    );
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(cx - 12.0, base_y - 92.0), Pos2::new(cx + 12.0, base_y - 88.0)),
        CornerRadius::ZERO,
        Color32::from_rgb(20, 30, 46),
    );
    // Vertical rotated ORBITAL-9 booster stenciling
    let galley = painter.layout_no_wrap(
        "ORBITAL-9".to_string(),
        FontId::monospace(6.3),
        Color32::from_rgb(30, 41, 59),
    );
    let text_pos = Pos2::new(cx - galley.size().y * 0.5 + 0.5, base_y - 54.0 + galley.size().x * 0.5);
    painter.add(egui::epaint::TextShape {
        pos: text_pos,
        galley,
        underline: Stroke::NONE,
        fallback_color: Color32::from_rgb(30, 41, 59),
        override_text_color: None,
        opacity_factor: 1.0,
        angle: -std::f32::consts::FRAC_PI_2,
    });
    // Carbon-composite Interstage ring + subtle metallic lip
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(cx - 12.0, base_y - 113.0), Pos2::new(cx + 12.0, base_y - 102.0)),
        CornerRadius::ZERO,
        Color32::from_rgb(13, 21, 36),
    );
    painter.line_segment(
        [Pos2::new(cx - 12.0, base_y - 102.0), Pos2::new(cx + 12.0, base_y - 102.0)],
        Stroke::new(0.8_f32, Color32::from_rgb(100, 116, 139)),
    );
    // Titanium waffle grid fins (extend wider during RTN aero descent!)
    let fin_w = 4.6 + fin_angle * 3.0;
    for sign in [-1.0_f32, 1.0_f32] {
        let fr = if sign < 0.0 {
            Rect::from_min_size(Pos2::new(cx - 12.0 - fin_w, base_y - 99.0), Vec2::new(fin_w, 5.2))
        } else {
            Rect::from_min_size(Pos2::new(cx + 12.0, base_y - 99.0), Vec2::new(fin_w, 5.2))
        };
        painter.rect_filled(fr, CornerRadius::same(1), Color32::from_rgb(71, 85, 105));
        painter.rect_stroke(fr, CornerRadius::same(1), Stroke::new(0.6_f32, Color32::from_rgb(148, 163, 184)), egui::StrokeKind::Inside);
    }

    // Recessed payload adapter bay (dark graphite cavity inside nose — zero gaudy thick cyan box!)
    let bay_box = Rect::from_min_max(Pos2::new(cx - 13.0, base_y - 148.0), Pos2::new(cx + 13.0, base_y - 113.0));
    painter.rect_filled(bay_box, CornerRadius::same(4), Color32::from_rgb(10, 16, 28));
    if fairing_open > 0.15 {
        painter.rect_stroke(
            bay_box,
            CornerRadius::same(4),
            Stroke::new(0.75_f32, Color32::from_rgba_unmultiplied(100, 116, 139, (fairing_open * 115.0) as u8)),
            egui::StrokeKind::Inside,
        );
    }
    let crate_color = |idx: usize| -> Color32 {
        staged_colors
            .get(idx)
            .copied()
            .unwrap_or(pal.cyan)
    };
    if !show_payload {
        let visible_blocks = staged_count.min(5);
        for idx in 0..visible_blocks {
            let by = bay_box.bottom() - 3.5 - (idx as f32 * 6.4);
            let blk = Rect::from_min_max(Pos2::new(cx - 8.5, by - 5.0), Pos2::new(cx + 8.5, by));
            let c = crate_color(idx);
            painter.rect_filled(blk, CornerRadius::same(1), c);
            painter.rect_stroke(
                blk,
                CornerRadius::same(1),
                Stroke::new(0.6_f32, Color32::from_rgba_unmultiplied(10, 16, 28, 175)),
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [Pos2::new(blk.left() + 1.2, blk.top() + 0.9), Pos2::new(blk.right() - 1.2, blk.top() + 0.9)],
                Stroke::new(0.75_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 130)),
            );
        }
        if staged_count > 5 {
            painter.text(
                Pos2::new(cx, bay_box.top() + 6.0),
                Align2::CENTER_CENTER,
                format!("+{}", staged_count - 5),
                FontId::monospace(6.0),
                pal.cyan,
            );
        }
    } else {
        // Releasing stacked payloads slowly upward & dissolving into the green target ring!
        let count = staged_colors.len().max(staged_count).clamp(1, 3);
        let bay_cy = bay_box.center().y;
        let dissolve = ((payload_t - 0.58) / 0.42).clamp(0.0, 1.0);
        for i in 0..count {
            let local_t = ((payload_t - i as f32 * 0.12) / 0.72).clamp(0.0, 1.0);
            if local_t <= 0.01 {
                continue;
            }
            let py = bay_cy + (target_y - bay_cy) * ease_out_cubic(local_t);
            let scale = 1.0 - dissolve * 0.55;
            let pa = ((1.0 - dissolve) * 245.0) as u8;
            if pa < 8 {
                continue;
            }
            let c = crate_color(i);
            let pr = Rect::from_center_size(Pos2::new(cx, py), Vec2::new(18.0 * scale, 7.0 * scale));
            painter.rect_filled(pr, CornerRadius::same(2), Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), pa));
            painter.rect_stroke(
                pr,
                CornerRadius::same(2),
                Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(255, 255, 255, pa / 2)),
                egui::StrokeKind::Inside,
            );
        }
    }

    // 3D Sculpted Ogive Clamshell Fairing Halves — open with dark acoustic interior, drift left/right into space on jettison!
    if fairing_alpha > 0.03 {
        let fa = (fairing_alpha * 255.0) as u8;
        let rot_pt = |p: Pos2, pivot: Pos2, ang: f32| {
            let d = p - pivot;
            let (s, c) = ang.sin_cos();
            Pos2::new(pivot.x + d.x * c - d.y * s, pivot.y + d.x * s + d.y * c)
        };
        // Smooth 12-point tangent-ogive outer profile (zero jagged polygon edges!)
        let ogive_profile = |side: f32| -> Vec<Pos2> {
            let mut pts = Vec::with_capacity(14);
            pts.push(Pos2::new(0.0, 0.0));
            for k in 0..=10 {
                let u = k as f32 / 10.0; // 0 = base, 1 = nose tip
                let w = 13.8 * (1.0 - u.powf(1.85)) + 2.4 * (u * std::f32::consts::PI).sin();
                let y = -u * 58.0;
                pts.push(Pos2::new(side * w, y));
            }
            pts.push(Pos2::new(0.0, -58.0));
            pts
        };
        // Inner dark acoustic shell cavity visible when open
        let cavity_profile = |side: f32| -> Vec<Pos2> {
            let mut pts = Vec::with_capacity(10);
            pts.push(Pos2::new(0.0, -2.0));
            for k in 0..=8 {
                let u = k as f32 / 8.0;
                let w = (10.8 * (1.0 - u.powf(1.85)) + 1.8 * (u * std::f32::consts::PI).sin()).max(0.0);
                pts.push(Pos2::new(side * w, -2.0 - u * 50.0));
            }
            pts.push(Pos2::new(0.0, -52.0));
            pts
        };
        for side in [-1.0_f32, 1.0_f32] {
            let slide_x = side * (9.5 * fairing_open + 54.0 * fairing_drift);
            let drift_y = -24.0 * fairing_drift + 10.0 * fairing_drift * fairing_drift;
            let ang = side * (0.34 * fairing_open + 0.85 * fairing_drift);
            let pivot = Pos2::new(cx + side * 2.0 + slide_x, base_y - 113.0 + drift_y);

            let outer: Vec<Pos2> = ogive_profile(side)
                .into_iter()
                .map(|p| rot_pt(Pos2::new(pivot.x + p.x, pivot.y + p.y), pivot, ang))
                .collect();
            let shell_fill = if side < 0.0 {
                Color32::from_rgba_unmultiplied(238, 243, 249, fa)
            } else {
                Color32::from_rgba_unmultiplied(186, 200, 218, fa)
            };
            painter.add(egui::Shape::convex_polygon(
                outer,
                shell_fill,
                Stroke::new(0.75_f32, Color32::from_rgba_unmultiplied(120, 140, 168, fa)),
            ));
            // Subtle 3D longitudinal specular ridge on sunlit exterior half
            if side < 0.0 {
                let ridge0 = rot_pt(Pos2::new(pivot.x - 5.2, pivot.y - 3.0), pivot, ang);
                let ridge1 = rot_pt(Pos2::new(pivot.x - 4.0, pivot.y - 34.0), pivot, ang);
                let ridge2 = rot_pt(Pos2::new(pivot.x - 1.2, pivot.y - 54.0), pivot, ang);
                painter.add(egui::Shape::line(
                    vec![ridge0, ridge1, ridge2],
                    Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, fa / 2)),
                ));
            }
            // Dark recessed interior liner visible once clamshell hinges open!
            if fairing_open > 0.14 {
                let inner: Vec<Pos2> = cavity_profile(side)
                    .into_iter()
                    .map(|p| rot_pt(Pos2::new(pivot.x + p.x, pivot.y + p.y), pivot, ang))
                    .collect();
                painter.add(egui::Shape::convex_polygon(
                    inner,
                    Color32::from_rgba_unmultiplied(16, 24, 38, (fa as f32 * fairing_open.min(1.0)) as u8),
                    Stroke::NONE,
                ));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_parachute_descent_bay(
    painter: &egui::Painter,
    rect: Rect,
    pal: Palette,
    peer_label: &str,
    link_label: &str,
    armed: bool,
    active: bool,
    has_pending: bool,
    has_saved: bool,
    stage: OrbitalStage,
    progress: f32,
    sway_phase: f32,
) {
    painter.rect_filled(rect, CornerRadius::same(12), pal.bay);
    painter.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0_f32, pal.border),
        egui::StrokeKind::Inside,
    );

    // Subtle 18px cyan telemetry grid matching Transit bay
    let grid_col = Color32::from_rgba_unmultiplied(56, 189, 248, 11);
    let mut gx = rect.left() + 18.0;
    while gx < rect.right() {
        painter.line_segment(
            [
                Pos2::new(gx, rect.top() + 2.0),
                Pos2::new(gx, rect.bottom() - 2.0),
            ],
            Stroke::new(1.0_f32, grid_col),
        );
        gx += 18.0;
    }
    let mut gy = rect.top() + 18.0;
    while gy < rect.bottom() {
        painter.line_segment(
            [
                Pos2::new(rect.left() + 2.0, gy),
                Pos2::new(rect.right() - 2.0, gy),
            ],
            Stroke::new(1.0_f32, grid_col),
        );
        gy += 18.0;
    }

    // Starfield dots
    for (fx, fy, col) in [
        (0.16, 0.19, Color32::from_rgba_unmultiplied(255, 255, 255, 140)),
        (0.82, 0.15, Color32::from_rgba_unmultiplied(56, 189, 248, 155)),
        (0.24, 0.74, Color32::from_rgba_unmultiplied(56, 189, 248, 125)),
        (0.86, 0.67, Color32::from_rgba_unmultiplied(255, 90, 31, 130)),
        (0.45, 0.12, Color32::from_rgba_unmultiplied(34, 197, 94, 120)),
        (0.68, 0.85, Color32::from_rgba_unmultiplied(255, 255, 255, 95)),
    ] {
        painter.circle_filled(
            Pos2::new(
                rect.left() + rect.width() * fx,
                rect.top() + rect.height() * fy,
            ),
            1.2,
            col,
        );
    }

    // Top telemetry readout matching Transit's top bay bar
    painter.text(
        Pos2::new(rect.left() + 9.0, rect.top() + 9.0),
        Align2::LEFT_TOP,
        "● DESCENT",
        FontId::monospace(8.2),
        if armed { pal.green } else { pal.muted },
    );
    painter.text(
        Pos2::new(rect.right() - 9.0, rect.top() + 9.0),
        Align2::RIGHT_TOP,
        "RX",
        FontId::monospace(8.2),
        pal.muted,
    );
    let mode = retrieve_capsule_mode(active, progress, has_pending, has_saved);
    let has_payload = has_pending || has_saved || active;
    let stage_txt = match mode {
        RetrieveCapsuleMode::SkyStandby => format!("{link_label} • EDL READY"),
        RetrieveCapsuleMode::PendingHold => "DROP • READY".to_string(),
        RetrieveCapsuleMode::Entry => "RI • BLACKOUT".to_string(),
        RetrieveCapsuleMode::ChuteDeploy | RetrieveCapsuleMode::ChuteDescend => {
            "MAIN CHUTE".to_string()
        }
        RetrieveCapsuleMode::Touchdown => "SPLASHDOWN".to_string(),
        RetrieveCapsuleMode::Secured => "BEACON • LOCK".to_string(),
    };
    let _ = stage;
    painter.text(
        Pos2::new(rect.left() + 9.0, rect.top() + 21.0),
        Align2::LEFT_TOP,
        stage_txt,
        FontId::monospace(8.0),
        pal.cyan,
    );

    // Coordinate spine centered inside the descent corridor
    let cx = rect.center().x;
    let pad_y = rect.bottom() - 56.0;

    // Left rail authentic EDL altitude ticks (`RI` Reentry Interface → `75` → `50` → `25` → `LZ` Landing Zone)
    for (idx, lbl) in ["RI", "75", "50", "25", "LZ"].into_iter().enumerate() {
        let frac = idx as f32 / 4.0;
        let ty = (rect.top() + 58.0) + (pad_y - (rect.top() + 58.0)) * frac;
        painter.line_segment(
            [Pos2::new(rect.left() + 3.0, ty), Pos2::new(rect.left() + 7.0, ty)],
            Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 95)),
        );
        let lbl_y = if idx == 4 { ty - 1.0 } else { ty };
        painter.text(
            Pos2::new(rect.left() + 9.0, lbl_y),
            Align2::LEFT_CENTER,
            lbl,
            FontId::monospace(6.3),
            pal.muted,
        );
    }

    // Subtle vertical descent axis (stops cleanly above LZ-01 pill so no odd line cuts through the pad ellipse)
    let p_norm = progress.clamp(0.0, 1.0);
    let touchdown = matches!(mode, RetrieveCapsuleMode::Touchdown);
    let secured_idle = matches!(mode, RetrieveCapsuleMode::Secured);
    let landed_rest = touchdown || secured_idle;
    let pad_green = landed_rest;
    let axis_bottom = if !pad_green && !active { pad_y - 34.0 } else { pad_y - 2.0 };
    painter.line_segment(
        [Pos2::new(cx, rect.top() + 38.0), Pos2::new(cx, axis_bottom)],
        Stroke::new(0.65_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 22)),
    );

    // Ground perspective LZ-01 recovery ellipse anchored directly to `pad_y` (clean bullseye — no cutting bar!)
    let lz_col = if pad_green {
        pal.green
    } else if has_pending {
        pal.orange
    } else {
        pal.cyan
    };
    // Earth Ocean Splashdown Recovery Zone (clean concentric sea ripples — zero cutting bar, zero overlap!)
    let mut sea_pts = Vec::with_capacity(32);
    for k in 0..32 {
        let ang = k as f32 / 32.0 * std::f32::consts::TAU;
        sea_pts.push(Pos2::new(cx + ang.cos() * 48.0, pad_y + ang.sin() * 11.5));
    }
    painter.add(egui::Shape::convex_polygon(
        sea_pts,
        Color32::from_rgba_unmultiplied(14, 116, 144, if pad_green { 34 } else { 22 }),
        Stroke::NONE,
    ));
    for (wy, hw, wa) in [(pad_y - 1.5, 56.0_f32, 30u8), (pad_y + 4.5, 52.0, 22u8)] {
        for side in [-1.0_f32, 1.0_f32] {
            painter.line_segment(
                [Pos2::new(cx + side * 40.0, wy), Pos2::new(cx + side * hw, wy)],
                Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(56, 189, 248, wa)),
            );
        }
    }
    for (rx, ry, a) in [(44.0_f32, 9.6_f32, 42u8), (30.0, 6.4, 68), (16.0, 3.6, 98)] {
        let mut pts = Vec::with_capacity(32);
        for k in 0..32 {
            let ang = k as f32 / 32.0 * std::f32::consts::TAU;
            pts.push(Pos2::new(cx + ang.cos() * rx, pad_y + ang.sin() * ry));
        }
        painter.add(egui::Shape::closed_line(
            pts,
            Stroke::new(
                0.95_f32,
                Color32::from_rgba_unmultiplied(lz_col.r(), lz_col.g(), lz_col.b(), a),
            ),
        ));
    }
    painter.circle_filled(
        Pos2::new(cx, pad_y),
        if pad_green { 3.0 } else { 2.0 },
        Color32::from_rgba_unmultiplied(lz_col.r(), lz_col.g(), lz_col.b(), if pad_green { 225 } else { 170 }),
    );
    if !pad_green && !active {
        let zr = Rect::from_center_size(Pos2::new(cx, pad_y - 24.5), Vec2::new(78.0, 15.5));
        painter.rect_filled(zr, CornerRadius::same(4), pal.shell);
        painter.rect_stroke(
            zr,
            CornerRadius::same(4),
            Stroke::new(
                0.9_f32,
                Color32::from_rgba_unmultiplied(lz_col.r(), lz_col.g(), lz_col.b(), 145),
            ),
            egui::StrokeKind::Inside,
        );
        painter.text(
            zr.center(),
            Align2::CENTER_CENTER,
            if has_pending { "DROP • READY" } else { "OCEAN • CLEAR" },
            FontId::monospace(6.7),
            if has_pending { pal.orange } else { pal.text },
        );
    }
    if touchdown {
        let ring_t = ((p_norm - 0.90) / 0.10).clamp(0.0, 1.0);
        let rx = 24.0 + ring_t * 32.0;
        let ry = 7.0 + ring_t * 10.0;
        let mut pts = Vec::with_capacity(32);
        for k in 0..32 {
            let ang = k as f32 / 32.0 * std::f32::consts::TAU;
            pts.push(Pos2::new(cx + ang.cos() * rx, pad_y + 1.0 + ang.sin() * ry));
        }
        painter.add(egui::Shape::closed_line(
            pts,
            Stroke::new(
                1.5_f32,
                Color32::from_rgba_unmultiplied(34, 197, 94, ((1.0 - ring_t * 0.55) * 190.0) as u8),
            ),
        ));
    }

    // Real-time space-mission physical descent:
    //  - SkyStandby (!active && !has_pending && !has_saved): parked HIGH in sky with folded canopy!
    //  - PendingHold (!active && has_pending): upper-mid hold awaiting DOCK / ABORT!
    //  - Entry (0.00..0.34): drops from sky with plasma bow shockwave, canopy still stowed
    //  - Deploy (0.34..0.48): plasma fades out, main multi-gore canopy inflates smoothly
    //  - Main Chute (0.48..0.90): gentle damped sway down to landing pad
    //  - Touchdown & Secured: seated firmly on green ground pad!
    let hull_bot_landed = pad_y - 16.0;
    let hull_bot_entry = rect.top() + 150.0;
    let hull_bot_pending = hull_bot_entry + (hull_bot_landed - hull_bot_entry) * 0.16;
    let (hull_bot, canopy_inflate, plasma_alpha, sway) = match mode {
        RetrieveCapsuleMode::SkyStandby => (hull_bot_entry, 0.0, 0.0, 0.0),
        RetrieveCapsuleMode::PendingHold => (hull_bot_pending, 0.0, 0.0, 0.0),
        RetrieveCapsuleMode::Secured => (hull_bot_landed, 0.0, 0.0, 0.0),
        RetrieveCapsuleMode::Entry => {
            let t = p_norm / 0.34;
            let desc = ease_out_cubic(t) * 0.42;
            (
                hull_bot_entry + (hull_bot_landed - hull_bot_entry) * desc,
                0.0,
                0.92 * (1.0 - t * 0.2),
                (sway_phase * 7.0).sin() * 1.4,
            )
        }
        RetrieveCapsuleMode::ChuteDeploy => {
            let t = (p_norm - 0.34) / 0.14;
            let desc = 0.42 + t * 0.14;
            (
                hull_bot_entry + (hull_bot_landed - hull_bot_entry) * desc,
                ease_out_cubic(t),
                0.70 * (1.0 - t),
                (sway_phase * 3.8).sin() * 4.5 * t,
            )
        }
        RetrieveCapsuleMode::ChuteDescend => {
            let t = (p_norm - 0.48) / 0.42;
            let desc = 0.56 + ease_in_out_cubic(t) * 0.44;
            let damp = (1.0 - t).powf(1.3);
            (
                hull_bot_entry + (hull_bot_landed - hull_bot_entry) * desc,
                1.0,
                0.0,
                (sway_phase * 3.8).sin() * 5.5 * damp,
            )
        }
        RetrieveCapsuleMode::Touchdown => {
            let t = ((p_norm - 0.90) / 0.10).clamp(0.0, 1.0);
            (hull_bot_landed, 1.0 - ease_in_out_cubic(t), 0.0, 0.0)
        }
    };
    let hull_top = hull_bot - 56.0;
    let nose_y = hull_top - 6.0;
    let spreader_y = nose_y - 12.0;
    let canopy_skirt = spreader_y - 42.0 * (0.45 + 0.55 * canopy_inflate);
    let canopy_top = canopy_skirt - 48.0 * (0.35 + 0.65 * canopy_inflate);
    let cap_cx = cx + sway * 0.35;
    let _ = has_payload;

    // Orbital Release Pylons & Severable Umbilical Tethers:
    //  - Standby/Pending: hooked cleanly from pylons to capsule shoulder clamps!
    //  - Active descent (0.00..0.44): pyrotechnic snap! Cables whip outward & fall away under gravity!
    //  - Mid-chute / Landed: ZERO strings attached to the sky!
    let blackout = matches!(mode, RetrieveCapsuleMode::Entry);
    let pod_l = Pos2::new(rect.left() + 14.0, rect.top() + 42.0);
    let pod_r = Pos2::new(rect.right() - 14.0, rect.top() + 42.0);
    let end_l = Pos2::new(cap_cx - 29.0, hull_top + 24.0);
    let end_r = Pos2::new(cap_cx + 29.0, hull_top + 24.0);
    let quad = |p0: Pos2, p1: Pos2, p2: Pos2, t: f32| {
        let u = 1.0 - t;
        Pos2::new(
            u * u * p0.x + 2.0 * u * t * p1.x + t * t * p2.x,
            u * u * p0.y + 2.0 * u * t * p1.y + t * t * p2.y,
        )
    };
    if !active && !landed_rest {
        let rf_alpha: u8 = if has_pending { 184 } else { 132 };
        let ctrl_l = Pos2::new(rect.left() + 8.0, (pod_l.y + end_l.y) * 0.52);
        let ctrl_r = Pos2::new(rect.right() - 8.0, (pod_r.y + end_r.y) * 0.52);
        for step in 0..8 {
            let t0 = step as f32 / 8.0;
            let t1 = (step as f32 + 0.62) / 8.0;
            painter.line_segment(
                [quad(pod_l, ctrl_l, end_l, t0), quad(pod_l, ctrl_l, end_l, t1)],
                Stroke::new(1.15_f32, Color32::from_rgba_unmultiplied(255, 90, 31, rf_alpha)),
            );
            painter.line_segment(
                [quad(pod_r, ctrl_r, end_r, t0), quad(pod_r, ctrl_r, end_r, t1)],
                Stroke::new(1.15_f32, Color32::from_rgba_unmultiplied(56, 189, 248, rf_alpha)),
            );
        }
        painter.circle_filled(end_l, 2.0, pal.orange);
        painter.circle_filled(end_r, 2.0, pal.cyan);
    } else if active && p_norm < 0.44 {
        let sep = (p_norm / 0.44).clamp(0.0, 1.0);
        let fade = ((1.0 - sep * sep) * 220.0).clamp(0.0, 220.0) as u8;
        let grav = sep * sep;
        for (pod, col, sign) in [(pod_l, pal.orange, -1.0_f32), (pod_r, pal.cyan, 1.0_f32)] {
            let p_top = Pos2::new(
                (pod.x + sign * sep * 18.0).clamp(rect.left() + 4.0, rect.right() - 4.0),
                pod.y + grav * 128.0,
            );
            let p_bot = Pos2::new(
                (cx + sign * (30.0 + sep * 36.0)).clamp(rect.left() + 2.0, rect.right() - 2.0),
                hull_bot_entry - 32.0 + grav * 195.0,
            );
            let p_ctrl = Pos2::new(
                (p_top.x + p_bot.x) * 0.5 + sign * (10.0 + (sep * 7.5).sin() * 6.0),
                (p_top.y + p_bot.y) * 0.5 + 14.0 * sep,
            );
            let sc = Stroke::new(
                1.25_f32,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), fade),
            );
            for step in 0..6 {
                let t0 = step as f32 / 6.0;
                let t1 = (step as f32 + 0.72) / 6.0;
                painter.line_segment([quad(p_top, p_ctrl, p_bot, t0), quad(p_top, p_ctrl, p_bot, t1)], sc);
            }
            painter.circle_filled(p_bot, 2.0, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), fade));
        }
        if p_norm < 0.14 {
            let sp_t = (p_norm / 0.14).clamp(0.0, 1.0);
            let sp_a = ((1.0 - sp_t) * 225.0) as u8;
            for (sx, col) in [(-29.0_f32, pal.orange), (29.0_f32, pal.cyan)] {
                painter.circle_stroke(
                    Pos2::new(cx + sx, hull_top + 24.0),
                    3.0 + sp_t * 9.0,
                    Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(253, 224, 71, sp_a)),
                );
                painter.circle_filled(
                    Pos2::new(cx + sx, hull_top + 24.0),
                    2.2,
                    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), sp_a),
                );
            }
        }
    }
    painter.circle_filled(pod_l, 4.2, Color32::from_rgb(11, 19, 30));
    painter.circle_stroke(pod_l, 4.2, Stroke::new(1.0_f32, pal.orange));
    painter.circle_filled(pod_l, 1.7, pal.orange);
    painter.circle_filled(pod_r, 4.2, Color32::from_rgb(11, 19, 30));
    painter.circle_stroke(pod_r, 4.2, Stroke::new(1.0_f32, pal.cyan));
    painter.circle_filled(pod_r, 1.7, pal.cyan);

    // Subtle transponder beacon wave radiating FROM the capsule (tracks capsule live!)
    if active {
        let wave_t = (sway_phase * 1.1).fract();
        let wr = 42.0 + wave_t * 16.0;
        let wa = ((1.0 - wave_t) * 85.0) as u8;
        let wc = if blackout { pal.orange } else { pal.cyan };
        painter.circle_stroke(
            Pos2::new(cap_cx, hull_top + 28.0),
            wr,
            Stroke::new(0.9_f32, Color32::from_rgba_unmultiplied(wc.r(), wc.g(), wc.b(), wa)),
        );
    }

    // Compact status pill fitted cleanly inside the widened relay cables (zero overlap, sharper text!)
    let (chute_txt, chute_w, chute_col) = match mode {
        RetrieveCapsuleMode::Touchdown => ("SPLASH OK", 66.0_f32, pal.green),
        RetrieveCapsuleMode::Secured => ("LOCKED", 58.0, pal.green),
        RetrieveCapsuleMode::PendingHold => ("DROP RDY", 62.0, pal.orange),
        RetrieveCapsuleMode::SkyStandby => ("STANDBY", 58.0, pal.cyan),
        RetrieveCapsuleMode::Entry => ("BLACKOUT", 64.0, pal.orange),
        RetrieveCapsuleMode::ChuteDeploy => ("DEPLOY", 56.0, pal.cyan),
        RetrieveCapsuleMode::ChuteDescend => ("CHUTE", 52.0, pal.orange),
    };
    let tag_anchor_y = if canopy_inflate > 0.05 {
        canopy_top - 13.0
    } else if matches!(mode, RetrieveCapsuleMode::SkyStandby | RetrieveCapsuleMode::PendingHold) {
        nose_y - 24.0
    } else {
        nose_y - 19.0
    };
    let chute_tag = Rect::from_center_size(
        Pos2::new(cx + sway * 0.4, tag_anchor_y.max(rect.top() + 45.0)),
        Vec2::new(chute_w, 15.0),
    );
    painter.rect_filled(chute_tag, CornerRadius::same(4), pal.shell);
    painter.rect_stroke(
        chute_tag,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, chute_col),
        egui::StrokeKind::Inside,
    );
    painter.text(
        chute_tag.center(),
        Align2::CENTER_CENTER,
        chute_txt,
        FontId::monospace(7.0),
        chute_col,
    );

    // Folded drogue/main canopy pack visual while parked in sky (clearly stowed before sync!)
    if matches!(mode, RetrieveCapsuleMode::SkyStandby | RetrieveCapsuleMode::PendingHold) {
        let pack_r = Rect::from_center_size(Pos2::new(cap_cx, nose_y - 3.5), Vec2::new(16.0, 6.5));
        painter.rect_filled(pack_r, CornerRadius::same(3), Color32::from_rgb(234, 88, 12));
        painter.rect_stroke(
            pack_r,
            CornerRadius::same(3),
            Stroke::new(0.85_f32, Color32::from_rgb(148, 163, 184)),
            egui::StrokeKind::Inside,
        );
        let d_col = if has_pending {
            Color32::from_rgba_unmultiplied(255, 90, 31, 130)
        } else {
            Color32::from_rgba_unmultiplied(56, 189, 248, 115)
        };
        let mut dy = hull_bot + 22.0;
        while dy < pad_y - 38.0 {
            painter.line_segment(
                [Pos2::new(cap_cx, dy), Pos2::new(cap_cx, (dy + 4.5).min(pad_y - 38.0))],
                Stroke::new(1.1_f32, d_col),
            );
            dy += 9.0;
        }
    }

    // Multi-gore canopy & shroud lines (drawn only while deployed/inflating/deflating)
    if canopy_inflate > 0.04 {
        let canopy_hw = 50.0 * (0.18 + 0.82 * canopy_inflate);
        let canopy_outer = vec![
            Pos2::new(cx - canopy_hw + sway, canopy_skirt),
            Pos2::new(cx - canopy_hw * 0.88 + sway, canopy_top + (canopy_skirt - canopy_top) * 0.46),
            Pos2::new(cx - canopy_hw * 0.56 + sway, canopy_top + (canopy_skirt - canopy_top) * 0.12),
            Pos2::new(cx - canopy_hw * 0.22 + sway, canopy_top),
            Pos2::new(cx + canopy_hw * 0.22 + sway, canopy_top),
            Pos2::new(cx + canopy_hw * 0.56 + sway, canopy_top + (canopy_skirt - canopy_top) * 0.12),
            Pos2::new(cx + canopy_hw * 0.88 + sway, canopy_top + (canopy_skirt - canopy_top) * 0.46),
            Pos2::new(cx + canopy_hw + sway, canopy_skirt),
        ];
        painter.add(egui::Shape::convex_polygon(
            canopy_outer,
            Color32::from_rgb(234, 88, 12),
            Stroke::new(1.2_f32, pal.orange),
        ));
        for sign in [-1.0_f32, 1.0_f32] {
            let gore = vec![
                Pos2::new(cx + sign * canopy_hw * 0.52 + sway, canopy_skirt),
                Pos2::new(cx + sign * canopy_hw * 0.40 + sway, canopy_top + (canopy_skirt - canopy_top) * 0.27),
                Pos2::new(cx + sign * canopy_hw * 0.18 + sway, canopy_top + 1.0),
                Pos2::new(cx + sign * canopy_hw * 0.20 + sway, canopy_skirt - 1.0),
            ];
            painter.add(egui::Shape::convex_polygon(
                gore,
                Color32::from_rgb(241, 245, 249),
                Stroke::NONE,
            ));
        }
        painter.line_segment(
            [
                Pos2::new(cx - canopy_hw + 2.0 + sway, canopy_skirt - 2.5),
                Pos2::new(cx + canopy_hw - 2.0 + sway, canopy_skirt - 2.5),
            ],
            Stroke::new(1.4_f32, Color32::from_rgb(15, 23, 42)),
        );
        let vent = Rect::from_center_size(
            Pos2::new(cx + sway, canopy_top + 2.0),
            Vec2::new(22.0 * (0.3 + 0.7 * canopy_inflate), 4.5),
        );
        painter.rect_filled(vent, CornerRadius::same(3), Color32::from_rgb(15, 23, 42));
        painter.rect_stroke(
            vent,
            CornerRadius::same(3),
            Stroke::new(0.9_f32, Color32::from_rgb(148, 163, 184)),
            egui::StrokeKind::Inside,
        );

        // 7 metallic-silver Kevlar shroud lines (matches ORBITAL-9 silver/slate palette)
        for (idx, frac) in [-0.92_f32, -0.64, -0.36, 0.0, 0.36, 0.64, 0.92].into_iter().enumerate() {
            let dx = canopy_hw * frac;
            let top = Pos2::new(cx + dx + sway, canopy_skirt);
            let bot = Pos2::new(cap_cx + dx * 0.16, spreader_y);
            let col = if idx == 2 || idx == 4 {
                Color32::from_rgb(226, 232, 240)
            } else {
                Color32::from_rgb(148, 163, 184)
            };
            painter.line_segment([top, bot], Stroke::new(0.95_f32, col));
        }

        // Riser Spreader Bar & Twin Orange Bridle Straps (titanium trim matches Merlin bells)
        let spreader = Rect::from_center_size(Pos2::new(cap_cx, spreader_y), Vec2::new(24.0, 4.5));
        painter.rect_filled(spreader, CornerRadius::same(2), Color32::from_rgb(30, 41, 59));
        painter.rect_stroke(
            spreader,
            CornerRadius::same(2),
            Stroke::new(0.9_f32, Color32::from_rgb(148, 163, 184)),
            egui::StrokeKind::Inside,
        );
        painter.line_segment(
            [Pos2::new(cap_cx - 6.0, spreader_y + 2.0), Pos2::new(cap_cx - 5.0, nose_y)],
            Stroke::new(1.8_f32, pal.orange),
        );
        painter.line_segment(
            [Pos2::new(cap_cx + 6.0, spreader_y + 2.0), Pos2::new(cap_cx + 5.0, nose_y)],
            Stroke::new(1.8_f32, pal.orange),
        );
    }

    // Conical-Ogive Heat-Shielded Reentry Capsule (ORBITAL-RX) — 7-band metallic silver finish matching ORBITAL-9!
    let _ = landed_rest;
    // Carbon-graphite docking collar / nosecap with titanium rim
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(cap_cx, nose_y + 2.0), Vec2::new(18.0, 6.0)),
        CornerRadius::same(2),
        Color32::from_rgb(20, 30, 46),
    );
    painter.rect_stroke(
        Rect::from_center_size(Pos2::new(cap_cx, nose_y + 2.0), Vec2::new(18.0, 6.0)),
        CornerRadius::same(2),
        Stroke::new(0.85_f32, Color32::from_rgb(148, 163, 184)),
        egui::StrokeKind::Inside,
    );
    painter.circle_filled(Pos2::new(cap_cx, nose_y + 2.0), 1.6, pal.green);

    // 7-band conical 3D metallic silver shading (exact same RGB stops as ORBITAL-9 booster!)
    let rx_bands: [(f32, f32, Color32); 7] = [
        (-1.00, -0.77, Color32::from_rgb(112, 128, 152)),
        (-0.77, -0.48, Color32::from_rgb(184, 198, 214)),
        (-0.48, -0.13, Color32::from_rgb(241, 245, 249)),
        (-0.13, 0.18, Color32::from_rgb(255, 255, 255)),
        (0.18, 0.50, Color32::from_rgb(214, 224, 236)),
        (0.50, 0.78, Color32::from_rgb(148, 163, 184)),
        (0.78, 1.00, Color32::from_rgb(84, 100, 124)),
    ];
    let hw_top = 17.0_f32;
    let hw_mid = 31.0_f32;
    let hw_bot = 38.0_f32;
    let y_mid = hull_top + 28.0;
    for (f0, f1, col) in rx_bands {
        // Upper frustum band
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(cap_cx + f0 * hw_top, hull_top),
                Pos2::new(cap_cx + f1 * hw_top, hull_top),
                Pos2::new(cap_cx + f1 * hw_mid, y_mid),
                Pos2::new(cap_cx + f0 * hw_mid, y_mid),
            ],
            col,
            Stroke::NONE,
        ));
        // Lower skirt band
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(cap_cx + f0 * hw_mid, y_mid),
                Pos2::new(cap_cx + f1 * hw_mid, y_mid),
                Pos2::new(cap_cx + f1 * hw_bot, hull_bot),
                Pos2::new(cap_cx + f0 * hw_bot, hull_bot),
            ],
            col,
            Stroke::NONE,
        ));
    }
    // Crisp dark titanium outer contour matching ORBITAL-9 hardware contrast
    painter.add(egui::Shape::closed_line(
        vec![
            Pos2::new(cap_cx - hw_top, hull_top),
            Pos2::new(cap_cx + hw_top, hull_top),
            Pos2::new(cap_cx + hw_mid, y_mid),
            Pos2::new(cap_cx + hw_bot, hull_bot),
            Pos2::new(cap_cx - hw_bot, hull_bot),
            Pos2::new(cap_cx - hw_mid, y_mid),
        ],
        Stroke::new(0.95_f32, Color32::from_rgb(51, 65, 85)),
    ));
    // Structural seam ribs & subtle upper carbon trim band
    painter.line_segment(
        [Pos2::new(cap_cx - hw_top + 1.0, hull_top + 4.0), Pos2::new(cap_cx + hw_top - 1.0, hull_top + 4.0)],
        Stroke::new(2.0_f32, Color32::from_rgb(20, 30, 46)),
    );
    for sign in [-1.0_f32, 1.0_f32] {
        painter.line_segment(
            [Pos2::new(cap_cx + sign * 11.0, hull_top + 1.0), Pos2::new(cap_cx + sign * 21.0, hull_bot - 1.0)],
            Stroke::new(0.75_f32, Color32::from_rgba_unmultiplied(30, 41, 59, 95)),
        );
    }
    // Draco shoulder RCS pods (carbon graphite with subtle titanium rim)
    for sign in [-1.0_f32, 1.0_f32] {
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(cap_cx + sign * 26.0, hull_top + 19.0),
                Pos2::new(cap_cx + sign * 35.0, hull_top + 25.0),
                Pos2::new(cap_cx + sign * 32.0, hull_top + 34.0),
                Pos2::new(cap_cx + sign * 24.0, hull_top + 30.0),
            ],
            Color32::from_rgb(24, 34, 52),
            Stroke::new(0.75_f32, Color32::from_rgb(100, 116, 139)),
        ));
    }
    // Central avionics viewport (dark recessed glass + gunmetal bezel)
    let vp = Rect::from_center_size(Pos2::new(cap_cx, hull_top + 19.0), Vec2::new(28.0, 11.0));
    painter.rect_filled(vp, CornerRadius::same(3), Color32::from_rgb(11, 19, 30));
    painter.rect_stroke(
        vp,
        CornerRadius::same(3),
        Stroke::new(0.85_f32, Color32::from_rgb(100, 116, 139)),
        egui::StrokeKind::Inside,
    );
    painter.circle_filled(Pos2::new(cap_cx - 7.0, vp.center().y), 1.8, pal.green);
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(cap_cx + 4.0, vp.center().y), Vec2::new(11.0, 3.0)),
        CornerRadius::same(1),
        Color32::from_rgb(148, 163, 184),
    );
    painter.text(
        Pos2::new(cap_cx, hull_bot - 12.0),
        Align2::CENTER_CENTER,
        "ORBITAL-RX",
        FontId::monospace(6.3),
        Color32::from_rgb(30, 41, 59),
    );

    // Blunt ablative PICA-X heat shield
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(cap_cx - 41.0, hull_bot),
            Pos2::new(cap_cx + 41.0, hull_bot),
            Pos2::new(cap_cx + 33.0, hull_bot + 10.0),
            Pos2::new(cap_cx, hull_bot + 16.0),
            Pos2::new(cap_cx - 33.0, hull_bot + 10.0),
        ],
        Color32::from_rgb(15, 23, 42),
        Stroke::new(1.4_f32, pal.orange),
    ));

    // Glowing thermal plasma bow shockwave arc — ONLY during early reentry!
    if plasma_alpha > 0.06 {
        let glow_a = (plasma_alpha * 240.0) as u8;
        for seg in 0..8 {
            let x0 = cap_cx - 46.0 + seg as f32 * 11.5;
            let x1 = x0 + 11.5;
            let curve = |x: f32| {
                let norm = (x - cap_cx) / 46.0;
                hull_bot + 25.0 - norm * norm * 14.0
            };
            let col = if seg >= 3 && seg <= 4 {
                Color32::from_rgba_unmultiplied(253, 224, 71, glow_a)
            } else {
                Color32::from_rgba_unmultiplied(255, 90, 31, glow_a)
            };
            painter.line_segment(
                [Pos2::new(x0, curve(x0)), Pos2::new(x1, curve(x1))],
                Stroke::new(2.8_f32, col),
            );
        }
    }

    // Connected Mini-Planet Orb + Cylindrical Recovery Pod cleanly BELOW ocean ripples (zero overlap!)
    let _ = peer_label;
    let accent = if armed { pal.green } else { pal.muted };
    paint_planet_cylinder_badge(
        painter,
        Pos2::new(cx, rect.bottom() - 18.0),
        "TERRA-1",
        PlanetKind::Earth,
        accent,
        pal,
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlanetKind {
    Earth,
    Moon,
    Mars,
    Europa,
    Titan,
}

const PEER_PLANET_POOL: [&str; 8] = [
    "LUNA-1",
    "MARS-2",
    "EUROPA-3",
    "TITAN-4",
    "CERES-5",
    "PHOBOS-6",
    "VENUS-7",
    "CALLISTO-8",
];

const KNOWN_PLANET_PREFIXES: [&str; 13] = [
    "TERRA", "LUNA", "MARS", "EUROPA", "TITAN", "CERES", "PHOBOS", "VENUS", "CALLISTO", "IO",
    "ORION", "VEGA", "ATLAS",
];

fn orbital_planet_callsign(raw: &str, is_host_earth: bool) -> String {
    let upper = raw.trim().to_ascii_uppercase();
    if !upper.is_empty() {
        let token = upper.split_whitespace().last().unwrap_or(&upper);
        if KNOWN_PLANET_PREFIXES
            .iter()
            .any(|p| token == *p || token.starts_with(&format!("{p}-")))
        {
            return truncate_label(token, 8);
        }
    }
    if is_host_earth {
        return "TERRA-1".to_string();
    }
    if upper.is_empty() || upper == "ANDROID PHONE" || upper == "PHONE" {
        return "LUNA-1".to_string();
    }
    let mut h: u32 = 2_166_136_261;
    for b in upper.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16_777_619);
    }
    PEER_PLANET_POOL[(h as usize) % PEER_PLANET_POOL.len()].to_string()
}

fn planet_kind_for(callsign: &str) -> PlanetKind {
    let u = callsign.to_ascii_uppercase();
    if u.starts_with("TERRA") {
        PlanetKind::Earth
    } else if u.starts_with("MARS") {
        PlanetKind::Mars
    } else if u.starts_with("EUROPA") || u.starts_with("CALLISTO") {
        PlanetKind::Europa
    } else if u.starts_with("TITAN") || u.starts_with("VENUS") {
        PlanetKind::Titan
    } else {
        PlanetKind::Moon
    }
}

/// Paints a shaded miniature planet/moon orb with surface features, terminator shading, halo, and tilted ring.
fn paint_planet_orb(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    kind: PlanetKind,
    ring_col: Color32,
    linked: bool,
) {
    painter.circle_filled(
        center,
        radius + 5.0,
        Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), if linked { 26 } else { 14 }),
    );
    let ring_tilt = -0.26_f32;
    let ring_rx = radius * 1.48;
    let ring_ry = radius * 0.42;
    let mut back_pts = Vec::with_capacity(18);
    for k in 0..=16 {
        let a = std::f32::consts::PI + (k as f32 / 16.0) * std::f32::consts::PI;
        let lx = a.cos() * ring_rx;
        let ly = a.sin() * ring_ry;
        back_pts.push(Pos2::new(
            center.x + lx * ring_tilt.cos() - ly * ring_tilt.sin(),
            center.y + lx * ring_tilt.sin() + ly * ring_tilt.cos(),
        ));
    }
    painter.add(egui::Shape::line(
        back_pts,
        Stroke::new(0.85_f32, Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 105)),
    ));
    let (base, lit, detail, detail2) = match kind {
        PlanetKind::Earth => (
            Color32::from_rgb(12, 62, 118),
            Color32::from_rgb(28, 134, 198),
            Color32::from_rgb(34, 168, 108),
            Color32::from_rgba_unmultiplied(241, 245, 249, 130),
        ),
        PlanetKind::Moon => (
            Color32::from_rgb(71, 85, 105),
            Color32::from_rgb(176, 190, 208),
            Color32::from_rgb(51, 65, 85),
            Color32::from_rgba_unmultiplied(226, 232, 240, 95),
        ),
        PlanetKind::Mars => (
            Color32::from_rgb(138, 56, 30),
            Color32::from_rgb(214, 104, 58),
            Color32::from_rgb(102, 36, 20),
            Color32::from_rgba_unmultiplied(241, 245, 249, 120),
        ),
        PlanetKind::Europa => (
            Color32::from_rgb(48, 92, 126),
            Color32::from_rgb(148, 212, 236),
            Color32::from_rgb(186, 136, 98),
            Color32::from_rgba_unmultiplied(224, 245, 255, 120),
        ),
        PlanetKind::Titan => (
            Color32::from_rgb(142, 92, 28),
            Color32::from_rgb(226, 174, 72),
            Color32::from_rgb(112, 66, 20),
            Color32::from_rgba_unmultiplied(254, 243, 199, 110),
        ),
    };
    painter.circle_filled(center, radius, base);
    painter.circle_filled(
        Pos2::new(center.x - radius * 0.22, center.y - radius * 0.20),
        radius * 0.72,
        lit,
    );
    match kind {
        PlanetKind::Earth => {
            painter.circle_filled(Pos2::new(center.x - radius * 0.28, center.y - radius * 0.14), radius * 0.28, detail);
            painter.circle_filled(Pos2::new(center.x + radius * 0.18, center.y - radius * 0.28), radius * 0.22, detail);
            painter.line_segment(
                [
                    Pos2::new(center.x - radius * 0.52, center.y - radius * 0.05),
                    Pos2::new(center.x + radius * 0.36, center.y - radius * 0.26),
                ],
                Stroke::new(radius * 0.13, detail2),
            );
        }
        PlanetKind::Moon => {
            painter.circle_filled(Pos2::new(center.x - radius * 0.30, center.y - radius * 0.12), radius * 0.18, detail);
            painter.circle_filled(Pos2::new(center.x + radius * 0.20, center.y - radius * 0.26), radius * 0.14, detail);
            painter.circle_filled(Pos2::new(center.x + radius * 0.04, center.y + radius * 0.26), radius * 0.12, detail);
        }
        _ => {
            painter.line_segment(
                [
                    Pos2::new(center.x - radius * 0.58, center.y - radius * 0.16),
                    Pos2::new(center.x + radius * 0.52, center.y - radius * 0.08),
                ],
                Stroke::new(radius * 0.16, detail),
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - radius * 0.42, center.y - radius * 0.46),
                    Pos2::new(center.x + radius * 0.30, center.y - radius * 0.44),
                ],
                Stroke::new(radius * 0.12, detail2),
            );
        }
    }
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 190)),
    );
    let mut front_pts = Vec::with_capacity(18);
    for k in 0..=16 {
        let a = (k as f32 / 16.0) * std::f32::consts::PI;
        let lx = a.cos() * ring_rx;
        let ly = a.sin() * ring_ry;
        front_pts.push(Pos2::new(
            center.x + lx * ring_tilt.cos() - ly * ring_tilt.sin(),
            center.y + lx * ring_tilt.sin() + ly * ring_tilt.cos(),
        ));
    }
    painter.add(egui::Shape::line(
        front_pts,
        Stroke::new(0.95_f32, Color32::from_rgba_unmultiplied(ring_col.r(), ring_col.g(), ring_col.b(), 165)),
    ));
}

/// Creative cylindrical recovery pod connected seamlessly to a miniature planet orb.
fn paint_planet_cylinder_badge(
    painter: &egui::Painter,
    center: Pos2,
    callsign: &str,
    kind: PlanetKind,
    accent: Color32,
    pal: Palette,
) {
    let pod_w = 88.0_f32;
    let pod_h = 20.0_f32;
    let orb_r = 9.5_f32;
    let total_left = center.x - pod_w * 0.5;
    let orb_center = Pos2::new(total_left + orb_r + 1.0, center.y);
    let cyl_rect = Rect::from_min_max(
        Pos2::new(orb_center.x + 2.0, center.y - pod_h * 0.5 + 1.0),
        Pos2::new(total_left + pod_w, center.y + pod_h * 0.5 - 1.0),
    );
    painter.rect_filled(cyl_rect, CornerRadius::same(9), Color32::from_rgb(12, 19, 31));
    painter.rect_stroke(
        cyl_rect,
        CornerRadius::same(9),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(148, 163, 184, 155)),
        egui::StrokeKind::Inside,
    );
    painter.line_segment(
        [
            Pos2::new(cyl_rect.left() + 10.0, cyl_rect.top() + 2.2),
            Pos2::new(cyl_rect.right() - 10.0, cyl_rect.top() + 2.2),
        ],
        Stroke::new(0.7_f32, Color32::from_rgba_unmultiplied(241, 245, 249, 75)),
    );
    paint_planet_orb(painter, orb_center, orb_r, kind, accent, accent == pal.green);
    let txt_cx = (orb_center.x + orb_r + cyl_rect.right() - 8.0) * 0.5;
    painter.text(
        Pos2::new(txt_cx, center.y + 0.3),
        Align2::CENTER_CENTER,
        callsign,
        FontId::monospace(7.3),
        pal.text,
    );
    painter.circle_filled(Pos2::new(cyl_rect.right() - 7.0, center.y), 2.1, accent);
}

fn short_node_label(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    let token = trimmed.split_whitespace().last().unwrap_or(trimmed);
    truncate_label(token, max_chars)
}

fn payload_file_visual(name: &str, pal: Palette) -> (OrbitalIcon, Color32) {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".webp")
        || lower.ends_with(".gif")
        || lower.ends_with(".bmp")
        || lower.ends_with(".svg")
        || lower.ends_with(".heic")
        || lower.ends_with(".avif")
        || lower.ends_with(".mp4")
        || lower.ends_with(".mov")
        || lower.ends_with(".mkv")
        || lower.ends_with(".webm")
        || lower.ends_with(".avi")
    {
        (OrbitalIcon::Media, pal.cyan) // Images & Videos -> Blue
    } else if lower.ends_with(".json")
        || lower.ends_with(".rs")
        || lower.ends_with(".dart")
        || lower.ends_with(".py")
        || lower.ends_with(".js")
        || lower.ends_with(".ts")
        || lower.ends_with(".html")
        || lower.ends_with(".md")
        || lower.ends_with(".xml")
        || lower.ends_with(".log")
        || lower.ends_with(".txt")
        || lower.starts_with("note:")
        || lower.starts_with("http")
    {
        (OrbitalIcon::Code, pal.green) // Code / Text / Notes -> Green
    } else if lower.ends_with(".zip")
        || lower.ends_with(".7z")
        || lower.ends_with(".tar")
        || lower.ends_with(".gz")
        || lower.ends_with(".rar")
    {
        (OrbitalIcon::Archive, pal.amber) // Archives -> Amber
    } else if lower.ends_with(".mp3")
        || lower.ends_with(".wav")
        || lower.ends_with(".flac")
        || lower.ends_with(".m4a")
        || lower.ends_with(".ogg")
        || lower.ends_with(".aac")
    {
        (OrbitalIcon::File, pal.purple) // Audio -> Purple
    } else if lower.ends_with(".apk") || lower.ends_with(".xapk") || lower.ends_with(".aab") {
        (OrbitalIcon::AppGrid, Color32::from_rgb(244, 114, 182)) // APKs -> Pink
    } else {
        (OrbitalIcon::File, Color32::from_rgb(239, 68, 68)) // PDFs & generic files -> Red
    }
}

// ---------- Compact UI Helpers ----------

fn paint_chamfered_node_badge(
    painter: &egui::Painter,
    rect: Rect,
    label: &str,
    accent: Color32,
    bg: Color32,
    text_col: Color32,
) {
    let compact = rect.height() <= 18.0;
    let cut = if compact { 3.5 } else { 5.0_f32.min(rect.height() * 0.35) };
    let brk_len = if compact { 4.2 } else { 5.5 };
    let pts = vec![
        Pos2::new(rect.left() + cut, rect.top()),
        Pos2::new(rect.right(), rect.top()),
        Pos2::new(rect.right(), rect.bottom() - cut),
        Pos2::new(rect.right() - cut, rect.bottom()),
        Pos2::new(rect.left(), rect.bottom()),
        Pos2::new(rect.left(), rect.top() + cut),
    ];
    painter.add(egui::Shape::convex_polygon(
        pts,
        bg,
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 125),
        ),
    ));
    let brk = Stroke::new(if compact { 1.2_f32 } else { 1.45_f32 }, accent);
    painter.add(egui::Shape::line(
        vec![
            Pos2::new(rect.right() - brk_len, rect.top() + 0.5),
            Pos2::new(rect.right() - 0.5, rect.top() + 0.5),
            Pos2::new(rect.right() - 0.5, rect.top() + brk_len),
        ],
        brk,
    ));
    painter.add(egui::Shape::line(
        vec![
            Pos2::new(rect.left() + 0.5, rect.bottom() - brk_len),
            Pos2::new(rect.left() + 0.5, rect.bottom() - 0.5),
            Pos2::new(rect.left() + brk_len, rect.bottom() - 0.5),
        ],
        brk,
    ));
    painter.line_segment(
        [
            Pos2::new(rect.left() + 0.7, rect.top() + cut),
            Pos2::new(rect.left() + cut, rect.top() + 0.7),
        ],
        brk,
    );
    let led_x = rect.left() + if compact { 8.5 } else { 10.5 };
    let div_x = rect.left() + if compact { 13.8 } else { 17.0 };
    let led = Rect::from_center_size(
        Pos2::new(led_x, rect.center().y),
        Vec2::splat(if compact { 3.8 } else { 4.6 }),
    );
    painter.rect_filled(led, CornerRadius::same(1), accent);
    painter.line_segment(
        [
            Pos2::new(div_x, rect.top() + if compact { 3.6 } else { 5.0 }),
            Pos2::new(div_x, rect.bottom() - if compact { 3.6 } else { 5.0 }),
        ],
        Stroke::new(
            0.8_f32,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 85),
        ),
    );
    let text_cx = div_x + (rect.right() - div_x - 2.0) * 0.5;
    painter.text(
        Pos2::new(text_cx, rect.center().y),
        Align2::CENTER_CENTER,
        label,
        FontId::monospace(if compact { 7.6 } else { 8.2 }),
        text_col,
    );
}

#[allow(dead_code)]
fn render_stage_strip(ui: &mut egui::Ui, pal: Palette, stage: OrbitalStage) {
    render_stage_strip_synced(ui, pal, stage, ["STAGED", "ORBIT", "DEPLOY", "RTN"], 0.0, false, ui.available_width());
}

fn render_stage_strip_synced(
    ui: &mut egui::Ui,
    pal: Palette,
    stage: OrbitalStage,
    labels: [&str; 4],
    progress: f32,
    active_run: bool,
    strip_w: f32,
) {
    let stages = [
        OrbitalStage::Staged,
        OrbitalStage::Orbit,
        OrbitalStage::Deploy,
        OrbitalStage::Return,
    ];
    let active_idx = stages.iter().position(|s| *s == stage).unwrap_or(0);
    let seg_progress = match stage {
        OrbitalStage::Staged => if active_run { (progress / 0.16).clamp(0.0, 1.0) } else { 0.0 },
        OrbitalStage::Orbit => ((progress - 0.16) / 0.34).clamp(0.0, 1.0),
        OrbitalStage::Deploy => ((progress - 0.50) / 0.26).clamp(0.0, 1.0),
        OrbitalStage::Return => ((progress - 0.76) / 0.24).clamp(0.0, 1.0),
    };
    let t = ui.ctx().input(|i| i.time as f32);
    let blink = if active_run || active_idx > 0 {
        0.38 + 0.62 * ((t * 5.2).sin() * 0.5 + 0.5)
    } else {
        0.88
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let bus_w = 5.0_f32;
        let total_pills_w = (strip_w - bus_w * 3.0).max(96.0);
        let base_pill_w = (total_pills_w / 4.0).floor();
        let last_pill_w = total_pills_w - base_pill_w * 3.0;
        for (i, (st, lbl)) in stages.into_iter().zip(labels.into_iter()).enumerate() {
            let pill_w = if i == 3 { last_pill_w } else { base_pill_w };
            if i > 0 {
                let (bus_r, _) = ui.allocate_exact_size(Vec2::new(bus_w, 24.0), Sense::hover());
                let bus_col = if i <= active_idx {
                    Color32::from_rgba_unmultiplied(pal.green.r(), pal.green.g(), pal.green.b(), 185)
                } else {
                    pal.border
                };
                ui.painter().line_segment(
                    [Pos2::new(bus_r.left(), bus_r.center().y), Pos2::new(bus_r.right(), bus_r.center().y)],
                    Stroke::new(1.5_f32, bus_col),
                );
            }
            let is_active = st == stage;
            let is_done = i < active_idx && (active_run || active_idx > 0);
            let accent = match i {
                0 => pal.cyan,
                1 => pal.orange,
                2 => pal.cyan,
                _ => pal.green,
            };
            let bg = if is_active {
                Color32::from_rgba_unmultiplied(
                    accent.r(),
                    accent.g(),
                    accent.b(),
                    (30.0 + 22.0 * blink) as u8,
                )
            } else if is_done {
                Color32::from_rgba_unmultiplied(pal.green.r(), pal.green.g(), pal.green.b(), 20)
            } else {
                Color32::from_rgb(14, 19, 29)
            };
            let border = if is_active {
                Color32::from_rgba_unmultiplied(
                    accent.r(),
                    accent.g(),
                    accent.b(),
                    (135.0 + 115.0 * blink) as u8,
                )
            } else if is_done {
                Color32::from_rgba_unmultiplied(pal.green.r(), pal.green.g(), pal.green.b(), 110)
            } else {
                pal.border
            };
            let fg = if is_active {
                accent
            } else if is_done {
                Color32::from_rgba_unmultiplied(pal.green.r(), pal.green.g(), pal.green.b(), 225)
            } else {
                pal.subtle
            };
            let (rect, _) = ui.allocate_exact_size(Vec2::new(pill_w, 24.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(if is_active { 1.1_f32 } else { 0.85_f32 }, border),
                egui::StrokeKind::Inside,
            );
            // Active scan progress underline / completed green rail
            if is_active && active_run && seg_progress > 0.01 {
                let bar = Rect::from_min_max(
                    Pos2::new(rect.left() + 1.0, rect.bottom() - 2.6),
                    Pos2::new(rect.left() + 1.0 + (rect.width() - 2.0) * seg_progress, rect.bottom() - 0.6),
                );
                ui.painter().rect_filled(bar, CornerRadius::ZERO, accent);
            } else if is_done {
                let bar = Rect::from_min_max(
                    Pos2::new(rect.left() + 1.0, rect.bottom() - 2.0),
                    Pos2::new(rect.right() - 1.0, rect.bottom() - 0.5),
                );
                ui.painter().rect_filled(
                    bar,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(pal.green.r(), pal.green.g(), pal.green.b(), 180),
                );
            }
            let led_x = rect.left() + 9.0;
            let text_x = if is_active || is_done { rect.center().x + 4.0 } else { rect.center().x };
            if is_active {
                ui.painter().rect_filled(
                    Rect::from_center_size(Pos2::new(led_x, rect.center().y), Vec2::splat(4.4)),
                    CornerRadius::same(1),
                    Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (255.0 * blink) as u8),
                );
            } else if is_done {
                ui.painter().rect_filled(
                    Rect::from_center_size(Pos2::new(led_x, rect.center().y), Vec2::splat(3.8)),
                    CornerRadius::same(1),
                    pal.green,
                );
            }
            ui.painter().text(
                Pos2::new(text_x, rect.center().y),
                Align2::CENTER_CENTER,
                lbl,
                FontId::monospace(7.8),
                fg,
            );
        }
    });
}

fn matrix_tile(
    ui: &mut egui::Ui,
    pal: Palette,
    icon: OrbitalIcon,
    label: &str,
    accent: Color32,
) -> egui::Response {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 27.0), Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(26, 36, 52)
    } else {
        pal.tile
    };
    let border = if resp.hovered() {
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 155)
    } else {
        pal.tile_border
    };
    ui.painter().rect_filled(r, CornerRadius::same(7), bg);
    ui.painter()
        .rect_stroke(r, CornerRadius::same(7), Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::monospace(9.4), pal.text);
    let total_w = 13.5 + 6.0 + g.size().x;
    let start_x = r.center().x - total_w * 0.5;
    paint_orbital_icon(
        ui.painter(),
        Pos2::new(start_x + 6.75, r.center().y),
        13.5,
        icon,
        accent,
    );
    ui.painter().text(
        Pos2::new(start_x + 19.5, r.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::monospace(9.4),
        pal.text,
    );
    resp
}

fn compact_toggle_cell(
    ui: &mut egui::Ui,
    pal: Palette,
    icon: OrbitalIcon,
    title: &str,
    subtitle: &str,
    on: bool,
) -> bool {
    let mut toggled = false;
    let accent = if on { pal.green } else { pal.muted };
    egui::Frame::new()
        .fill(pal.well)
        .corner_radius(CornerRadius::same(9))
        .stroke(Stroke::new(
            1.0_f32,
            if on {
                Color32::from_rgba_unmultiplied(34, 197, 94, 90)
            } else {
                pal.border
            },
        ))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                paint_orbital_icon(ui.painter(), ic_r.center(), 14.5, icon, accent);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(
                        egui::RichText::new(title)
                            .size(9.4)
                            .strong()
                            .color(pal.text),
                    );
                    ui.label(
                        egui::RichText::new(subtitle)
                            .monospace()
                            .size(6.8)
                            .color(pal.muted),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if orbital_toggle_switch(ui, pal, on, title).clicked() {
                        toggled = true;
                    }
                });
            });
        });
    toggled
}

fn ctrl_chip_btn(ui: &mut egui::Ui, pal: Palette, label: &str, fg: Color32) -> egui::Response {
    ctrl_chip_btn_accent(ui, pal, label, fg, Color32::from_rgb(43, 54, 75))
}

fn ctrl_chip_btn_accent(
    ui: &mut egui::Ui,
    pal: Palette,
    label: &str,
    fg: Color32,
    border: Color32,
) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(label).monospace().size(8.4).strong().color(fg))
            .fill(pal.tile)
            .stroke(Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(border.r(), border.g(), border.b(), 145),
            ))
            .corner_radius(CornerRadius::same(6)),
    )
}

fn orbital_status_pill(ui: &mut egui::Ui, label: &str, color: Color32) {
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        FontId::monospace(7.6),
        color,
    );
    let w = (galley.size().x + 12.0).max(34.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 19.0), Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(5),
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 30),
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 125),
        ),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::monospace(7.6),
        color,
    );
}

fn orbital_icon_badge(ui: &mut egui::Ui, icon: OrbitalIcon, accent: Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
    ui.painter().rect_filled(
        r,
        CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 30),
    );
    ui.painter().rect_stroke(
        r,
        CornerRadius::same(4),
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 82),
        ),
        egui::StrokeKind::Inside,
    );
    let anim = matches!(
        icon,
        OrbitalIcon::Hotspot
            | OrbitalIcon::CloudBeacon
            | OrbitalIcon::QrDisplay
            | OrbitalIcon::Radar
            | OrbitalIcon::Inbox
    );
    let t = anim.then(|| ui.ctx().input(|i| i.time as f32));
    paint_orbital_icon_animated(ui.painter(), r.center(), 14.5, icon, accent, t);
}

fn orbital_card_eyebrow(
    ui: &mut egui::Ui,
    _pal: Palette,
    icon: OrbitalIcon,
    title: &str,
    accent: Color32,
    badge: Option<(&str, Color32)>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
        paint_orbital_icon(ui.painter(), ic_r.center(), 12.0, icon, accent);
        ui.label(
            egui::RichText::new(title)
                .monospace()
                .size(8.2)
                .strong()
                .color(accent),
        );
        if let Some((b_txt, b_col)) = badge {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                orbital_status_pill(ui, b_txt, b_col);
            });
        }
    });
}

fn orbital_toggle_switch(ui: &mut egui::Ui, pal: Palette, on: bool, label: &str) -> egui::Response {
    // Crisp square aerospace rocker detent switch (zero rounded pills!)
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(38.0, 18.0), Sense::click());
    let track_fill = if on {
        Color32::from_rgba_unmultiplied(34, 197, 94, 42)
    } else {
        pal.well
    };
    let track_stroke = if on {
        pal.green
    } else if resp.hovered() {
        pal.cyan
    } else {
        pal.tile_border
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(2), track_fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.1_f32, track_stroke),
        egui::StrokeKind::Inside,
    );
    // Track I / O micro-markings
    if on {
        ui.painter().line_segment(
            [Pos2::new(rect.left() + 6.5, rect.center().y - 3.0), Pos2::new(rect.left() + 6.5, rect.center().y + 3.0)],
            Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(34, 197, 94, 210)),
        );
    } else {
        ui.painter().rect_stroke(
            Rect::from_center_size(Pos2::new(rect.right() - 6.5, rect.center().y), Vec2::splat(5.0)),
            CornerRadius::same(1),
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(148, 163, 184, 155)),
            egui::StrokeKind::Inside,
        );
    }
    let knob_cx = if on { rect.right() - 9.0 } else { rect.left() + 9.0 };
    let knob_rect = Rect::from_center_size(Pos2::new(knob_cx, rect.center().y), Vec2::splat(12.5));
    let knob_col = if on { pal.green } else { pal.muted };
    ui.painter().rect_filled(
        knob_rect,
        CornerRadius::same(1),
        Color32::from_rgba_unmultiplied(knob_col.r(), knob_col.g(), knob_col.b(), if on { 64 } else { 32 }),
    );
    ui.painter().rect_stroke(
        knob_rect,
        CornerRadius::same(1),
        Stroke::new(1.1_f32, knob_col),
        egui::StrokeKind::Inside,
    );
    ui.painter().line_segment(
        [Pos2::new(knob_cx, knob_rect.top() + 3.0), Pos2::new(knob_cx, knob_rect.bottom() - 3.0)],
        Stroke::new(1.8_f32, knob_col),
    );
    resp.on_hover_text(format!("{label}: {}", if on { "ON" } else { "OFF" }))
}

fn orbital_scroll_area<R>(
    ui: &mut egui::Ui,
    pal: Palette,
    id_salt: &str,
    max_height: Option<f32>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let outer_inactive = ui.visuals().widgets.inactive.bg_fill;
    let outer_hovered = ui.visuals().widgets.hovered.bg_fill;
    let outer_active = ui.visuals().widgets.active.bg_fill;
    let outer_inactive_stroke = ui.visuals().widgets.inactive.bg_stroke;
    let outer_hovered_stroke = ui.visuals().widgets.hovered.bg_stroke;

    ui.scope(|ui| {
        let style = ui.style_mut();
        style.spacing.scroll = egui::style::ScrollStyle {
            floating: true,
            bar_width: 0.0,
            handle_min_length: 0.0,
            bar_inner_margin: 0.0,
            bar_outer_margin: 0.0,
            floating_width: 0.0,
            floating_allocated_width: 0.0,
            foreground_color: false,
            dormant_background_opacity: 0.0,
            active_background_opacity: 0.0,
            interact_background_opacity: 0.0,
            dormant_handle_opacity: 0.0,
            active_handle_opacity: 0.0,
            interact_handle_opacity: 0.0,
        };
        let v = &mut style.visuals;
        v.extreme_bg_color = pal.well;
        v.widgets.inactive.bg_fill = Color32::TRANSPARENT;
        v.widgets.inactive.bg_stroke = Stroke::NONE;
        v.widgets.hovered.bg_fill = Color32::TRANSPARENT;
        v.widgets.hovered.bg_stroke = Stroke::NONE;
        v.widgets.active.bg_fill = Color32::TRANSPARENT;
        v.widgets.active.bg_stroke = Stroke::NONE;

        let mut sa = egui::ScrollArea::vertical()
            .id_salt(id_salt)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([false, false]);
        if let Some(mh) = max_height {
            sa = sa.max_height(mh);
        }
        sa.show(ui, |ui| {
            let iv = ui.visuals_mut();
            iv.widgets.inactive.bg_fill = outer_inactive;
            iv.widgets.hovered.bg_fill = outer_hovered;
            iv.widgets.active.bg_fill = outer_active;
            iv.widgets.inactive.bg_stroke = outer_inactive_stroke;
            iv.widgets.hovered.bg_stroke = outer_hovered_stroke;
            add_contents(ui)
        })
    })
    .inner
}

fn status_pill_bar(ui: &mut egui::Ui, pal: Palette, text: &str, is_error: bool, dismissible: bool) -> bool {
    let mut dismissed = false;
    let bg = if is_error { pal.error_bg } else { Color32::from_rgba_unmultiplied(56, 189, 248, 28) };
    let fg = if is_error { pal.error } else { pal.cyan };
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(7))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 80)))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(truncate_label(text, 44)).monospace().size(9.5).color(fg));
                if dismissible {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Label::new(egui::RichText::new("×").size(12.0).color(fg)).sense(Sense::click())).clicked() {
                            dismissed = true;
                        }
                    });
                }
            });
        });
    dismissed
}

fn header_icon_btn(
    ui: &mut egui::Ui,
    pal: Palette,
    active: bool,
    danger: bool,
    beacon: bool,
    tooltip: &str,
    icon: OrbitalIcon,
) -> egui::Response {
    // Larger uniform 28x28 boxed aerospace buttons aligned cleanly across the header
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let bg = if danger && resp.hovered() {
        Color32::from_rgba_unmultiplied(239, 68, 68, 52)
    } else if active {
        Color32::from_rgba_unmultiplied(56, 189, 248, 38)
    } else if beacon {
        Color32::from_rgb(10, 17, 29)
    } else if resp.hovered() {
        pal.tile
    } else {
        Color32::from_rgba_unmultiplied(15, 22, 34, 180)
    };
    let border = if danger && resp.hovered() {
        Color32::from_rgba_unmultiplied(239, 68, 68, 170)
    } else if active || beacon {
        Color32::from_rgba_unmultiplied(56, 189, 248, if resp.hovered() { 210 } else { 115 })
    } else if resp.hovered() {
        pal.cyan
    } else {
        pal.border
    };
    let fg = if danger && resp.hovered() {
        Color32::from_rgb(248, 113, 113)
    } else if active || beacon {
        pal.cyan
    } else if resp.hovered() {
        pal.text
    } else {
        Color32::from_rgb(180, 194, 214)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
    ui.painter()
        .rect_stroke(rect, CornerRadius::same(5), Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
    let anim_t = beacon.then(|| ui.ctx().input(|i| i.time as f32));
    paint_orbital_icon_animated(ui.painter(), rect.center(), if beacon { 16.5 } else { 15.5 }, icon, fg, anim_t);
    resp.on_hover_text(tooltip)
}

fn small_link_button(ui: &mut egui::Ui, color: Color32, label: &str) -> egui::Response {
    ui.add(
        egui::Label::new(egui::RichText::new(label).monospace().size(9.5).strong().color(color))
            .sense(Sense::click()),
    )
}

fn compact_rate(bps: f32) -> String {
    if bps >= 1_048_576.0 {
        format!("{:.1} MB/s", bps / 1_048_576.0)
    } else if bps >= 1024.0 {
        format!("{:.0} KB/s", bps / 1024.0)
    } else {
        format!("{:.0} B/s", bps)
    }
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let prefix: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{prefix}…")
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "space_grotesk".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/SpaceGrotesk-Medium.ttf")).into(),
    );
    fonts.font_data.insert(
        "jetbrains_mono".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf")).into(),
    );
    fonts.font_data.insert(
        "jetbrains_mono_extrabold".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono-ExtraBold.ttf")).into(),
    );
    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.insert(0, "space_grotesk".to_owned());
    }
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.insert(0, "jetbrains_mono".to_owned());
    }
    fonts
        .families
        .entry(FontFamily::Name("display_extrabold".into()))
        .or_default()
        .push("jetbrains_mono_extrabold".to_owned());
    ctx.set_fonts(fonts);
}

fn extract_win32_hwnd(cc: &eframe::CreationContext<'_>) -> Option<isize> {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(wh) = cc.window_handle() {
            if let RawWindowHandle::Win32(h) = wh.as_raw() {
                return Some(h.hwnd.get());
            }
        }
    }
    let _ = cc;
    None
}

fn apply_win11_rounded_style(hwnd: isize) {
    #[cfg(windows)]
    {
        #[link(name = "dwmapi")]
        extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: isize,
                dw_attribute: u32,
                pv_attribute: *const u32,
                cb_attribute: u32,
            ) -> i32;
        }
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWCP_ROUND: u32 = 2;
        const DWMWA_BORDER_COLOR: u32 = 34;
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        let dark: u32 = 1;
        let border_color: u32 = 0x0032_251E; // BGR for #1E2532
        unsafe {
            let pref = DWMWCP_ROUND;
            DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark, 4);
            DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &pref, 4);
            DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &border_color, 4);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
    }
}

#[cfg(windows)]
mod aspect_lock {
    use std::sync::atomic::{AtomicIsize, Ordering};

    const BASE_ASPECT: f64 = 408.0 / 716.0;
    const MIN_LOGICAL_W: f64 = 340.0;
    const MAX_LOGICAL_W: f64 = 540.0;
    const WM_SIZING: u32 = 0x0214;
    const GWLP_WNDPROC: i32 = -4;
    const WMSZ_LEFT: usize = 1;
    const WMSZ_TOP: usize = 3;
    const WMSZ_TOPLEFT: usize = 4;
    const WMSZ_TOPRIGHT: usize = 5;
    const WMSZ_BOTTOM: usize = 6;
    const WMSZ_BOTTOMLEFT: usize = 7;

    static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);

    #[repr(C)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SetWindowLongPtrW(hwnd: isize, n_index: i32, new_long: isize) -> isize;
        fn CallWindowProcW(
            prev: isize,
            hwnd: isize,
            msg: u32,
            wparam: usize,
            lparam: isize,
        ) -> isize;
        fn GetDpiForWindow(hwnd: isize) -> u32;
        fn GetClientRect(hwnd: isize, lp_rect: *mut WinRect) -> i32;
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: isize,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        if msg == WM_SIZING && lparam != 0 {
            let rect = &mut *(lparam as *mut WinRect);
            let scale = (GetDpiForWindow(hwnd).max(96) as f64) / 96.0;
            let min_w = (MIN_LOGICAL_W * scale).round();
            let max_w = (MAX_LOGICAL_W * scale).round();
            let cur_w = (rect.right - rect.left) as f64;
            let cur_h = (rect.bottom - rect.top) as f64;
            let drive_by_h = matches!(wparam, WMSZ_TOP | WMSZ_BOTTOM);
            let target_w = if drive_by_h {
                (cur_h * BASE_ASPECT).clamp(min_w, max_w)
            } else {
                cur_w.clamp(min_w, max_w)
            };
            let target_h = (target_w / BASE_ASPECT).round() as i32;
            let tw = target_w.round() as i32;
            if matches!(wparam, WMSZ_LEFT | WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT) {
                rect.left = rect.right - tw;
            } else {
                rect.right = rect.left + tw;
            }
            if matches!(wparam, WMSZ_TOP | WMSZ_TOPLEFT | WMSZ_TOPRIGHT) {
                rect.top = rect.bottom - target_h;
            } else {
                rect.bottom = rect.top + target_h;
            }
        }
        let orig = ORIG_WNDPROC.load(Ordering::Acquire);
        if orig != 0 {
            CallWindowProcW(orig, hwnd, msg, wparam, lparam)
        } else {
            0
        }
    }

    pub fn install(hwnd: isize) {
        if ORIG_WNDPROC.load(Ordering::Acquire) != 0 {
            return;
        }
        unsafe {
            let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, wnd_proc as *const () as isize);
            if prev != 0 {
                ORIG_WNDPROC.store(prev, Ordering::Release);
            }
        }
    }

    pub fn dpi_scale(hwnd: isize) -> Option<f32> {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if dpi > 0 { Some(dpi as f32 / 96.0) } else { None }
    }

    pub fn client_width(hwnd: isize) -> Option<i32> {
        let mut r = WinRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let ok = unsafe { GetClientRect(hwnd, &mut r) };
        if ok != 0 && r.right > r.left {
            Some(r.right - r.left)
        } else {
            None
        }
    }

    pub fn hide_to_tray(hwnd: isize) {
        unsafe {
            let _ = ShowWindow(hwnd, 0); // SW_HIDE
        }
    }

    pub fn show_from_tray(hwnd: isize) {
        unsafe {
            let _ = ShowWindow(hwnd, 5); // SW_SHOW
            let _ = ShowWindow(hwnd, 9); // SW_RESTORE
        }
    }

    pub fn request_close_from_tray(hwnd: isize) {
        const WM_CLOSE: u32 = 0x0010;
        const SW_SHOWNA: i32 = 8;
        #[link(name = "user32")]
        extern "system" {
            fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
        }
        unsafe {
            // Unhide without stealing focus so winit/eframe receives WM_PAINT and honors ViewportCommand::Close.
            let _ = ShowWindow(hwnd, SW_SHOWNA);
            let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    }
}

fn install_aspect_lock_subclass(hwnd: isize) {
    #[cfg(windows)]
    aspect_lock::install(hwnd);
    #[cfg(not(windows))]
    let _ = hwnd;
}

fn query_hwnd_dpi_scale(hwnd: isize) -> Option<f32> {
    #[cfg(windows)]
    return aspect_lock::dpi_scale(hwnd);
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        None
    }
}

fn query_hwnd_client_width(hwnd: isize) -> Option<i32> {
    #[cfg(windows)]
    return aspect_lock::client_width(hwnd);
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        None
    }
}

#[cfg(windows)]
fn hide_hwnd_to_tray(hwnd: isize) {
    aspect_lock::hide_to_tray(hwnd);
}

#[cfg(windows)]
fn show_hwnd_from_tray(hwnd: isize) {
    aspect_lock::show_from_tray(hwnd);
}

#[cfg(windows)]
fn request_close_from_tray(hwnd: isize) {
    aspect_lock::request_close_from_tray(hwnd);
}

#[cfg(windows)]
fn copy_text_to_clipboard(text: &str) -> bool {
    use std::ffi::c_void;
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(hwnd_new_owner: isize) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(u_format: u32, h_mem: *mut c_void) -> *mut c_void;
        fn CloseClipboard() -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
        fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(h_mem: *mut c_void) -> i32;
        fn GlobalFree(h_mem: *mut c_void) -> *mut c_void;
    }
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(0) == 0 {
            return false;
        }
        let _ = EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if hmem.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(hmem);
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(hmem);
        let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
        if !ok {
            let _ = GlobalFree(hmem);
        }
        let _ = CloseClipboard();
        ok
    }
}

#[cfg(not(windows))]
fn copy_text_to_clipboard(_text: &str) -> bool {
    false
}

fn apply_theme(ctx: &egui::Context, pal: Palette) {
    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(TextStyle::Heading, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Body, FontId::new(12.0, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Button, FontId::new(11.5, FontFamily::Proportional));
    style.text_styles.insert(TextStyle::Small, FontId::new(10.0, FontFamily::Monospace));
    style.spacing.item_spacing = Vec2::new(6.0, 5.0);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.scroll = egui::style::ScrollStyle {
        floating: true,
        bar_width: 0.0,
        handle_min_length: 0.0,
        bar_inner_margin: 0.0,
        bar_outer_margin: 0.0,
        floating_width: 0.0,
        floating_allocated_width: 0.0,
        foreground_color: false,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        dormant_handle_opacity: 0.0,
        active_handle_opacity: 0.0,
        interact_handle_opacity: 0.0,
    };

    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = pal.card;
    visuals.panel_fill = pal.shell;
    visuals.window_stroke = Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(56, 189, 248, 70));
    visuals.extreme_bg_color = pal.well;
    visuals.faint_bg_color = pal.card;
    visuals.override_text_color = Some(pal.text);
    visuals.widgets.noninteractive.bg_fill = pal.card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.border);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);
    visuals.widgets.inactive.bg_fill = pal.tile;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal.tile_border);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(24, 33, 49);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.cyan);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.bg_fill = Color32::from_rgba_unmultiplied(56, 189, 248, 42);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal.cyan);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    visuals.widgets.open.bg_fill = Color32::from_rgb(17, 26, 43);
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, pal.cyan);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(56, 189, 248, 42);
    visuals.selection.stroke = Stroke::new(1.0_f32, pal.cyan);
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, 155),
    };
    style.visuals = visuals;
    ctx.set_style(style);
}

enum ClipboardPayload {
    Files(Vec<PathBuf>),
    Text(String),
    Empty,
}

fn read_windows_clipboard_payload() -> ClipboardPayload {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = r#"
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
if ([System.Windows.Forms.Clipboard]::ContainsImage()) {
    $img = [System.Windows.Forms.Clipboard]::GetImage()
    if ($img -ne $null) {
        $dir = Join-Path $env:TEMP "OrbitalDrop\clipboard"
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        $name = "clipboard_" + (Get-Date -Format "yyyyMMdd_HHmmss") + ".png"
        $out = Join-Path $dir $name
        $img.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
        $img.Dispose()
        Write-Output ("IMAGE:" + $out)
        exit 0
    }
}
if ([System.Windows.Forms.Clipboard]::ContainsFileDropList()) {
    $files = [System.Windows.Forms.Clipboard]::GetFileDropList()
    foreach ($f in $files) {
        if (Test-Path -LiteralPath $f -PathType Leaf) {
            Write-Output ("FILE:" + $f)
        }
    }
    exit 0
}
$txt = [System.Windows.Forms.Clipboard]::GetText()
if (-not [string]::IsNullOrWhiteSpace($txt)) {
    Write-Output ("TEXT:" + $txt)
}
"#;
        if let Ok(out) = Command::new("powershell.exe")
            .args(["-STA", "-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            if out.status.success() {
                let raw = String::from_utf8_lossy(&out.stdout);
                let mut files = Vec::new();
                for line in raw.lines() {
                    if let Some(p) = line.strip_prefix("IMAGE:") {
                        let pb = PathBuf::from(p.trim());
                        if pb.exists() {
                            return ClipboardPayload::Files(vec![pb]);
                        }
                    } else if let Some(p) = line.strip_prefix("FILE:") {
                        let pb = PathBuf::from(p.trim());
                        if pb.exists() {
                            files.push(pb);
                        }
                    }
                }
                if !files.is_empty() {
                    return ClipboardPayload::Files(files);
                }
                if let Some(t) = raw.strip_prefix("TEXT:") {
                    let clean = t.trim().to_string();
                    if !clean.is_empty() {
                        return ClipboardPayload::Text(clean);
                    }
                }
            }
        }
    }
    ClipboardPayload::Empty
}

fn set_windows_autostart(enable: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let exe = std::env::current_exe().map_err(|e| format!("exe path: {e}"))?;
        let status = if enable {
            Command::new("reg")
                .args([
                    "add",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "OrbitalDrop",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &format!("\"{}\"", exe.display()),
                    "/f",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("reg add: {e}"))?
        } else {
            Command::new("reg")
                .args([
                    "delete",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "OrbitalDrop",
                    "/f",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("reg delete: {e}"))?
        };
        if status.success() || !enable {
            Ok(())
        } else {
            Err("Could not update Windows startup entry".to_string())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enable;
        Err("Startup toggle supported on Windows".to_string())
    }
}

/// Extracts active USB/online serials from `adb devices` stdout, ignoring offline/unauthorized rows.
pub fn parse_adb_serials(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let serial = parts.next()?;
            let state = parts.next()?;
            if state == "device" && !serial.eq_ignore_ascii_case("List") {
                Some(serial.to_string())
            } else {
                None
            }
        })
        .collect()
}

fn run_adb_reverse(port: u16) -> Result<String, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let local_adb = std::env::var("LOCALAPPDATA")
            .ok()
            .map(|p| PathBuf::from(p).join("Android\\Sdk\\platform-tools\\adb.exe"));
        let adb_bin = local_adb
            .filter(|p| p.exists())
            .unwrap_or_else(|| PathBuf::from("adb"));

        let dev_out = Command::new(&adb_bin)
            .arg("devices")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("ADB not found ({e}). Check Wi-Fi or USB debugging."))?;

        let serials = parse_adb_serials(&String::from_utf8_lossy(&dev_out.stdout));
        if serials.is_empty() {
            return Err("No USB debugging phone detected".to_string());
        }

        let spec = format!("tcp:{port}");
        let mut bridged_count = 0usize;
        let mut last_err = String::new();
        for serial in &serials {
            if let Ok(out) = Command::new(&adb_bin)
                .args(["-s", serial, "reverse", &spec, &spec])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                if out.status.success() {
                    bridged_count += 1;
                } else {
                    last_err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                }
            }
        }
        if bridged_count > 0 {
            Ok(format!("USB bridged ({bridged_count} device) on 127.0.0.1:{port}"))
        } else {
            Err(if last_err.is_empty() {
                "No USB debugging phone detected".to_string()
            } else {
                format!("ADB: {last_err}")
            })
        }
    }
    #[cfg(not(windows))]
    {
        let _ = port;
        Err("USB bridge supported on Windows".to_string())
    }
}

fn restore_window(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}

fn is_executable_ext(path: &std::path::Path) -> bool {
    const BLOCKED: &[&str] = &[
        "exe", "msi", "msp", "bat", "cmd", "ps1", "vbs", "vbe", "js", "jse", "wsf", "wsh",
        "scr", "com", "pif", "reg", "hta",
    ];
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| BLOCKED.iter().any(|b| s.eq_ignore_ascii_case(b)))
        .unwrap_or(false)
}

/// Opens a saved payload directly in the OS default viewer (like LocalSend "Open File").
/// Refuses to auto-execute scripts/binaries — reveals them safely in Explorer instead.
fn open_file_in_default_app(path: &PathBuf) {
    if !path.is_file() {
        open_in_explorer(path);
        return;
    }
    if is_executable_ext(path) {
        open_in_explorer(path);
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: isize,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }
        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let file: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let res = unsafe {
            ShellExecuteW(
                0,
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1, // SW_SHOWNORMAL
            )
        };
        if res <= 32 {
            open_in_explorer(path);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

fn open_folder_in_explorer(dir: &PathBuf) {
    #[cfg(windows)]
    {
        let _ = std::fs::create_dir_all(dir);
        let _ = Command::new("explorer").arg(dir).spawn();
    }
    #[cfg(not(windows))]
    let _ = dir;
}

fn open_in_explorer(path: &PathBuf) {
    #[cfg(windows)]
    {
        if path.is_file() {
            let _ = Command::new("explorer")
                .arg(format!("/select,{}", path.display()))
                .spawn();
        } else if path.is_dir() {
            let _ = Command::new("explorer").arg(path).spawn();
        } else if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
            // Never call create_dir_all on a missing file path!
            let _ = Command::new("explorer").arg(parent).spawn();
        }
    }
    #[cfg(not(windows))]
    let _ = path;
}

fn collect_paths_recursive(path: &PathBuf, out: &mut Vec<PathBuf>) {
    if path.is_file() {
        out.push(path.clone());
    } else if path.is_dir() {
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                collect_paths_recursive(&entry.path(), out);
            }
        }
    }
}

fn build_tray(
    id_open: &MenuId,
    id_folder: &MenuId,
    id_copy: &MenuId,
    id_quit: &MenuId,
) -> Option<TrayIcon> {
    let menu = Menu::new();
    let item_open = MenuItem::with_id(id_open.clone(), "Open OrbitalDrop", true, None);
    let item_folder = MenuItem::with_id(id_folder.clone(), "Open Drop Bay Folder", true, None);
    let item_copy = MenuItem::with_id(id_copy.clone(), "Copy Pair Link", true, None);
    let item_quit = MenuItem::with_id(id_quit.clone(), "Quit OrbitalDrop", true, None);
    let _ = menu.append_items(&[
        &item_open,
        &item_folder,
        &item_copy,
        &PredefinedMenuItem::separator(),
        &item_quit,
    ]);

    let icon = build_tray_icon().ok()?;
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("OrbitalDrop — Direct Wi-Fi & USB Drop Bay")
        .with_icon(icon)
        .build()
        .ok()
}

fn build_tray_icon() -> Result<Icon, tray_icon::BadIcon> {
    let rgba = include_bytes!("../assets/orbitaldrop_32.rgba").to_vec();
    Icon::from_rgba(rgba, 32, 32)
}

#[cfg(test)]
mod tests {
    use super::{
        orbital_stage_from_progress, parse_adb_serials, retrieve_capsule_mode, OrbitalStage,
        RetrieveCapsuleMode,
    };

    #[test]
    fn parses_only_online_adb_device_serials() {
        let sample = "List of devices attached\r\n\
                      DEVSERIAL000123\tdevice\r\n\
                      emulator-5554\toffline\r\n\
                      ABC123\tunauthorized\r\n\
                      192.168.1.4:5555\tdevice\r\n\r\n";
        assert_eq!(
            parse_adb_serials(sample),
            vec!["DEVSERIAL000123".to_string(), "192.168.1.4:5555".to_string()]
        );
    }

    #[test]
    fn maps_transfer_progress_to_orbital_stages() {
        assert_eq!(orbital_stage_from_progress(0.0, false, None), OrbitalStage::Staged);
        assert_eq!(orbital_stage_from_progress(0.10, true, None), OrbitalStage::Staged);
        assert_eq!(orbital_stage_from_progress(0.35, true, None), OrbitalStage::Orbit);
        assert_eq!(orbital_stage_from_progress(0.62, true, None), OrbitalStage::Deploy);
        assert_eq!(orbital_stage_from_progress(0.90, true, None), OrbitalStage::Return);
        assert_eq!(orbital_stage_from_progress(0.0, false, Some(2.0)), OrbitalStage::Orbit);
        assert_eq!(orbital_stage_from_progress(0.0, false, Some(7.2)), OrbitalStage::Staged);
    }

    #[test]
    fn retrieve_capsule_stays_stowed_in_sky_until_payload_arrives() {
        assert_eq!(
            retrieve_capsule_mode(false, 0.0, false, false),
            RetrieveCapsuleMode::SkyStandby
        );
        assert_eq!(
            retrieve_capsule_mode(false, 0.0, true, false),
            RetrieveCapsuleMode::PendingHold
        );
        assert_eq!(
            retrieve_capsule_mode(true, 0.15, true, false),
            RetrieveCapsuleMode::Entry
        );
        assert_eq!(
            retrieve_capsule_mode(true, 0.40, true, false),
            RetrieveCapsuleMode::ChuteDeploy
        );
        assert_eq!(
            retrieve_capsule_mode(true, 0.72, true, false),
            RetrieveCapsuleMode::ChuteDescend
        );
        assert_eq!(
            retrieve_capsule_mode(true, 0.95, false, true),
            RetrieveCapsuleMode::Touchdown
        );
        assert_eq!(
            retrieve_capsule_mode(false, 0.0, false, true),
            RetrieveCapsuleMode::Secured
        );
    }
}
