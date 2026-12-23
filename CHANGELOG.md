# Changelog

All notable engineering milestones for **OrbitalDrop** (originally prototyped as `SendMe`), ordered chronologically from initial LAN discovery root-cause analysis through the current release. Every entry records what changed, bugs caught during testing, and verified test outcomes.

## v25.4 — System Tray `SW_HIDE` Fix, Unified `Auto-Clear Completed` & `Transit` `Clear` Parity (2026-12-23)

### Fixed
- **Windows system tray `Open OrbitalDrop` deadlock (`desktop/src/ui.rs`, `desktop/src/single_instance.rs`)**:
  - Diagnosed why clicking `Open OrbitalDrop` (and every other tray item) did nothing while hidden with `SW_HIDE`, whereas launching from Start Menu restored immediately: in `winit-0.30.13`, `window.request_redraw()` only calls `RedrawWindow(..., RDW_INTERNALPAINT)`, and Windows stops delivering `WM_PAINT` to hidden windows — starving `eframe`'s `App::update()` where `process_tray_events()` was polled. Start Menu worked only because `wake_existing_instance()` called `bring_hwnd_to_front()` directly from the second process.
  - Registered OS-thread callbacks via `TrayIconEvent::set_event_handler` and `MenuEvent::set_event_handler` (independent of `WM_PAINT`): left-click / `Open` restore and focus immediately, `Open Drop Bay Folder` opens Explorer directly, `Copy Pair Link` writes Win32 `CF_UNICODETEXT` clipboard directly, and `Quit` sets shared `quitting` atomic flag + calls `ShowWindow(SW_SHOWNA)` + `PostMessageW(WM_CLOSE)` so `eframe` exits cleanly even while hidden. Also reinforced `start_wake_listener` to call `show_hwnd_from_tray` + `bring_hwnd_to_front` directly.
- **Android `TRANSIT` stuck `LAUNCHED` rows & missing `Clear` (`sendme_view_model.dart`, `sendme_home_screen.dart`)**:
  - Replaced `clearSelection()`-only header button with `canClearTransit` / `clearTransit()`, keeping **`Clear`** visible whenever staged *or* completed/failed upload rows remain (never cancelling in-flight uploads).
  - Removed decorative animation-timer gates (`!isLaunchPulsing`, `!isDescentPulsing`) from tab-switch auto-clearing so switching tabs during the 6.8s/5.8s return pulse still clears completed rows cleanly when `Auto-Clear Completed` is enabled (failed rows stay visible with `RETRY` + `Clear`).
- **Windows ↔ Android `Transit` / `Control` parity (`desktop/src/config.rs`, `desktop/src/state.rs`, `desktop/src/ui.rs`, `sendme_models.dart`, `sendme_repository.dart`, `sendme_view_model.dart`, `sendme_home_screen.dart`)**:
  - Added **`Auto-Clear Completed`** (`auto_clear_done`, default `true`) toggle to `Control` on both Windows (`UPLINK & MESH`) and Android (`Mission Rules`). When ON, completed `LAUNCHED` / `SAVED` rows clear automatically on tab switch (keeping `Mission History` intact); when OFF, they persist until `Clear` is tapped.
  - Windows `Transit` now displays completed `sent_files` (`LAUNCHED`, green check), adds the matching **`N STAGED`** pill in `PAYLOAD STAGING`, and wires `Clear` to clear both `staged_files` and `sent_files` (never cancelling `offered_files`).
  - Aligned Android live-upload `orbitalStageFromProgress()` thresholds (`0.68 / 0.86` → **`0.16 / 0.50 / 0.76`**) to match Windows and the pulse timer.

### Verified
- Rust (`v25.4`): `cd desktop && cargo test` (**36/36 passed**, incl. new `clear_sent_files_keeps_offered_and_history_intact`), `cargo build --release` (**0 warnings**, `orbitaldrop.exe` = **`9,188,864` bytes**, deployed live as `PID 2004`).
- Android (`v25.4`): `dart format` + `flutter analyze` (**0 issues**), `flutter test --reporter expanded` (**12/12 passed**, incl. new `Transit Clear` + `Auto-Clear Completed` widget regression test), `flutter build apk --release` (**`68,813,310` bytes / `65.6 MB`**, `MaterialIcons-Regular.otf` tree-shaken **99.9%** to `1,420 bytes`), installed via `adb install -r` on `00160353N000148`.
- Live visual & wake checks: Inspected Windows `Transit` (`570×999`, crisp `0 STAGED` pill + `History` icon), `Retrieve` (`1 LIVE`), Android `CONTROL` (`Auto-Clear Completed` fits cleanly with zero scroll), and verified `AFTER_HIDE_VISIBLE=False` → `AFTER_WAKE_EVENT_VISIBLE=True` via OS wake event.

---

## v25.3 — Android 17 `ACCESS_LOCAL_NETWORK` Split Prompt & Fast BLE/LAN Failover Race (2026-12-23)

### Fixed
- **Android 17 (API 37) `ACCESS_LOCAL_NETWORK` silently blocking Wi-Fi TCP (`BleBeaconScanner.kt`, `MainActivity.kt`, `platform_bridge.dart`, `sendme_view_model.dart`, `sendme_home_screen.dart`)**:
  - Empirical A/B testing on Nothing Phone `A059` (Android 17, `ro.build.version.sdk=37`) proved that declaring `ACCESS_LOCAL_NETWORK` starts it `granted=false` and silently drops app UID LAN SYNs (`192.168.1.4:54321` → `latencyMs=1203 err=110 ETIMEDOUT`) while Chrome and `toybox nc` connect immediately. Because `v25.2` bundled `ACCESS_LOCAL_NETWORK` inside `BleBeaconScanner.requiredPermissions()` while `hasScanPermission()` checked only `BLUETOOTH_SCAN`, users with BLE already granted were never prompted.
  - Split `ACCESS_LOCAL_NETWORK` cleanly from BLE scan permissions (`hasLocalNetworkPermission`, `requestLocalNetworkPermission` with request code `4107` and `<350ms` immediate-denial Settings fallback only on explicit tap).
  - `SendMeViewModel.init()` now checks and prompts once before discovery/reconnect, re-checks on `AppLifecycleState.resumed`, and replaces misleading `"router AP Isolation"` copy with an actionable **`ALLOW LOCAL NETWORK`** / **`ALLOW`** button when denied.
