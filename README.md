<div align="center">
  <img src="docs/assets/orbitaldrop-logo.png" alt="OrbitalDrop logo" width="96" />
  <h1>ORBITALDROP</h1>
  <p><strong>Deterministic Windows ↔ Android file transfer over Wi-Fi, Hotspot, and USB ADB — built to replace flaky UDP multicast discovery.</strong></p>

  <p>
    <img src="https://img.shields.io/badge/host-Rust%20%2B%20Axum%20%2B%20egui-0EA5E9?style=flat-square" alt="Rust host" />
    <img src="https://img.shields.io/badge/client-Flutter%20%2B%20CameraX-38BDF8?style=flat-square" alt="Flutter client" />
    <img src="https://img.shields.io/badge/discovery-Zero--Multicast%20TCP-22C55E?style=flat-square" alt="Zero-multicast TCP" />
    <img src="https://img.shields.io/badge/tests-31%20Rust%20%7C%209%20Flutter%20passing-22C55E?style=flat-square" alt="Tests passing" />
  </p>

  <p>
    <a href="#screenshots">Screenshots</a> ·
    <a href="#why-orbitaldrop">Why OrbitalDrop</a> ·
    <a href="#architecture">Architecture</a> ·
    <a href="#build--run">Build &amp; Run</a> ·
    <a href="docs/ARCHITECTURE.md">Deep Dive</a> ·
    <a href="docs/ROBUSTNESS_AUDIT.md">Robustness Audit</a> ·
    <a href="CHANGELOG.md">Changelog</a>
  </p>
</div>

---

## Why OrbitalDrop

Most local file-transfer tools rely on **UDP multicast** (`224.0.0.167` / mDNS) to announce peers on the LAN. On real home Wi-Fi networks, multicast packets regularly get dropped between 2.4 GHz / 5 GHz bands, discarded by AP isolation, swallowed by VPN tunnels, or reclaimed when Android sleeps background sockets.

**OrbitalDrop inverts the topology:**

| Failure Mode | Typical Multicast Tools | OrbitalDrop |
| --- | --- | --- |
| Router drops UDP multicast | Devices vanish on the same Wi-Fi | **Unicast TCP `/24` sweep** on port `54321` |
| Router AP isolation / VPN active | No route between phone and PC | **USB ADB bridge** (`127.0.0.1:54321`) + **Windows Hotspot** fallback |
| Mobile browser / background kills | Listener stops responding | **Always-listening Windows host** (`0.0.0.0:54321`) + embedded PWA |
| Relaunching closed desktop window | Duplicate process / unbound port | **Named mutex + wake event** restores tray host cleanly |
| Interrupted or duplicate uploads | Corrupt files or overwrites | **RAII `.orbitaldrop_*.part` atomic writes** + filename deduplication |
| Unwanted incoming files | Silently saved or confusing modal | **Quarantine inbox** (`auto_accept = false` default) with `OK` / `DROP` |

---

## Screenshots

### Windows Host (`408×716` fixed-aspect resizable tray shell, `v23` / `v21` Control)

| Retrieve (`Drop All` + `RETRIEVE 3`) | Transit (staged `TEXT`/`PASTE` + `LAUNCH`) | Control (PIN redacted + `⏻` Quit, `v21`) |
| :---: | :---: | :---: |
| <img src="docs/assets/windows-retrieve.png" alt="OrbitalDrop Windows Retrieve tab" width="260" /> | <img src="docs/assets/windows-transit.png" alt="OrbitalDrop Windows Transit tab" width="260" /> | <img src="docs/assets/windows-control.png" alt="OrbitalDrop Windows Control tab" width="260" /> |

### Android Companion (`Flutter` + `CameraX`, `v23` / `v18.3` Control)

