#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ble_beacon;
mod config;
mod firewall;
mod galaxy_qr;
mod hotspot;
mod orbital_cloud;
mod orbital_icons;
mod server;
mod single_instance;
mod state;
mod ui;
mod util;

use config::AppConfig;
use eframe::egui;
use single_instance::{acquire_or_wake, AcquireOutcome};
use state::AppState;
use std::sync::Arc;
use ui::SendMeApp;

fn main() -> eframe::Result<()> {
    let instance_guard = match acquire_or_wake() {
        AcquireOutcome::Primary(guard) => Arc::new(guard),
        AcquireOutcome::SignaledExisting => return Ok(()),
    };

    let cfg = AppConfig::load_or_create().expect("failed to load OrbitalDrop config");
    let state = AppState::new(cfg);

    let server_state = state.clone();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        rt.block_on(server::run_server(server_state));
    });

    let icon_rgba = include_bytes!("../assets/orbitaldrop_64.rgba").to_vec();
    let viewport = egui::ViewportBuilder::default()
        .with_title("OrbitalDrop")
        .with_inner_size([408.0, 716.0])
        .with_min_inner_size([340.0, 597.0])
        .with_max_inner_size([540.0, 948.0])
        .with_resizable(true)
        .with_decorations(false)
        .with_drag_and_drop(true)
        .with_icon(egui::IconData {
            rgba: icon_rgba,
            width: 64,
            height: 64,
        });

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let guard_for_app = Arc::clone(&instance_guard);
    eframe::run_native(
        "OrbitalDrop",
        options,
        Box::new(move |cc| Ok(Box::new(SendMeApp::new(cc, state.clone(), Some(guard_for_app))))),
    )
}