- **Slow `connectOrRecover()` blocking on dead IPs & full `/24` sweep (`sendme_api_service.dart`, `sendme_repository.dart`)**:
  - Replaced `Future.wait` across `fastTargets` with `_raceFastCandidates()` (completes immediately on index `0` or once higher-priority candidates fail; `120ms` grace timer if a lower-priority candidate hits first).
  - Replaced `Future.wait([bleFuture, lanFuture])` with `_raceBleAndLanSweep()` + `discoverLanHosts(shouldCancel:)`, returning immediately when either BLE or `/24` sweep verifies `/api/state` and canceling remaining sweep batches.

### Verified
- Android static & unit checks: `dart format lib test` (0 errors), `flutter analyze` (**0 issues**), `flutter test` (**11/11 passed**, adding Android 17 permission-denied UI/recovery test and fast candidate/BLE-cancellation race test).
- Android release APK: `flutter build apk --release` (**`68,813,310` bytes / `65.6 MB`**, `MaterialIcons-Regular.otf` tree-shaken **99.9%** to `1,420 bytes`).
- Real hardware (`Nothing A059`, `00160353N000148`, Android 17, `adb reverse --remove-all` looped):
  - After `pm revoke ACCESS_LOCAL_NETWORK` with `BLUETOOTH_SCAN` already `granted=true`, launching `v25.3` automatically invoked `GrantPermissionsActivity` (`09:56:31.722` → `09:56:31.953`, auto-resolved to `granted=true, flags=[USER_SET]`, ticker showed **`Local Network access granted`**).
  - Pure Wi-Fi cold start connected to `192.168.1.4:54321` in **`1,058 ms`** (`TcpMetricsLogger`: `latencyMs=10 err=0` for `/api/state`, `latencyMs=8 err=0` for WS, `127.0.0.1` `err=111 ECONNREFUSED` in `1 ms` confirming zero USB tunnel), matching **`● LINK NOMINAL • 192.168.1.4:54321`**.
  - Live BLE scan count (`dumpsys bluetooth_manager`): `0 / 326` matching `0xFFFF` results for `com.ksmxtech.sendme.sendme_android`.
- Desktop host unchanged from `v25.2` (`cargo test` **35/35**, `orbitaldrop.exe` `9,178,624` bytes live on `0.0.0.0:54321`).

---

## v25.2 — USB→Wi-Fi Failover, Silent BLE Auto-Reconnect & Firewall Profile Audit (2026-12-23)

### Fixed
- **Auto-reconnect bypassed BLE beacons (`android/lib/data/repositories/sendme_repository.dart`)**: `connectOrRecover()` previously called `api.discoverLanHosts()` directly, never listening to Windows' live BLE beacon when USB was unplugged or PC DHCP IP changed (`192.168.1.5` → `192.168.1.4`). It now runs `platform.scanBleBeacons(silent: true)` in parallel with the `/24` TCP sweep and probes beacon IPs first (`1600ms` timeout).
- **Aggressive `/24` Wi-Fi sweep (`android/lib/data/services/sendme_api_service.dart`)**: Reduced batch concurrency (`48` → `24`) and increased TCP connect timeout (`420ms` → `900ms`) so congested 2.4 GHz Wi-Fi links (measured `106–176ms` idle ICMP RTT) do not drop or time out legitimate host probes.
- **Android 17+ `ACCESS_LOCAL_NETWORK` & silent reconnect (`BleBeaconScanner.kt`, `MainActivity.kt`, `platform_bridge.dart`)**: Background auto-reconnect never pops permission dialogs (`silent: true`); explicit `SCAN LAN` requests `ACCESS_LOCAL_NETWORK` alongside `BLUETOOTH_SCAN` on API 37+.
- **Background BLE beacon watchdog & stale Hotspot cleanup (`desktop/src/ui.rs`, `desktop/src/config.rs`)**: Added a 5s background watchdog thread refreshing `ble_beacon.sync()` even when the desktop window is hidden in the system tray (`SW_HIDE`), and automatically clears stale `preferred_ip: "192.168.137.1"` when the Hotspot adapter is absent.
- **Firewall `Profiles:` coverage check (`desktop/src/firewall.rs`)**: `evaluate_firewall_output()` now requires *both* `Public` and `Private` Allow coverage (or `Any`), so a `Public`-only rule flags `Missing` and prompts `profile=any` repair instead of silently failing when Wi-Fi switches category.
- **Honest offline Android header (`sendme_home_screen.dart`)**: Displays the saved `preferredLanIp` and `LUNA-PAD • LAN` when offline after unplugging USB instead of misleading `127.0.0.1:54321` / `LUNA-PAD • USB`.

---

## v25.1 — Pixel-Locked 3-Tier Alignment & Refreshed HQ WebP Demos (2026-12-22)

### Fixed
- **Unified right-column alignment & footer clearance (`desktop/src/ui.rs`)**:
  - Fixed `strip_h` (`22.0` → actual `24.0`), `Transit` bottom-control budget (`86/114` → `102/132`), and added strict `set_min_size`/`set_max_size` bounds + `4px` footer margin so `LAUNCH` and `STAGED…RTN` never push down onto the footer divider.
  - Moved `Retrieve`'s primary CTA (`SYNC DROP` / `RETRIEVE N PAYLOADS` / `OPEN DROP BAY`) outside `ORBITAL INBOX` directly below `ARMED…BAY` — matching `Transit` 1:1 with identical left/right edges, `7px` gaps, and bottom edges flush with the left radar bay.
  - Passed explicit `strip_w` into `render_stage_strip_synced` (absorbing remainder width in the 4th pill for `0.0px` right-edge drift) and harmonized corner radii (`12px` bays/cards, `6px` sequencer pills, `10px` CTAs).
- Re-recorded both `520×912` animated WebP demos (`demo-launch.webp`, `demo-retrieve.webp`) and refreshed `windows-transit.png` / `windows-retrieve.png` from the fixed build.

---

## v25 — Native BLE Discovery Beacon → Wi-Fi Handoff, `DOCK` / `ABORT` & HQ Animated WebP Demos (2026-12-22)

### Added
- **Windows native BLE discovery beacon (`desktop/src/ble_beacon.rs`, `desktop/Cargo.toml`, `desktop/src/config.rs`, `desktop/src/ui.rs`)**:
  - Uses cached `windows = "0.58"` WinRT `BluetoothLEAdvertisementPublisher` (zero extra crates, zero background PowerShell processes, `+47 KB` release binary delta).
  - Compact **16-byte Manufacturer Specific Data** (`0xFFFF`, magic `OD\x01`, flags, host IPv4, TCP port, 4-byte ephemeral nonce, **CRC-16/CCITT**). **Zero PINs, QR tokens, or bearer secrets** are ever broadcast.
  - Inline clickable **`BLE ON` / `BLE OFF` / `BLE N/A`** chip in `TRANSPORT & SECURITY` header (`ble_beacon_enabled`, default `true`, zero extra vertical height). Verified **`BLE ON`** live on Intel Wireless Bluetooth (`PERIPH=True OFFLOAD=True EXT=True`).