| Retrieve (telemetry ticker + `SYNC DROP`) | Transit (telemetry ticker + `LAUNCH`) | Control (LAN / QR / rules, `v18.3`) |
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
  - Direct **Wi-Fi LAN** (`GET /api/health` TCP sweep across active `/24` subnet).
  - Automatic **USB ADB reverse bridge** (`adb reverse tcp:54321 tcp:54321`) for full-speed transfers even when Wi-Fi is isolated or disconnected.
  - Built-in **Windows Mobile Hotspot** control tile and **Firewall `Block`-rule** diagnostics.
  - Embedded **browser PWA fallback** (`assets/index.html`) served directly by the Windows host for zero-install devices.
- **Two optical pairing modes**
  - **Orbital Cloud** (`src/orbital_cloud.rs` ↔ `OrbitalCloudScanActivity.kt`): 64-bit dual polar-ring particle orb encoding host IPv4 + 6-digit PIN + **CRC-12**, decoded via native CameraX with 2-frame lock.
  - **Galaxy QR** (`src/galaxy_qr.rs` ↔ `mobile_scanner`): Spiral-nebula framed pairing QR on a high-contrast starlight plate (`rqrr`-verified across 6 cosmic palettes).
- **Mission-grade transfer engine (`sendme/1` compatible)**
  - Streaming raw uploads (`POST /api/upload-raw`), outgoing downloads (`GET /api/download/{id}`), live text/URL notes (`POST /api/text`), and WebSocket state sync (`GET /api/ws`).
  - Automatic RAII cleanup of partial `.orbitaldrop_*.part` files, startup stale-`.part` sweep, path-traversal sanitization, zero-byte handling, and concurrent filename collision safety.
  - Legacy `SendMe` config/download migration with atomic `config.json` + `.bak` recovery.
- **Unified aerospace visual system**
  - Bundled `Space Grotesk` + `JetBrains Mono` (including genuine weight-`800` **`JetBrainsMono-ExtraBold.ttf`** for the `ORBITALDROP` wordmark on both platforms).
  - **100% bespoke procedural vector icons** (`src/orbital_icons.rs`, `orbital_icons.dart`) — Android `MaterialIcons-Regular.otf` shrunk **99.9%** (`1,645,184` → `1,420 bytes`), Windows dead icon font removed (`-1.30 MB` binary size reduction in v18).
  - Canonical **category-colored payload crates** across tiles, queue rows, rocket fairing stacks, and deployed pods:
    - `MEDIA` Blue (`#38BDF8`) · `FILE` Red (`#EF4444`) · `FOLDER` Amber (`#F59E0B`) · `TEXT` Green (`#22C55E`) · `PASTE` Purple (`#A855F7`) · `APP` Pink (`#F472B6`).
  - Distinct pairing glyphs: Windows renders a **QR matrix** (display host); Android renders a **laser reticle** (scanner client).
  - `6.8s` `ORBITAL-9` rocket launch/fairing jettison/retro-burn and `5.8s` `ORBITAL-RX` EDL umbilical separation/gravity fall/chute descent synced to 4-stage mission sequencers (`STAGED`/`ORBIT`/`DEPLOY`/`RTN` and `ARMED`/`ENTRY`/`CHUTE`/`BAY`).
- **6 Android staging modes**: `FILE`, `MEDIA`, `FOLDER` (via `FastDocumentFile.kt`), `TEXT`, `PASTE` (including clipboard screenshots), and `APP` (installed APKs), plus native Android Share Sheet integration (`ACTION_SEND` / `ACTION_SEND_MULTIPLE`).

---

## Architecture

```mermaid
flowchart LR
  WIN["Windows Host<br/>Rust · egui · Axum<br/>0.0.0.0:54321"]
  AND["Android Companion<br/>Flutter · Kotlin CameraX"]
  PWA["Embedded Web PWA<br/>assets/index.html"]
  DISK[("Downloads/OrbitalDrop<br/>atomic .part -> final")]

  AND <-->|"TCP HTTP/WS + Bearer Token<br/>(Wi-Fi · Hotspot · USB ADB)"| WIN
  PWA <-->|"HTTP/WS"| WIN
  WIN --> DISK
```

