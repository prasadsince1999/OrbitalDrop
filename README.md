<div align="center">
  <img src="docs/assets/orbitaldrop-logo.png" alt="OrbitalDrop logo" width="96" />
  <h1>ORBITALDROP</h1>
  <p><strong>Deterministic Windows ↔ Android file transfer over Wi-Fi, Hotspot, and browser — zero multicast, zero cloud.</strong></p>

  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-22C55E?style=flat-square" alt="MIT License" /></a>
    <a href="CONTRIBUTING.md"><img src="https://img.shields.io/badge/PRs-welcome-F59E0B?style=flat-square" alt="PRs Welcome" /></a>
    <img src="https://img.shields.io/badge/desktop-Rust%20%2B%20Axum%20%2B%20egui-0EA5E9?style=flat-square" alt="Rust desktop host" />
    <img src="https://img.shields.io/badge/android-Flutter%20%2B%20CameraX-38BDF8?style=flat-square" alt="Flutter Android client" />
    <img src="https://img.shields.io/badge/tests-36%20Rust%20%7C%2012%20Flutter%20passing-22C55E?style=flat-square" alt="Tests passing" />
  </p>

  <p>
    <a href="#live-mission-demos">Live Demos</a> ·
    <a href="#why-orbitaldrop">Why OrbitalDrop</a> ·
    <a href="#screenshots">Screenshots</a> ·
    <a href="#project-layout">Project Layout</a> ·
    <a href="#build--run">Build &amp; Run</a> ·
    <a href="#roadmap--contributions">Roadmap</a> ·
    <a href="docs/ARCHITECTURE.md">Architecture</a>
  </p>
</div>

---

## Live Mission Demos

| `ORBITAL-9` Launch & Fairing Jettison (`Transit`) | `ORBITAL-RX` EDL Separation & Splashdown (`Retrieve`) |
| :---: | :---: |
| <img src="docs/assets/demo-launch.webp" alt="OrbitalDrop live rocket launch animation" width="290" /> | <img src="docs/assets/demo-retrieve.webp" alt="OrbitalDrop live capsule retrieve animation" width="290" /> |
| Stage notes or files inside the open fairing → `LAUNCH 1 PAYLOAD` → ignition, fairing separation, payload deploy, retro-burn return. | Incoming payloads await `DOCK` / `ABORT` (or `Abort All`) → `RETRIEVE` → umbilical jettison, plasma entry, main chute descent, ocean splashdown (`LOCKED`). |

---

## Why OrbitalDrop

Most local file-transfer tools rely on **UDP multicast** (`224.0.0.167` / mDNS) to announce peers on the LAN. On real home Wi-Fi networks, multicast packets regularly get dropped between 2.4 GHz / 5 GHz bands, discarded by AP isolation, swallowed by VPN tunnels, or reclaimed when Android sleeps background sockets.

**OrbitalDrop inverts the topology:**

| Failure Mode | Typical Multicast Tools | OrbitalDrop |
| --- | --- | --- |
| Router drops UDP multicast | Devices vanish on the same Wi-Fi | **Unicast TCP `/24` sweep** on port `54321` |
| Router AP isolation / VPN active | No route between phone and PC | **Built-in Windows Hotspot** direct fallback + **QR / Orbital Cloud** pairing |
| Mobile browser / background kills | Listener stops responding | **Always-listening desktop host** (`0.0.0.0:54321`) + embedded browser PWA |
| Relaunching closed desktop window | Duplicate process / unbound port | **Named mutex + wake event** restores tray host cleanly |
| Interrupted or duplicate uploads | Corrupt files or overwrites | **RAII `.orbitaldrop_*.part` atomic writes** + filename deduplication |
| Unwanted incoming files | Silently saved or confusing modal | **Quarantine inbox** (`auto_accept = false` default) with `DOCK` / `ABORT` / `Abort All` |

---

## Screenshots

### Windows Host (`desktop/` — `408×716` fixed-aspect resizable tray shell)