- **Android BLE burst scanner → Wi-Fi TCP handoff (`BleBeaconScanner.kt`, `MainActivity.kt`, `AndroidManifest.xml`, `platform_bridge.dart`, `sendme_models.dart`, `sendme_repository.dart`, `sendme_view_model.dart`)**:
  - Added `BLUETOOTH_SCAN` (`usesPermissionFlags="neverForLocation"`), legacy SDK ≤ 30 fallbacks, and `hardware.bluetooth_le` (`required="false"`).
  - Runs a bounded `2.6s` filtered BLE burst in parallel with the `/24` TCP sweep, verifies every beacon `(ip, port)` via direct Wi-Fi TCP `GET /api/health`, and ranks verified hosts first with `(BLE)` label. Silently falls back if BT is off or denied.

### Changed
- **Eliminated `DROP` label collision (`desktop/src/ui.rs`, `desktop/src/state.rs`, `sendme_home_screen.dart`, `sendme_view_model.dart`, `widget_test.dart`)**:
  - Renamed `OK` / `DROP` → **`DOCK`** / **`ABORT`** (`action_w = 88.0`), `Drop All` → **`Abort All`**, `Hold OK/DROP` → **`Hold DOCK/ABORT`**, and Android offered row `SAVE` → **`DOCK`**.
- **Upgraded README animations from 320px GIF → sharp `520×912` 24-bit animated WebP (`ffmpeg` `libwebp_anim`, `q=92`)**:
  - `docs/assets/demo-launch.webp` (`53` frames, **`457 KB`** vs `1.28 MB` GIF) and `docs/assets/demo-retrieve.webp` (`49` frames, **`673 KB`** vs `1.41 MB` GIF, showcasing `Abort All` + `DOCK`/`ABORT` through `LOCKED`).

---

## v24.1 — Unambiguous `DOCK` / `ABORT` & `Abort All` Controls (2026-12-22)

### Changed
- Eliminated the `DROP` wording collision on `Retrieve` (where `ORBITALDROP`, `DROP • READY`, and `DROP BAY DESTINATION` meant *deliver/receive* while red `DROP` / `Drop All` meant *reject/discard*):
  - **Windows (`desktop/src/ui.rs`, `desktop/src/state.rs`)**: Renamed `OK` / `DROP` → **`DOCK`** / **`ABORT`** (`action_w = 88.0`), `Drop All` → **`Abort All`**, and updated matching hover tooltips, banners (`Docked` / `Aborted`), and log messages.
  - **Android (`sendme_home_screen.dart`, `sendme_view_model.dart`, `widget_test.dart`)**: Renamed `Drop All` → **`Abort All`**, `SAVE` → **`DOCK`** on offered rows (matching Windows 1:1 alongside the compact `×` dismiss icon), and updated toast copy (`Aborted pending payload`).

---

## v24 — Clean Monorepo (`desktop/` & `android/`), Live Demo GIFs, Row Clipping Fix & MIT License (2026-12-22)

### Changed
- **Monorepo reorganization**: Moved Windows Rust host (`Cargo.toml`, `Cargo.lock`, `build.rs`, `src/`, `assets/`) into **`desktop/`** and renamed **`android_app/` → `android/`** via `git mv`. Updated `.gitignore`, `README.md`, `docs/ARCHITECTURE.md`, `docs/ROBUSTNESS_AUDIT.md`, and `android/README.md`.
- **Live animated README demos & presentation polish**:
  - Captured real live `PrintWindow` sequences from the running Windows app (`ORBITAL-9` launch/fairing separation/payload deploy/retro-burn → `docs/assets/demo-launch.gif`, `1.28 MB`; `ORBITAL-RX` umbilical jettison/plasma entry/chute descent/ocean splashdown → `docs/assets/demo-retrieve.gif`, `1.41 MB`) and placed them at the top of `README.md`.
  - Refreshed `docs/assets/windows-retrieve.png` and `docs/assets/windows-transit.png` from `v24`.
  - Removed `USB ADB` from the `README.md` hero tagline and GitHub repository description (focusing on Wi-Fi, Hotspot, and browser PWA; USB loopback remains documented strictly as an optional developer debug detail in `docs/ARCHITECTURE.md`).
  - Added actual **MIT `LICENSE`** (noting bundled fonts use SIL OFL 1.1) and welcoming **`CONTRIBUTING.md`** including the multi-transport roadmap (BLE discovery beacon → Wi-Fi handoff, opt-in E2EE internet relay).

### Fixed
- **Windows row text overlapping action buttons (`desktop/src/ui.rs`)**: Replaced unbounded `ui.vertical()` inside `ui.horizontal()` on **`Retrieve` pending/saved rows**, **`Transit` staged rows**, and **`MISSION HISTORY` rows** with explicit pixel-bounded `allocate_ui_with_layout`, intersected clip rects (`ui.clip_rect().intersect(ui.max_rect())`), `egui::Label::truncate()`, and full-text hover tooltips. Shortened pending subtitle `AWAITING OK` → `PENDING` (`action_w = 76.0`) so neither title nor subtitle ellipsizes awkwardly or overlaps `OPEN` / folder / `OK` / `DROP` at any shell width.

### Verified
- Rust (`v24`): `cd desktop && cargo test` **31/31 passed** before the 2-line `PENDING` / `76.0` layout polish; final `cargo build --release` **0 warnings**, deployed `orbitaldrop.exe` **`9,108,480` bytes**.
- Live visual QC: Inspected `launch_sheet2.png`, `retrieve_sheet.png`, `r_000.png` (`PENDING`), `r_048.png` (`OPEN` + folder icon, zero overlap), and `gif_qc.png` palette decode.

---

## v23 — Staged Text/Paste, Dynamic `Drop All` / `Clear`, Unified `RETRIEVE` & Zero-Overlap Ticker (2026-12-22)

### Changed
- **Stage `TEXT` & `PASTE` inside `PAYLOAD STAGING` (`src/state.rs`, `src/ui.rs`)**:
  - Added `SharedFile.text_content` (`Option<String>`, `#[serde(skip_serializing)]`), `add_staged_text()`, and text dispatch inside `dispatch_staged_files()`.
  - Windows `PASTE` (clipboard text) and the `TEXT` composer (**`Send`** → **`Stage`**) now stage notes inside `PAYLOAD STAGING` and arm **`LAUNCH 1 PAYLOAD`** instead of launching/sending immediately — matching Android 1:1.