For full module layout, HTTP/WS endpoints, single-instance locking, optical CRC-12 layout, and state-machine timings, see [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). For release history from `v0.1` through `v23`, see [CHANGELOG.md](CHANGELOG.md).

---

## Build & Run

### Prerequisites
- **Windows Host**: Rust toolchain (`rustc` / `cargo` 2021 edition) + MSVC Build Tools (`rc.exe` optional for embedding `assets/orbitaldrop.ico`).
- **Android Client**: Flutter SDK (Dart `^3.13.0`), Android SDK + JDK 17, `adb` for USB deployment/bridging.

### Windows Host (Rust)

```powershell
cargo test
cargo build --release
.\target\release\sendme.exe
```

### Android Companion (Flutter)

```powershell
cd android_app
flutter pub get
dart format lib test
flutter analyze
flutter test
flutter build apk --release

# Install over USB debugging and enable direct loopback bridge
adb install -r build\app\outputs\flutter-apk\app-release.apk
adb reverse tcp:54321 tcp:54321
```

---

## Verification Receipts (`v23`)

| Target | Command / Check | Result |
| --- | --- | --- |
| Windows Rust tests | `cargo test` | **31 / 31 passed** (incl. staged text / `reject_all_pending`, legacy `.pending\` migration, bogus empty dir cleanup, metadata-only archive, PIN rate limit `429`, `64 KB` JSON cap `413`, `ct_eq`, dotfile preservation, `x-file-mtime`, CRC-12, 48/48 Galaxy QR decodes via `rqrr`, firewall block rules, `.part` cleanup, config migration) |
| Windows release build | `cargo build --release` | **0 warnings**, `orbitaldrop.exe` = **`9,103,872` bytes** |
| Android static checks | `dart format lib test && flutter analyze` | **0 issues** |
| Android unit/widget tests | `flutter test` | **9 / 9 passed** (incl. `Drop All` → `Clear` transition, `autoReceive == false`, `5.8s` descent → parked `BAY`, History persistence, `.bak`/`.tmp` deletion) |
| Android release APK | `flutter build apk --release` | **`65.6 MB`**, `MaterialIcons-Regular.otf` tree-shaken **99.9%** (`1,420 bytes`) |
| Live upload probe (`v15`) | Unauth + auth `256 KB` HTTP upload | Unauth rejected (`Unauthorized`); auth returned `HTTP 200`, auto-switched to `Retrieve`, `25.0 MB/s`, `ETA: 00:00` |

---

## Known Limitations & Security Scope

- **Trusted LAN / USB threat model**: Traffic uses HTTP + Bearer tokens + 6-digit pairing PIN / QR secret (no public-CA TLS, to keep zero-install browser PWA and raw LAN-IP access working without certificate warnings). Do not expose TCP port `54321` to the public internet.
- **Physical optical test pending**: **Orbital Cloud** decoding passes algorithmic round-trip and CRC-12 tests across palettes and rotation offsets, but real-world phone-to-laptop camera lock-on across glare/distance has not yet been field-tested.
- **Android release keystore pending**: `android/app/build.gradle.kts` supports opt-in `android/key.properties` signing; create a private release keystore before distributing public APKs.
- **Open backlog items**: Dual-stack IPv6 (`socket2`), streaming SHA-256 verification on upload/download, Android foreground `dataSync` service + wake lock, `Range` resume, applying `x-file-mtime` on disk, Windows `\\?\` long paths, and CJK/Unicode fallback font in egui — see [docs/ROBUSTNESS_AUDIT.md](docs/ROBUSTNESS_AUDIT.md).
- **Mid-flight rocket capture pending**: Unit/logic timing (`6.8s`) is implemented and inspected on pad; mid-flight fairing-drift/payload-dissolve frames have not been screen-recorded yet.
- **License**: Choose and add a `LICENSE` file (e.g., `MIT` or `Apache-2.0`) before accepting external contributions. Bundled fonts (`JetBrains Mono`, `Space Grotesk`) use the **SIL Open Font License 1.1**.