| Retrieve (`Abort All` + `DOCK` / `ABORT`, `v25.1`) | Transit (staged crate + `LAUNCH`, `v25.1`) | Control (PIN redacted + `⏻` Quit, `v21`) |
| :---: | :---: | :---: |
| <img src="docs/assets/windows-retrieve.png" alt="OrbitalDrop Windows Retrieve tab" width="260" /> | <img src="docs/assets/windows-transit.png" alt="OrbitalDrop Windows Transit tab" width="260" /> | <img src="docs/assets/windows-control.png" alt="OrbitalDrop Windows Control tab" width="260" /> |

### Android Companion (`android/` — Flutter + Kotlin CameraX)

| Retrieve (telemetry ticker + `SYNC DROP`, `v23`) | Transit (telemetry ticker + `LAUNCH`, `v23`) | Control (LAN / rules, `v18.3`) |
| :---: | :---: | :---: |
| <img src="docs/assets/android-retrieve.png" alt="OrbitalDrop Android Retrieve tab" width="250" /> | <img src="docs/assets/android-transit.png" alt="OrbitalDrop Android Transit tab" width="250" /> | <img src="docs/assets/android-control.png" alt="OrbitalDrop Android Control tab" width="250" /> |

### Live Transfer Telemetry & EDL Recovery States

| Live authenticated upload (`256 KB` @ `25.0 MB/s`, `v15`) | Main chute descent (`0` attached umbilicals, `v20`) |
| :---: | :---: |
| <img src="docs/assets/windows-retrieve-live.png" alt="Windows Retrieve live upload telemetry" width="260" /> | <img src="docs/assets/android-retrieve-chute.png" alt="Android Retrieve main parachute descent" width="250" /> |

> Note: `windows-control.png` masks the 6-digit pairing PIN (`••••••`) and no live scannable `qr_token` images are checked into this repository.

---

## Key Features

- **Zero-multicast connectivity stack**
  - **BLE discovery beacon → Wi-Fi TCP handoff** (`desktop/src/ble_beacon.rs` ↔ `BleBeaconScanner.kt`): 16-byte Manufacturer Specific Data (`OD\x01`, IPv4, port, ephemeral nonce, **CRC-16/CCITT**, **zero PIN/tokens broadcast**). Runs via native WinRT `BluetoothLEAdvertisementPublisher` (with a 5s background tray watchdog) on Windows and a bounded `2.6s` burst scan on Android, verifying every hit over direct Wi-Fi TCP `GET /api/health` before surfacing it as `(BLE)`.
  - **Android 17+ Local Network runtime permission** (`ACCESS_LOCAL_NETWORK`): Split cleanly from `BLUETOOTH_SCAN`, prompted once at launch with an inline **`ALLOW LOCAL NETWORK`** fallback CTA if denied.
  - **Fast failover racing** (`sendme_repository.dart`): Priority candidates race concurrently (`120ms` grace for higher-priority paths), and silent BLE discovery races against cancelable `/24` TCP sweep batches so reconnects never stall on dead IPs.
  - Direct **Wi-Fi LAN** (`GET /api/health` TCP sweep across active `/24` subnet).
  - Built-in **Windows Mobile Hotspot** control tile and **Firewall `Block`-rule** / `Public`+`Private` profile diagnostics.
  - Embedded **browser PWA fallback** (`desktop/assets/index.html`) served directly by the desktop host for zero-install devices.
- **Two optical pairing modes**
  - **Orbital Cloud** (`desktop/src/orbital_cloud.rs` ↔ `OrbitalCloudScanActivity.kt`): 64-bit dual polar-ring particle orb encoding host IPv4 + 6-digit PIN + **CRC-12**, decoded via native CameraX with 2-frame lock.
  - **Galaxy QR** (`desktop/src/galaxy_qr.rs` ↔ `mobile_scanner`): Spiral-nebula framed pairing QR on a high-contrast starlight plate (`rqrr`-verified across 6 cosmic palettes).