- **Unified `RETRIEVE N PAYLOADS` wording & dynamic `Drop All` / `Clear` chip (`src/state.rs`, `src/ui.rs`, `orbital_components.dart`, `sendme_view_model.dart`, `sendme_home_screen.dart`)**:
  - Restored Windows' pending CTA from `ACCEPT N PAYLOADS` back to **`RETRIEVE N PAYLOADS`** (matching pre-`v21` & Android).
  - Made the `ORBITAL INBOX` header chip dynamic on both apps: red **`Drop All`** while pending payloads exist (`reject_all_pending()` deletes staged files safely on Windows; `dropAllOffered()` dismisses all offered rows on Android), flipping automatically to orange **`Clear`** once only saved rows/notes remain.
  - Added individual `×` drop action on Android offered rows and fixed the bottom dock badge to count `vm.pendingOfferedFiles.length` instead of raw `offeredFiles.length`.
- **Zero-overlap notification slots on both platforms (`src/ui.rs`, `sendme_view_model.dart`, `sendme_home_screen.dart`)**:
  - Windows: removed the floating top overlay toast; status/error notifications now swap cleanly inside the fixed-height footer bar (`od_footer`) with tinted border + dot + `×` dismiss.
  - Android: removed the overlapping top toast (which previously blocked `TERRA-1` and `PAYLOAD STAGING`) and raw `SnackBar` popups; added a permanent fixed `26px` aerospace telemetry/notification ticker directly above the bottom dock (`LINK NOMINAL` when idle, cyan/red toast + `×` with `2.6s`/`3.2s` auto-expire when active).

### Fixed
- Tightened Windows `Retrieve` filename truncation (`22` → `15` chars) so saved rows with both **`OPEN`** and folder reveal buttons never brush text against `OPEN`.

### Verified
- Rust (`v23`): `cargo test` **31/31 passed** (incl. `staged_text_waits_for_dispatch_and_reject_all_drops_only_pending`), `cargo build --release` **0 warnings**, deployed `orbitaldrop.exe` **`9,103,872` bytes**.
- Android (`v23`): `flutter analyze` **0 issues**, `flutter test` **9/9 passed** (updated to assert `Drop All` → `Clear` transition), `MaterialIcons-Regular.otf` tree-shaken **99.9%** (`1,420 bytes`), `app-release.apk` **`65.6 MB`**, installed via `adb install -r` with `adb reverse tcp:54321 tcp:54321`.
- Visual check: Windows `Transit`, `Retrieve` (`Drop All` + `RETRIEVE 3 PAYLOADS`), post-retrieve footer toast (`● Retrieved 3 payloads ×` + `Clear` + `3 SAVED` + `OPEN DROP BAY` + `BLACKOUT`), and Android `TRANSIT` / `RETRIEVE` (`● LINK NOMINAL • USB BRIDGE` ticker above dock) verified live.

---

## v22 — Launch-Only Inactive/Active CTAs, History Parity & Direct File Open (2026-12-21)

### Changed
- **Launch-only `Transit` CTA with inactive/active states (`src/ui.rs`, `orbital_components.dart`, `sendme_home_screen.dart`)**:
  - Removed `PICK &` from both Windows and Android. With `0` payloads staged, the button displays disabled recessed slate **`LAUNCH`**; once ≥1 payload is staged, it lights up blazing orange **`LAUNCH N PAYLOADS`**.
- **Active vs inactive `Retrieve` CTA & accurate badge count**:
  - Windows `Retrieve` CTA lights up orange **`ACCEPT N PAYLOADS`** only when pending files await approval, shows calm cyan **`OPEN DROP BAY`** when all files are saved, and displays calm slate **`SYNC DROP`** when empty. Status pill now distinguishes **`N READY`** (orange) vs **`N SAVED`** (green) vs **`0 READY`** (muted).
  - Android `SYNC DROP` uses `calmIdle: true` slate styling when nothing is offered and lights up orange **`RETRIEVE N PAYLOADS`** only when PC files are waiting. Removed the spurious chute animation trigger from Android's `Refresh` link.
- **`History` & `Clear` parity on both tabs (`src/ui.rs`, `sendme_home_screen.dart`)**:
  - Added the **`History`** clock-arrow icon button to **`Transit`** on both Windows and Android (matching `Retrieve`).
  - Upgraded `Clear Log` inside **`MISSION HISTORY`** to a crisp bordered **`Clear`** button (metadata only — saved files stay untouched).
- **Direct file opening (`OPEN`) + folder reveal (`Dir`) — LocalSend parity**:
  - **Windows (`src/ui.rs`)**: `OPEN` on saved `Retrieve` and `MISSION HISTORY` rows now opens the file directly in its OS default viewer via Win32 **`ShellExecuteW`** (blocking auto-execution of executable/script extensions by revealing them in Explorer instead), paired with a dedicated folder/`Dir` reveal button.
  - **Android (`MainActivity.kt`, `platform_bridge.dart`, `sendme_repository.dart`, `sendme_view_model.dart`, `sendme_home_screen.dart`)**: Added `openSavedFile` querying `MediaStore.Downloads` (scoped to `%OrbitalDrop%`) and launching `Intent.ACTION_VIEW` with `FLAG_GRANT_READ_URI_PERMISSION`, wired to **`OPEN`** on saved `Retrieve` rows and `RX` entries in `MISSION HISTORY`.

### Verified
- Rust (`v22`): `cargo test` **30/30 passed**, `cargo build --release` **0 warnings**, deployed `orbitaldrop.exe` **`9,085,952` bytes**.
- Android (`v22`): `flutter analyze` **0 issues**, `flutter test` **9/9 passed**, `MaterialIcons-Regular.otf` tree-shaken **99.9%** (`1,420 bytes`), `app-release.apk` **`65.8 MB`**, installed via `adb install -r` with `adb reverse tcp:54321 tcp:54321`.
- Visual check: Windows `Transit` (inactive `LAUNCH` + `History`), `MISSION HISTORY` (bordered `Clear` + `Open`/`Dir`), `Retrieve` (`3 READY` pending + orange `ACCEPT 3 PAYLOADS`), and Android `TRANSIT` (inactive `LAUNCH` + `History`) and `RETRIEVE` (calm `SYNC DROP`) verified live.

---

## v21 — Private Staging Bay, No-Loop Retrieve, Mission History & Tray Controls (2026-12-21)

