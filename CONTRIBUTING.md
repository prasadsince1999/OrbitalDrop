# Contributing to OrbitalDrop

Thanks for helping make **OrbitalDrop** faster, safer, and harder to break across real-world networks and devices. Contributions of bug reports, protocol hardening, new platform hosts, transport layers, and visual polish are all welcome.

## Repository Structure

```text
OrbitalDrop/
├── desktop/    # Windows host (Rust + Axum + Tokio + egui) + embedded web PWA
├── android/    # Android companion (Flutter + Kotlin CameraX)
├── docs/       # Architecture deep dive, robustness audit, screenshots & demo GIFs
├── CHANGELOG.md
├── LICENSE     # MIT (bundled fonts: SIL OFL 1.1)
└── README.md
```

## Development Setup

### Windows Desktop Host (`desktop/`)

Requires the Rust toolchain (2021 edition) and MSVC Build Tools on Windows (`rc.exe` is optional for embedding `desktop/assets/orbitaldrop.ico`).

```powershell
cd desktop
cargo test
cargo build --release
.\target\release\sendme.exe
```

### Android Companion (`android/`)

Requires Flutter (Dart `^3.13.0`), Android SDK, and JDK 17.

```powershell
cd android
flutter pub get
dart format lib test
flutter analyze
flutter test
flutter build apk --release
```

## Open Missions (Where Contributions Help Most)

Pull requests and RFC issues are especially welcome on these areas (see [docs/ROBUSTNESS_AUDIT.md](docs/ROBUSTNESS_AUDIT.md) for details):

- **Multi-transport discovery & handoff**
  - **BLE discovery beacon** advertising host reachability + session nonce so phones can locate a PC when Wi-Fi multicast and subnet sweeps are blocked, then immediately hand off to direct Wi-Fi TCP / Wi-Fi Direct for full-speed transfers.
  - **Opt-in encrypted internet relay / signaling** (STUN/WebRTC or Noise/X25519 end-to-end encrypted relay) for devices on separate networks — strictly opt-in, never weakening LAN privacy.
- **Additional platforms**
  - macOS and Linux desktop hosts (`desktop/` tray, notifications, firewall checks, long-path handling).
  - iOS companion client supporting QR / Orbital Cloud pairing and share sheet uploads.
- **Transfer resilience & verification**
  - Streaming **SHA-256** integrity verification on uploads and downloads.
  - **Resumable transfers** (`Range` / chunk offset recovery) for multi-GB files over unstable Wi-Fi.
  - **Dual-stack IPv6** binding (`socket2`) alongside IPv4.
  - Android foreground `dataSync` service + partial wake lock during large transfers, plus `StatFs` free-space pre-checks.
  - Applying `x-file-mtime` timestamps on disk and Windows `\\?\` extended-length path support.
  - CJK / extended Unicode fallback font support inside the desktop egui shell.

## Pull Request Guidelines

1. **One focused concern per PR** — keep patches small, readable, and easy to revert.
2. **Never commit secrets or binaries** — do not commit `config.json`, tokens, PINs, pairing QR captures, keystores (`*.jks`, `key.properties`), or compiled APKs/executables.
3. **Run the checks before opening a PR**:
   - `desktop/`: `cargo test` and `cargo build --release` (0 warnings).
   - `android/`: `dart format lib test`, `flutter analyze`, and `flutter test`.
4. **Match the OrbitalDrop visual language** — bespoke procedural vector icons (`desktop/src/orbital_icons.rs`, `android/lib/ui/core/orbital_icons.dart`), dark-navy aerospace surfaces, and category-coded payload crates.
5. **Document behavioral changes** — note affected platforms, edge cases tested, and any new screenshots in your PR description.

## Reporting Issues

When filing a bug report, include:
- OS versions (Windows / Android), network setup (home Wi-Fi, Hotspot, VPN, corporate/campus AP), and app version from `CHANGELOG.md`.
- Steps to reproduce, exact HTTP status or banner text (redact any IP, PIN, or token).
- Whether the issue reproduces with the embedded browser PWA served at `http://<host-ip>:54321/`.

## License

By contributing, you agree that your contributions will be licensed under the [MIT License](LICENSE).