- **Mission-grade transfer engine (`sendme/1` compatible)**
  - Streaming raw uploads (`POST /api/upload-raw`), outgoing downloads (`GET /api/download/{id}`), staged text/URL notes (`POST /api/text`), and WebSocket state sync (`GET /api/ws`).
  - Automatic RAII cleanup of partial `.orbitaldrop_*.part` files, startup stale-`.part` sweep, path-traversal sanitization, zero-byte handling, and concurrent filename collision safety.
  - Quarantine inbox outside `Downloads`, metadata-only 50-entry `MISSION HISTORY`, direct file `OPEN` (blocking auto-execution of scripts/executables on Windows), and legacy `SendMe` config migration.
- **Unified aerospace visual system**
  - Bundled `Space Grotesk` + `JetBrains Mono` (including weight-`800` `JetBrainsMono-ExtraBold.ttf` for the `ORBITALDROP` wordmark on both platforms).
  - **100% bespoke procedural vector icons** (`desktop/src/orbital_icons.rs`, `android/lib/ui/core/orbital_icons.dart`) — Android `MaterialIcons-Regular.otf` shrunk **99.9%** (`1,645,184` → `1,420 bytes`).
  - Canonical **category-colored payload crates**: `MEDIA` Blue (`#38BDF8`) · `FILE` Red (`#EF4444`) · `FOLDER` Amber (`#F59E0B`) · `TEXT` Green (`#22C55E`) · `PASTE` Purple (`#A855F7`) · `APP` Pink (`#F472B6`).
  - **6 Android staging modes**: `FILE`, `MEDIA`, `FOLDER` (`FastDocumentFile.kt`), `TEXT`, `PASTE` (incl. clipboard screenshots), and `APP` (installed APKs), plus native Android Share Sheet integration.

---

## Project Layout

```text
OrbitalDrop/
├── desktop/            # Windows host (Rust + Axum + Tokio + egui) & embedded web PWA
│   ├── src/            # Server, UI, optical pairing, firewall/hotspot, single-instance guard
│   ├── assets/         # PWA (index.html, sw.js), fonts, icons (.ico / .png / .rgba)
│   └── Cargo.toml
├── android/            # Android companion (Flutter + Kotlin CameraX)
│   ├── lib/            # MVVM app (data, domain, orbital icons/components/painters)
│   ├── android/        # Native CameraX Orbital Cloud decoder & FastDocumentFile
│   └── test/           # Unit & widget tests
├── docs/               # ARCHITECTURE.md, ROBUSTNESS_AUDIT.md, screenshots & demo GIFs
├── CHANGELOG.md        # Engineering history (v0.1 – v24)
├── CONTRIBUTING.md     # Setup, PR guidelines & open missions
└── LICENSE             # MIT License (bundled fonts: SIL OFL 1.1)
```

## Architecture

```mermaid
flowchart LR
  WIN["Windows Host<br/>desktop/ · Rust · egui · Axum<br/>0.0.0.0:54321"]
  AND["Android Companion<br/>android/ · Flutter · CameraX"]
  PWA["Embedded Web PWA<br/>desktop/assets/index.html"]
  DISK[("Downloads/OrbitalDrop<br/>atomic .part -> final")]

  AND <-->|"TCP HTTP/WS + Bearer Token<br/>(Wi-Fi · Hotspot)"| WIN
  PWA <-->|"HTTP/WS"| WIN
  WIN --> DISK
```

For full module layout, HTTP/WS endpoints, single-instance locking, optical CRC-12 layout, and optional developer USB loopback details, see [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). For release history from `v0.1` through `v24`, see [CHANGELOG.md](CHANGELOG.md).

---

## Build & Run