### Changed
- **Private staging directory outside `Downloads` (`src/config.rs`, `src/state.rs`, `src/server.rs`)**:
  - Moved unaccepted quarantine storage out of visible `Downloads\OrbitalDrop\.pending\` into **`%LOCALAPPDATA%\OrbitalDrop\staging\`** (cross-volume-safe `move_file_safe` fallback when `downloads_dir` is on another drive; per-transfer `.part` written inside the target directory so post-upload rename stays atomic).
  - Startup migration moves legacy `.pending\` files into `staging\`, deletes empty bogus directories, and removes `.pending\` once empty.
  - Set first-time install defaults to **`auto_accept: false`** / **`autoReceive = false`** so new users experience the incoming approval + landing sequence first before optionally enabling instant save.
- **No-loop `Retrieve` CTA & persistent landed `ORBITAL-RX` (`src/ui.rs`, `sendme_view_model.dart`, `sendme_home_screen.dart`)**:
  - Windows CTA now approves all pending payloads (`ACCEPT N PAYLOADS`), switches to `OPEN DROP BAY` once saved, and shows `SYNC DROP` when empty — never looping the descent animation.
  - Fixed Android double `_descentPulseCount++` and premature pending pulse so `ORBITAL-RX` lands once and stays parked `LOCKED` (`BAY`) until the next mission starts.
- **Metadata-only `MISSION HISTORY` & auto-archive (`src/state.rs`, `src/ui.rs`, `sendme_models.dart`, `sendme_repository.dart`, `sendme_view_model.dart`, `sendme_home_screen.dart`)**:
  - Added a 50-entry persisted RX/TX history modal/sheet (`history.json` / `orbitaldrop_history.json`, metadata only — zero file copies; clearing History never deletes files).
  - Completed rows stay visible after splashdown and archive cleanly into History on `Clear` or when switching away from `Retrieve` (unaccepted pending rows stay protected).
- **Auto-switch to `Retrieve` on both apps**: Windows switches from `Transit`/`Control` on incoming upload start/completion; Android now switches on both `push_files` and newly discovered `offeredFiles` in `refreshState()`.
- **Fixed-aspect resizable Windows shell & tray controls (`src/main.rs`, `src/orbital_icons.rs`, `src/ui.rs`)**:
  - Enabled fixed-aspect (`408:716`) resizing (`340×597`–`540×948`) via Win32 `WM_SIZING` subclass, physical-pixel zoom scaling, and a bottom-right resize grip.
  - Redrew `Minimize` as a standard horizontal bar (`—`) and `Power` as a genuine IEC `⏻` power symbol; both header `—` and `×` now hide cleanly to the system tray (`SW_HIDE`, keeping the server live), while server shutdown moved to an explicit **`QUIT ORBITALDROP (STOP SERVER)`** button in `Control`.

### Fixed
- **`open_in_explorer` fake-directory bug (`src/ui.rs`)**: Stopped calling `std::fs::create_dir_all` on missing file paths (previously created empty `.png`-named directories inside `.pending\`); split explicit directory opening into `open_folder_in_explorer`.
- Fixed deterministic `_startDescentPulseTimer()` tick stepping in Flutter (`FakeAsync`-safe) and stubbed `loadHistory()`/`saveHistory()` in `widget_test.dart`.
- Removed unused `WMSZ_RIGHT` constant (`0` Rust warnings).

### Verified
- Rust (`v21`): `cargo test` **30/30 passed** (incl. legacy `.pending\` migration + empty bogus dir removal + metadata-only archive keeping pending/files intact), `cargo build --release` **0 warnings**, deployed `orbitaldrop.exe` **`9,062,400` bytes**.
- Android (`v21`): `dart format lib test` **0 changes**, `flutter analyze` **0 issues**, `flutter test` **9/9 passed**, `MaterialIcons-Regular.otf` tree-shaken **99.9%** (`1,420 bytes`), `app-release.apk` **`65.8 MB`**, installed via `adb install -r` with `adb reverse tcp:54321 tcp:54321`.
- Visual check: Windows `Retrieve` (`LOCKED` + `OPEN DROP BAY` + History icon), `MISSION HISTORY` modal, `Transit`, `Control` (IEC `⏻` Quit button), resized `480×842` shell, tray hide (`AFTER_MIN_VISIBLE=False` → `True`), and Android `TRANSIT`, `RETRIEVE`, `MISSION HISTORY` sheet all verified live.

---

## v20 — Solar System Callsigns, Ocean Splashdown Zone & LC-39A Tower (2026-12-21)

### Changed
- **Planetary callsigns & homeworld defaults (`src/config.rs`, `src/ui.rs`, `sendme_models.dart`, `orbital_painters.dart`)**:
  - New desktop installs default `device_name` to **`TERRA-1`** (existing saved `config.json` aliases are left untouched).
  - Added deterministic FNV-1a callsign mapping (`orbital_planet_callsign` / `orbitalPlanetCallsign`) preserving explicit planetary prefixes (`TERRA`, `LUNA`, `MARS`, `EUROPA`, `TITAN`, `CERES`, `PHOBOS`, `VENUS`, `CALLISTO`, `IO`, `ORION`, `VEGA`, `ATLAS`), mapping host PCs to **`TERRA-1`**, and hashing hardware/model strings into a shared lunar/planetary pool (`LUNA-1`, `MARS-2`, `EUROPA-3`, `TITAN-4`, `CERES-5`, `PHOBOS-6`, `VENUS-7`, `CALLISTO-8`).
- **Ocean splashdown recovery zone & clear spacing (`Retrieve`)**:
  - Replaced dry-pad framing with a teal **ocean splashdown** zone (`OCEAN • CLEAR` / `DROP • READY`, concentric water ripples, center target dot), positioned cleanly above the ripples (`6.7px` Windows / `6.5px` Android bold) with the vertical descent axis terminating cleanly above the pill.
  - Added a connected **miniature shaded planet orb + cylindrical metallic recovery pod** cleanly below the ocean ripples (`TERRA-1` Earth orb on Windows, `LUNA-1` Moon orb on Android) with zero overlap.
- **Compact `EDL` status pill & widened relay pylons**: Widened curved orange/cyan TDRSS relay cable anchors and tightened status pills (`STANDBY`, `DROP RDY`, `BLACKOUT`, `DEPLOY`, `CHUTE`, `SPLASH OK`, `LOCKED`; `52–66px` Windows / `50–64px` Android) so relay cables curve cleanly outside the pill.
- **LC-39A steel truss launch tower & shaded planet target orb (`Transit`)**:
  - Replaced the flat launch mast with a cross-braced steel truss tower, orange lightning mast beacon, caution-chevron concrete base, and articulated swing arm on both platforms.
  - Replaced the flat target ring with a multi-layer shaded planet/moon orb (Earth continents, Moon craters, Mars/Europa/Titan palettes), atmospheric halo, tilted orbital ring, and translucent nameplate pill.
- **Windows header spacing**: Tightened the rocket emblem → `ORBITALDROP` wordmark gap (`14px` → `8px`) to match Android.

### Known Minor Discrepancies (Observed in Live Captures)
- Android's `Retrieve` recovery pod currently passes `'LUNA-1'` directly (`orbital_painters.dart:1750`), while Windows `Transit` hashes the paired phone's hardware alias (`A059` → `PHOBOS-6`).
- Existing Windows `config.json` files retain user-saved aliases (so Android `UPLINK` / `To <HOST>` displays the saved alias until renamed to `TERRA-1` in `Control`).

### Verified
- Rust (`v20`): `cargo test` **28/28 passed**, `cargo build --release` **0 warnings**, deployed `orbitaldrop.exe` **`8,995,840` bytes**.
- Android (`v20`): `dart format lib test` (formatted `orbital_painters.dart`), `flutter analyze` **0 issues**, `flutter test` **9/9 passed**, `MaterialIcons-Regular.otf` tree-shaken **99.9%** (`1,420 bytes`), `app-release.apk` **`65.8 MB`**, installed via `adb install -r` with `adb reverse tcp:54321 tcp:54321`.
- Visual check: All 6 live `v20` captures (`Transit`, `Retrieve` standby, `Retrieve` mid-chute on Windows & Android) inspected; `docs/assets/` updated.

---

## v19 — Unified Metallic Capsule, Clean LZ-01 & Cross-Repo Robustness Hardening (2026-12-21)

### Changed
- **Clean `LZ-01` landing ellipse (Windows & Android)**: Removed the thick horizontal bar slicing through the concentric recovery rings, stopped the vertical descent axis above the `LZ-01 • CLEAR` pill when idle, and added a subtle center bullseye dot.
- **Unified 7-band metallic silver `ORBITAL-RX` capsule**: Replaced the flat white/cyan-outlined capsule hull with the exact 7-band cylindrical/conical metallic silver RGB stops from `ORBITAL-9`, carbon-graphite collar & RCS pods, gunmetal viewport bezel, titanium spreader bar & canopy vent, and silver-slate Kevlar shroud lines — while preserving the signature aerospace orange heat shield, bridle straps, stowed pack, and orange/white parachute canopy gores.

### Security & Robustness (from `docs/ROBUSTNESS_AUDIT.md`)
- **Scoped body limits (`src/server.rs`)**: Removed global `DefaultBodyLimit::disable()`; disabled only on `/api/upload-raw`, capped `/api/pair` at `64 KB` and `/api/text` at `2 MB`.
- **PIN brute-force lockout & constant-time compare (`src/state.rs`, `src/server.rs`)**: Per-IP cooldown (`5` failures → `60s` HTTP `429 Too Many Requests`), `ct_eq` on PIN/QR/bearer tokens, sanitized peer device labels, and concurrent upload (`8`) / WebSocket (`16`) semaphores (`503`).
- **Disk & transfer safety (`src/server.rs`)**: Windows `GetDiskFreeSpaceExW` free-space pre-check (`507 Insufficient Storage` before writing `.part`), `sync_all()` before atomic rename, and `x-file-mtime` response header on downloads.
- **Dotfile preservation (`src/util.rs`)**: Valid leading dots (`.gitignore`, `.env`) are preserved while trailing dots/spaces forbidden by NTFS are still trimmed and bare `.`/`..` are rejected.
- **Android client hardening (`credentials_store.dart`, `sendme_api_service.dart`, `AndroidManifest.xml`, `build.gradle.kts`)**:
  - `CredentialsStore.clear()` now deletes `.bak` and `.tmp` files so unpairing never resurrects saved credentials.
  - Forced `findProxy = (_) => 'DIRECT'` and `followRedirects = false` on every `HttpClient` call; scrubbed `?token=` from thrown errors.
  - Atomic `$destPath.part` download write with cleanup on failure (preserving `HttpException` status codes) and 20s per-chunk upload flush timeouts.
  - Added `ACCESS_LOCAL_NETWORK` permission for Android 17+ readiness and an opt-in `android/key.properties` release signing hook (keeps `debug` fallback when absent so dev installs upgrade smoothly).

### Verified
- Rust (`v19`): `cargo test` **28/28 passed**, `cargo build --release` **0 warnings**, deployed `orbitaldrop.exe` **`8,980,992` bytes**.
- Android (`v19`): `dart format` **0 changes**, `flutter analyze` **0 issues**, `flutter test` **9/9 passed**, `MaterialIcons-Regular.otf` tree-shaken **99.9%** (`1,420 bytes`), `app-release.apk` **`65.7 MB`**, installed via `adb install -r` with `adb reverse tcp:54321 tcp:54321`.
- Visual check: Windows `Retrieve` standby + mid-chute (`ARMED` green → `ENTRY` green → `CHUTE` cyan!) and Android `RETRIEVE` standby + mid-chute verified live and updated in `docs/assets/`.

---

## v18 — ExtraBold Wordmark & Public Repository Polish (2026-12-21)

### Changed
- **Genuine ExtraBold (`800`) wordmark on both platforms**: Bundled `JetBrainsMono-ExtraBold.ttf` (SIL OFL 1.1) in `assets/fonts/` and `android_app/assets/fonts/`.
  - *Root cause fixed (Windows)*: `setup_fonts` in `src/ui.rs` previously loaded only `JetBrainsMono-Regular.ttf` (`400`), so `.strong()` produced zero visual weight increase. Registered `FontFamily::Name("display_extrabold")` for `ORBITALDROP`.
  - *Root cause fixed (Android)*: `pubspec.yaml` previously stopped at `JetBrainsMono-Bold.ttf` (`700`), causing `FontWeight.w800` to silently clamp to `700`.
- **Dropped dead `1.64 MB` Windows icon font**: Confirmed zero Private Use Area (`U+E000..=U+F8FF`) icon references in `src/*.rs` and removed `assets/materialicons-regular.otf` + `setup_fonts` registration.
- **Windows Control tab alignment (`v18.2`)**: Removed the redundant chevron arrow from `MISSION LOG` (count pill flush right), locked `Host Alias` and `Wi-Fi / LAN` onto a fixed `68px` `allocate_exact_size` left column (`8px` gap) so both input controls align flush left near their labels and flush right with `TCP 54321` / `Auto-Switch`, and vertically centered `TextEdit` text (`vertical_align(Align::Center)`).
- **Removed duplicate pairing QR controls (`v18.3`)**: Since Windows already displays the `QrDisplay` trigger and Android already displays the `scanner` reticle in their top headers, replaced the duplicate Windows `ORBITAL CLOUD` + `Cloud / QR` card with a clean `PAIRING PIN` + `N PAIRED` strip (no repeated `ip:port` or QR icon) and removed Android's duplicate `SCAN QR` button so `SCAN LAN` spans full width cleanly.
- **Test-fixture & repo hygiene**: Replaced real device/PIN test literals in `src/config.rs` and `src/orbital_cloud.rs` unit tests with synthetic placeholders (`DESKTOP-TEST`, `847291`, `192.0.2.10`). Added root `.gitignore`, `README.md`, `CHANGELOG.md`, `docs/ARCHITECTURE.md`, and curated redacted screenshots under `docs/assets/`.

### Verified
- Rust (`v18.3`): `cargo test` **26/26 passed**, `cargo build --release` **0 warnings**, deployed `orbitaldrop.exe` **`8,914,432` bytes** (down from v17's `10,283,520` bytes after dropping unused `materialicons-regular.otf`).
- Android (`v18.3`): `dart format` **0 changes**, `flutter analyze` **0 issues**, `flutter test` **9/9 passed**, `MaterialIcons-Regular.otf` tree-shaken **99.9%** (`1,645,184` → `1,420 bytes`), `app-release.apk` **`65.8 MB`**, installed via `adb install -r` with `adb reverse tcp:54321 tcp:54321`.
- Visual check: Windows header/wordmark, `Transit`, `Retrieve`, `Control` (aligned rows, no log chevron, no duplicate `Cloud / QR`; PIN redacted in `docs/assets/windows-control.png`), and Android `TRANSIT`, `RETRIEVE`, `CONTROL` (full-width `SCAN LAN`, no duplicate `SCAN QR`) verified live via screenshot capture.

---

## v17 — Distinct Pairing Icons & Concave Polygon Fix (2026-12-21)

### Changed
- Split pairing icons by role so Windows and Android never confuse display vs scan actions:
  - Windows (`src/orbital_icons.rs`): `OrbitalIcon::QrDisplay` (3-finder mini QR matrix with pulsing data pixels).
  - Android (`android_app/lib/ui/core/orbital_icons.dart`): `OrbitalIconKind.scanner` (4-corner viewfinder reticle with sweeping laser bar).
- Enlarged Windows `ORBITALDROP` wordmark (`13.5px` → `18.0px`) alongside the compact `52×15.5px` `LIVE`/`READY` badge.
- Redesigned tray `Minimize` (tray-dock slot glyph) and octagonal `Power` cutoff button.

### Fixed
- **Concave `convex_polygon` corruption in `src/orbital_icons.rs`**: `Pin` rendered a visible `"2/Z"` self-intersection glitch, and `Bolt`, `Spark`, and `Folder` used concave fills. Rebuilt all 4 from clean convex primitives + crisp outer stroke.
- Fixed Dart syntax typo (`for (final (sx, sy)) in [`) in `orbital_icons.dart`.

### Verified
- Rust: `cargo test` **26/26 passed**, `cargo build --release` **0 warnings**.
- Android: `flutter analyze` **0 issues**, `flutter test` **9/9 passed**, APK installed via `adb install -r`.

---

## v16 / v16.1 — Header Alignment & Category-Colored Payloads (2026-12-21)

### Changed
- Windows header: matched `LIVE`/`READY` badge height to the wordmark (`16.5px`), enlarged the 4 right-side controls to uniform `28×28` boxed aerospace buttons (`5px` spacing), and boxed the Cloud/QR beacon button in cyan.
- Android header (`v16.1`): wrapped `ORBITALDROP` + `■ FREQ ip:port` in `IntrinsicWidth` + `FittedBox` so `■ FREQ` sits flush under `O` and `:54321` sits flush under `P`. Narrowed `EDL • STANDBY` pill (`96` → `82`) to clear the `RI` tick.
- **Canonical category-colored payload stacking** across picker tiles, queue rows, rocket fairing crates, and rising deployed pods:
  - `MEDIA` (images/videos) → Blue (`#38BDF8`)
  - `FILE` (documents/other) → Red (`#EF4444`)
  - `FOLDER` (archives/dirs) → Amber (`#F59E0B`)
  - `TEXT` (notes/code/links) → Green (`#22C55E`)
  - `PASTE` (clipboard/audio) → Purple (`#A855F7`)
  - `APP` (Android APKs) → Pink (`#F472B6`)

### Fixed
- Resolved Rust `E0500` borrow conflict in `src/ui.rs` (`last_launched_colors` cloned into `display_colors`).
- Fixed Android painter property mismatch and added `_sameColors` equality helper in `orbital_painters.dart`.

---

## v15 — Bespoke Animated Icons, Synced Sequencers & EDL Tether Physics (2026-12-21)

### Changed
- **100% bespoke vector icons & animations**: Replaced every stock `Icons.*`, `CupertinoIcons.*`, and Material `Switch` in `android_app/lib/` with custom procedural vectors (`orbital_icons.dart`). Flutter tree-shook `MaterialIcons-Regular.otf` down **99.9%** (`1,645,184` → `1,420 bytes`).
- Added square aerospace rocker switches (`I`/`O` etchings), chamfered node badges, and **synced 4-stage mission sequencers** (`STAGED` / `ORBIT` / `DEPLOY` / `RTN` and `ARMED` / `ENTRY` / `CHUTE` / `BAY`).
- Hoisted `6.8s` launch and `5.8s` EDL timers into `SendMeViewModel` for synchronized visuals and stage LEDs.
- Smoother `6.8s` `ORBITAL-9` launch trajectory stopping cleanly beneath the target ring rim (`maxLift = padY - targetY - 196.0`) before fairing separation and payload pod dissolve.
- Realistic `5.8s` EDL tether separation: twin S/C-band umbilicals flash with pyrotechnic sparks on entry, whip outward, and fall under gravity (`sep²`) — zero floating cables attached during chute descent or landing.

### Fixed
- 4 Flutter widget tests timed out on `pumpAndSettle` because ambient `AnimationController..repeat()` ticks indefinitely; fixed by setting `MediaQuery(disableAnimations: true)` in those widget tests (**9/9 passed**).
- Verified live HTTP upload pipeline: unauthenticated upload rejected (`Unauthorized`); authenticated `256 KB` upload returned `HTTP 200`, auto-switched Windows to `Retrieve`, rendered unclipped `LINK RATE: 25.0 MB/s`, `TOTAL MASS: 256.0 KB`, `ETA: 00:00`, and stepped `ARMED` → `ENTRY`.

---

## v14 — Tall Ratio & Unified 3D Falcon-Style Rocket (2026-12-21)

### Changed
- Resized Windows tray shell from `408×566` to tall smartphone-like **`408×716`** (`min 392×620`, `max 440×748`) so rocket launch and EDL descent share natural vertical travel space on both platforms.
- Unified 3D SpaceX-inspired `ORBITAL-9` booster across Windows and Android: 7-band cylindrical shading, carbon raceway, grid fins, Merlin Octaweb with 3 engine bells, retractable landing legs, pulsing Mach shock diamonds, and 12-point tangent-ogive clamshell fairing halves drifting/tumbling/fading left and right.
- Made Android `CONTROL` and Windows `MISSION LOG` fill remaining viewport height cleanly with no dead gap.

### Fixed
- Fixed `compact_rate(bps: f64)` vs `f32` type mismatch and cleaned unused tuple bindings in `src/ui.rs` (`0` warnings).
- Fixed EDL relay dot clearance relative to capsule altitude ticks.

---

## v13 — EDL Recovery Refinements & Zero Visible Scrollbars (2026-12-21)

### Changed
- Removed all visible scrollbars (`AlwaysHidden` in egui, `_NoScrollbarBehavior` in Flutter).
- Anchored `LZ-01 • CLEAR` ground ellipse and capsule-locked TDRSS relay arcs cleanly on `Retrieve`.
- Removed overlaid center app logo from **Orbital Cloud** and **Galaxy QR** plates for cleaner optical scanning.
- Refined CameraX HUD overlay spacing and alignment inside `OrbitalCloudScanActivity.kt`.

### Verified
- Rust: **26/26 passed** (`0` warnings). Flutter: **0 analyze issues, 9/9 passed**.

---

## v11 – v12 — Sky-Standby Capsule Mission Logic & Single-Screen Control (2026-12-21)

### Fixed
- **Prematurely landed parachute bug**: Both apps previously collapsed idle (`0` payloads) and landed states together, displaying an already-landed parachute before any transfer occurred. Introduced explicit sky-standby mode (`retrieve_capsule_mode`) holding the capsule aloft on umbilicals until sync/arrival.
- Compacted `Control` so all uplink, toggle, firewall/USB/hotspot, and log sections fit comfortably on one screen without scrolling.

---

## v9 – v10 — Orbital Cloud Optical Pairing (2026-12-21)

### Added
- **Orbital Cloud (`src/orbital_cloud.rs`)**: Apple Quick Start–inspired spherical particle cloud encoding IPv4 + 6-digit pairing PIN + **CRC-12** into 64 bits across two 32-star polar rings across 6 cosmic palettes (`AZURE CLOUD`, `ANDROMEDA`, `ORION`, `SUPERNOVA`, etc.).
- **Native Kotlin CameraX decoder (`OrbitalCloudScanActivity.kt`)**: Uses bundled `camera-camera2` and `camera-lifecycle` to align the glowing orb inside a reticle, decode both rings, and require **2 consecutive CRC-12-valid matching frames** before locking.
- Unit tests verify flipping **any single bit across all 64 bits** is rejected by CRC-12 and verify round-trip decoding across palettes and rotation offsets.

---

## v7 – v8 — Procedural Galaxy QR (2026-12-21)

### Added
- **Galaxy QR (`src/galaxy_qr.rs`)**: Generates pairing QR codes framed inside 360° spiral-nebula arms across 6 palettes (`ANDROMEDA`, `ORION`, `SUPERNOVA`, `PULSAR`, `HORIZON`, etc.) on a high-contrast starlight plate.

### Fixed
- **Corner-radius quiet-zone overlap**: Automated decoding via `rqrr` caught a scan failure on `seed=1 (ORION)`. Tightened the starlight plate corner radius and expanded the quiet zone to `3.5` modules → **48/48** Galaxy QR renders decoded cleanly across `384px` and `512px` (`cargo test`: **23/23**).

---

## v5 – v6 — Floating Sync Beacon, Quarantine Inbox & App Picker (2026-12-21)

### Added
- Replaced header Settings gear with a dedicated QR/Beacon trigger opening a floating `ORBITAL SYNC BEACON` modal.
- Added `Device Alias`, real `Auto-Accept Payloads` quarantine (`OK`/`DROP` confirmation), `Auto-Switch to Retrieve`, `Auto-Copy`, and `Login Start` controls.
- Added prominent bordered `Clear` chips on both Windows and Android `Retrieve` views.
- Added Android installed-app (`APP`) picker tile and clipboard screenshot paste support.

### Fixed
- Deduplicated saved files and surfaced incoming text notes consistently in Android `Retrieve`. (`cargo test`: **20/20**).

---

## v4 — Cross-Platform Theme & Scrollbar Audit (2026-12-21)

### Changed
- Eliminated jarring bright-white scrollbar in Windows `Control`.
- Unified dark-navy aerospace cards, cyan/orange eyebrows, recessed dropdowns, and alert placement across both Windows and Android.

---

## v1 – v3 — OrbitalDrop Rebrand, Transfer Resilience & Typography (2026-12-20 – 2026-12-21)

### Added
- Renamed **SendMe** → **OrbitalDrop** with automatic legacy `SendMe` → `OrbitalDrop` config and download-folder migration plus atomic `config.json` + `.bak` recovery (`src/config.rs`).
- Added 5 payload staging tiles (`File`, `Media`, `Folder`, `Text`, `Paste`).
- Hardened file transfers (`src/server.rs`): RAII `.orbitaldrop_*.part` cleanup on dropped/truncated uploads, startup stale `.part` purge, concurrent identical-filename deduplication, zero-byte & path-traversal safety, and Windows Firewall `Block`-rule detection (`src/firewall.rs`). (`cargo test`: **18/18**).
- Bundled `Space Grotesk` + `JetBrains Mono` fonts, embedded aerospace `.ico` EXE icon, dynamic host/peer callsigns, and compact split-screen `Retrieve` + `Transit` layout.

---

## v0.1 – v0.3 — Initial SendMe Prototype & Root-Cause Discovery (2026-12-17 – 2026-12-18)

### Added
- Investigated intermittent LAN device discovery failures in UDP multicast apps (`224.0.0.167` dropped across Wi-Fi bands, sleeping mobile listeners, router AP isolation) and inverted the model: always-listening Windows Rust host (`0.0.0.0:54321`, Axum + Tokio + egui) + deterministic TCP client discovery.
- Built Flutter Android companion APK (`sendme_android`) with Action Send / Share Sheet integration, `/24` unicast TCP subnet sweep, USB `adb reverse tcp:54321 tcp:54321` bridge, `mobile_scanner` QR pairing, and embedded PWA fallback (`assets/index.html`).
- Added Windows **single-instance named mutex + wake event** (`src/single_instance.rs`) and `bind_with_retry` so Start Menu relaunches restore the running tray host cleanly instead of spawning duplicate unbound processes.
