# OrbitalDrop Architecture

OrbitalDrop reverses the typical LAN file-transfer discovery model: instead of relying on fragile UDP multicast broadcasts across sleeping mobile radios and consumer Wi-Fi routers, the **Windows desktop app runs as an always-listening host** (`0.0.0.0:54321`) and **every client connects deterministically over TCP** via Wi-Fi LAN or Windows Mobile Hotspot (plus an optional `adb reverse` loopback tunnel for developers debugging over USB).

```mermaid
flowchart LR
  subgraph WIN["Windows Host (Rust + egui + Axum)"]
    direction TB
    UI["egui Mission Shell<br/>(408x716, JetBrains Mono)"]
    ICON["Bespoke Vector Icons<br/>(desktop/src/orbital_icons.rs)"]
    CLOUD["Optical Pairing Engine<br/>(orbital_cloud.rs + galaxy_qr.rs)"]
    SI["Single-Instance Lock<br/>(Mutex + Wake Event)"]
    NET["Axum HTTP/WS Server<br/>(0.0.0.0:54321)"]
    SYS["Firewall / Hotspot /<br/>Dev Loopback Bridge"]
    DISK[("Downloads/OrbitalDrop<br/>(atomic .part -> final)")]
  end

  subgraph AND["Android Client (Flutter + Kotlin CameraX)"]
    direction TB
    VM["SendMeViewModel<br/>(6.8s launch / 5.8s EDL timers)"]
    AUI["Orbital UI & Painters<br/>(orbital_painters.dart)"]
    CAM["OrbitalCloudScanActivity.kt<br/>(CameraX 2-ring CRC-12)"]
    QR["Galaxy QR Scanner<br/>(mobile_scanner)"]
    SAFE["MediaStore +<br/>FastDocumentFile.kt"]
  end

  subgraph WEB["Zero-Install Fallback"]
    PWA["Embedded PWA<br/>(desktop/assets/index.html, sw.js)"]
  end

  UI --> ICON
  UI --> CLOUD
  UI --> NET
  SI --> UI
  SYS --> NET
  NET --> DISK
  AUI --> VM
  VM <-->|"HTTP + WebSocket<br/>(Bearer token)"| NET
  CAM -.->|"Optical 64-bit orb"| CLOUD
  QR -.->|"Fallback pairing QR"| CLOUD
  SAFE --> VM
  PWA <-->|"HTTP + WebSocket"| NET
```

## 1. Repository Layout

| Path | Responsibility |
| --- | --- |
| `desktop/src/main.rs` | Single-instance guard, Tokio runtime thread, frameless `eframe` window (`408×716`) |
| `desktop/src/server.rs` | Axum router, streaming raw upload/download, atomic `.part` writes, WebSocket event bus, embedded PWA |
| `desktop/src/state.rs` | Shared `AppState`, quarantine inbox (`auto_accept`), transfer telemetry, outgoing payload queue, mission log |
| `desktop/src/config.rs` | Atomic `config.json` + `.bak` recovery, legacy `SendMe` → `OrbitalDrop` config/folder migration |
| `desktop/src/single_instance.rs` | Windows named mutex (`Local\KSMxTech_OrbitalDrop_SingleInstance`) + wake event to restore tray window |
| `desktop/src/firewall.rs` | Inbound/outbound TCP `54321` status inspection (including Windows Firewall `Block`-rule detection) |
| `desktop/src/hotspot.rs` | Windows Mobile Hotspot orchestration fallback when LAN AP isolation blocks peer-to-peer Wi-Fi |
| `desktop/src/ble_beacon.rs` | Native WinRT 16-byte BLE discovery beacon (`OD\x01`, IPv4, port, nonce, **CRC-16/CCITT**, zero secrets) |
| `desktop/src/orbital_cloud.rs` | 64-bit polar particle-cloud encoder/decoder with **CRC-12** verification across 6 cosmic palettes |
| `desktop/src/galaxy_qr.rs` | High-contrast starlight-plate QR generator with 6 spiral-nebula themes (verified with `rqrr`) |
| `desktop/src/orbital_icons.rs` | Convex-safe procedural vector icon renderer (zero external icon fonts) |
| `desktop/src/ui.rs` | Full Windows `Retrieve`, `Transit`, `Control`, and `Orbital Cloud / QR` UI & animations |
| `desktop/assets/` | Embedded PWA (`index.html`, `manifest.json`, `sw.js`), tray/app icons (`.ico`, `.png`, `.rgba`), fonts |
| `android/lib/` | Flutter MVVM app (`data/`, `domain/`, `ui/core/`, `ui/features/home/`) |
| `android/android/.../OrbitalCloudScanActivity.kt` | Native CameraX analyzer decoding 32-star dual polar rings with 2-frame CRC-12 lock |
| `android/android/.../BleBeaconScanner.kt` | Bounded `2.6s` BLE manufacturer-data burst scanner verifying CRC-16 frames for Wi-Fi TCP handoff |
| `android/android/.../FastDocumentFile.kt` | High-throughput SAF folder/document helper for batch Android uploads |
| `android/test/` | Widget tests for pairing, layout, mission controls, and theme invariants |

## 2. Deterministic Connectivity & Discovery

