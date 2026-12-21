# OrbitalDrop Android Companion

Flutter + native Kotlin CameraX client for the [OrbitalDrop](../README.md) Windows desktop host.

## Run & Verify

```bash
flutter pub get
dart format lib test
flutter analyze
flutter test
flutter build apk --release
```

Install over USB debugging:

```bash
adb install -r build/app/outputs/flutter-apk/app-release.apk
adb reverse tcp:54321 tcp:54321
```

## Key Modules

- `lib/ui/core/orbital_icons.dart` — Custom procedural vector icons & animations (tree-shaken `MaterialIcons` font down to ~1.4 KB).
- `lib/ui/core/orbital_components.dart` — Reusable aerospace rocker switches, chamfered node badges, synced 4-stage mission sequencers.
- `lib/ui/features/home/views/orbital_painters.dart` — `ORBITAL-9` launch rocket & `ORBITAL-RX` EDL capsule/parachute physics painters.
- `android/app/src/main/kotlin/.../OrbitalCloudScanActivity.kt` — CameraX optical decoder for Orbital Cloud pairing orbs.

See the root [README.md](../README.md) and [docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md) for architecture and protocol details.