### Prerequisites
- **Windows Host (`desktop/`)**: Rust toolchain (`rustc` / `cargo` 2021 edition) + MSVC Build Tools (`rc.exe` optional for embedding `desktop/assets/orbitaldrop.ico`).
- **Android Client (`android/`)**: Flutter SDK (Dart `^3.13.0`), Android SDK + JDK 17.

### Windows Host

```powershell
cd desktop
cargo test
cargo build --release
.\target\release\sendme.exe
```

### Android Companion

```powershell
cd android
flutter pub get
dart format lib test
flutter analyze
flutter test
flutter build apk --release
```

---

## Verification Receipts (`v25.4`)

| Target | Command / Check | Result |
| --- | --- | --- |
| Windows Rust tests (`v25.4`) | `cd desktop && cargo test` | **36 / 36 passed** (incl. `clear_sent_files_keeps_offered_and_history_intact`, BLE, firewall `Public`+`Private`) |
| Windows release build (`v25.4`) | `cd desktop && cargo build --release` | **0 warnings**, `orbitaldrop.exe` = **`9,188,864` bytes** (OS-thread tray callbacks, `Auto-Clear Completed`, `N STAGED` pill) |
| HQ animated README demos (`v25.1`) | `ffmpeg` `libwebp_anim` (`520×912`, `q=92`) | **`demo-launch.webp`** (`54` frames, **`444 KB`**) & **`demo-retrieve.webp`** (`48` frames, **`576 KB`**) |
| Android static checks (`v25.4`) | `cd android && dart format lib test && flutter analyze` | **0 issues** |
| Android unit/widget tests (`v25.4`) | `cd android && flutter test` | **12 / 12 passed** (incl. `Transit Clear`, `Auto-Clear Completed`, Android 17 `ACCESS_LOCAL_NETWORK` & fast BLE/LAN race) |
| Android release APK (`v25.4`) | `cd android && flutter build apk --release` | **`65.6 MB`** (`68,813,310` bytes, `MaterialIcons-Regular.otf` tree-shaken **99.9%** to `1,420 bytes`) |
| Pure Wi-Fi hardware test (`v25.3`) | Nothing Phone `A059` (Android 17, no USB tunnel) | `ACCESS_LOCAL_NETWORK` auto-resolved via `GrantPermissionsActivity`; cold start connected to `192.168.1.4:54321` in **`1,058 ms`** (`10 ms` TCP, `8 ms` WS) |

---

## Roadmap & Contributions

Contributions are warmly welcome — **OrbitalDrop** is open to engineers, designers, and testers who want to make local-first, zero-cloud file transfer rock solid across every network and platform. See [CONTRIBUTING.md](CONTRIBUTING.md) for setup instructions, PR guidelines, and open missions:

- **BLE + Wi-Fi Direct auto-connect**: Extend the new BLE discovery beacon (`v25`) with automatic Wi-Fi Direct group negotiation when devices are not yet on the same AP.
- **Opt-in encrypted internet relay / signaling**: Cross-network pairing via STUN/WebRTC or Noise/X25519 end-to-end encrypted relay — strictly opt-in so LAN-only transfers remain completely offline.
- **More platforms**: macOS & Linux desktop hosts and an iOS companion client.
- **Hardening backlog**: Dual-stack IPv6 (`socket2`), streaming SHA-256 verification, `Range` resumable transfers, Android foreground `dataSync` service + wake lock, `x-file-mtime` restoration, Windows `\\?\` long paths, and CJK/Unicode fallback fonts — see [docs/ROBUSTNESS_AUDIT.md](docs/ROBUSTNESS_AUDIT.md).

## Security Scope

OrbitalDrop is built for **trusted local networks** (HTTP + Bearer tokens + 6-digit pairing PIN / QR secret; no public-CA TLS so raw LAN-IP and browser PWA access work without certificate warnings). Do not expose TCP port `54321` directly to the public internet.

## License

Licensed under the [MIT License](LICENSE). Bundled fonts (`JetBrains Mono`, `Space Grotesk`) are distributed under the **SIL Open Font License 1.1**.