1. **Always-on host binding** — `bind_with_retry(port, 8, 250)` binds `0.0.0.0:54321` with short retries so relaunches after close/restart do not fail transiently on `AddrInUse`.
2. **BLE discovery beacon → Wi-Fi TCP handoff** — Windows advertises a 16-byte Manufacturer Specific Data beacon (`0xFFFF`, `OD\x01`, flags, IPv4, port, 4-byte ephemeral nonce, CRC-16/CCITT — **no PIN or token**). Android runs a `2.6s` filtered burst scan in parallel with the `/24` sweep and verifies every beacon via direct Wi-Fi TCP `GET /api/health` before surfacing it as `(BLE)`.
3. **Unicast TCP subnet sweep** — When Wi-Fi is used without a QR scan, the Android client sweeps the active `/24` subnet directly over TCP `54321` (bypassing dropped UDP multicast `224.0.0.167` packets).
4. **Windows Hotspot fallback** — Built-in control tile to spin up a direct PC hotspot when router AP isolation separates wireless clients.
5. **Optional developer USB loopback** — When debugging an Android device over USB, Windows can auto-configure `adb reverse tcp:54321 tcp:54321`, exposing the host at `127.0.0.1:54321` on that device. End users do not need USB debugging enabled.

## 3. HTTP & WebSocket API (`sendme/1` compatible)

| Method & Route | Auth | Purpose |
| --- | --- | --- |
| `GET /` · `/manifest.json` · `/sw.js` · `/icon.svg` | Public | Embedded browser PWA fallback |
| `GET /api/health` | Public | Host reachability probe (used by TCP subnet sweep & reconnect logic) |
| `POST /api/pair` | PIN or `qr_token` | Exchanges 6-digit PIN or QR secret for a persistent bearer token |
| `GET /api/state` | Bearer | Current inbox, outgoing queue, server metadata, device name |
| `POST /api/text` | Bearer | Delivers notes/URLs directly into the Orbital Inbox |
| `POST /api/upload-raw` | Bearer | Streams raw file bytes directly to disk via `.orbitaldrop_*.part` atomic rename |
| `GET /api/download/{id}` | Bearer | Streams staged outgoing payload with `Content-Length` & RFC-encoded filename |
| `GET /api/ws` | Bearer | Real-time state & progress push (triggers auto-switch to `Retrieve`) |

### Transfer Safety Invariants
- **RAII `.part` cleanup** — Interrupted or truncated uploads delete partial `.orbitaldrop_*.part` files automatically; stale `.part` files are also purged on server startup.
- **Filename sanitization & deduplication** — Strips traversal sequences, normalizes Unicode, and generates unique destination paths so concurrent uploads of identical filenames never overwrite each other.
- **Quarantine inbox (`auto_accept = false`)** — Incoming payloads wait for explicit `OK` / `DROP` confirmation unless Auto-Accept is enabled in `Control`.
- **Single-instance restore** — Re-launching the Start Menu shortcut signals the running instance's wake event and restores the existing tray window instead of spawning a second unbound process.

## 4. Optical Pairing Protocols

- **Orbital Cloud (`desktop/src/orbital_cloud.rs` ↔ `OrbitalCloudScanActivity.kt`)**:
  - Packs the host IPv4 address + 6-digit pairing PIN + **CRC-12** into 64 bits across two polar rings (`RING_A_FRAC = 0.49`, `RING_B_FRAC = 0.67`).
  - CameraX requires **2 consecutive CRC-12-valid matching frames** before locking and handing `(ip, pin)` to Flutter.
  - Unit tests verify flipping **any single bit across all 64 bits** is rejected, and decoding succeeds across all 6 cosmic palettes and rotations.
- **Galaxy QR (`desktop/src/galaxy_qr.rs` ↔ `mobile_scanner`)**:
  - Encodes the pairing URL on a high-contrast starlight plate framed inside procedurally generated spiral-nebula arms, verified offline using the `rqrr` QR decoder across 6 palettes and multiple resolutions (`384px`, `512px`).

## 5. Mission Visualization & Category Mapping

- **Canonical payload colors** shared across tiles, queue rows, rocket fairing crates, and rising deployed pods:
  - `MEDIA` (images/videos) → Blue (`#38BDF8`)
  - `FILE` (documents/generic) → Red (`#EF4444`)
  - `FOLDER` (directories/archives) → Amber (`#F59E0B`)
  - `TEXT` (notes/code/links) → Green (`#22C55E`)
  - `PASTE` (clipboard/audio) → Purple (`#A855F7`)
  - `APP` (Android APKs) → Pink (`#F472B6`)
- **Transit (`ORBITAL-9`, `6.8s` timeline)**: `0.00–0.16` fairing close & ignition → `0.16–0.50` ascent & MECO → `0.50–0.76` tangent-ogive clamshell fairing jettison (drift/fade left & right) & payload pod release into target ring → `0.76–1.00` cyan retro-burn RTN & landing.
- **Retrieve (`ORBITAL-RX`, `5.8s` EDL timeline)**: sky-standby capsule suspended on twin S/C-band TDRSS umbilicals → pyrotechnic spark separation, cables whip outward and fall under gravity (`sep²`) → main parachute canopy inflation & descent → touchdown on `LZ-01`.
- **Distinct pairing glyphs**: Windows renders `QrDisplay` (3-finder mini matrix) because it *displays* pairing codes; Android renders `scanner` (4-corner reticle with laser bar) because it *scans* them.

## 6. Security Scope & Threat Model

OrbitalDrop is engineered for **trusted local networks** (LAN HTTP + bearer-token authentication + 6-digit pairing PIN / QR secret). Traffic is **not** wrapped in public-CA TLS because self-signed certificates break frictionless PWA/local-IP access without manual trust installation. Do not expose TCP port `54321` to the public internet.
