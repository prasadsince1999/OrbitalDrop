# Cross-Repo Robustness Audit (Updated after v19 Hardening)

This document audits **OrbitalDrop** against verified production failure modes from **LocalSend** (`v1.0.0`–`v1.19.2`, inspected directly from `app/assets/CHANGELOG.md` and GitHub issues), **PairDrop**, **croc**, **Syncthing**, and **FlyingCarpet** — mapped line-by-line to OrbitalDrop's actual codebase.

> Status legend: **Protected** (implemented & tested in v19) · **Partial** (mitigated; residual work noted) · **Gap** (backlog / future milestone).

---

## 1. Security & Abuse Hardening

| Failure Mode & Upstream Source | OrbitalDrop Status | Evidence & Notes |
| --- | --- | --- |
| **Global disabled body limit / JSON OOM** (*LocalSend `1.19.1` security fix*) | **Protected (v19)** | `desktop/src/server.rs` scopes `DefaultBodyLimit::disable()` strictly to `/api/upload-raw`; `/api/pair` capped at `64 KB`, `/api/text` capped at `2 MB` (tested `413`). |
| **No PIN brute-force rate limiting** (*LocalSend `1.15.1` web share PIN tries*) | **Protected (v19)** | `desktop/src/state.rs` + `desktop/src/server.rs`: per-IP lockout (`5` failures → `60s` `429 Too Many Requests`, tested) + constant-time `ct_eq`. |
| **No simultaneous connection limit** (*LocalSend `1.19.0` security fix*) | **Protected (v19)** | `desktop/src/server.rs`: `upload_sem` (`8`) and `ws_sem` (`16`) return `503 Service Unavailable` when saturated. |
| **HTTP redirects / system proxy hijacking LAN** (*LocalSend `1.18.2` security + Shadowrocket fix*) | **Protected (v19)** | `sendme_api_service.dart`: `_directClient` sets `findProxy = (_) => 'DIRECT'` and every request sets `followRedirects = false`. |
| **Debug signing key on release APK** (*Android multi-device deployment*) | **Partial (v19)** | `build.gradle.kts` now supports opt-in `android/key.properties` release signing; falls back to `debug` when absent so existing dev installs upgrade without signature mismatch. Generate & store private keystore before public APK release. |
| **Path traversal & reserved NTFS filenames** (*LocalSend `1.17.0` security advisory*) | **Protected** | `desktop/src/util.rs` strips directory separators, replaces illegal/control chars, blocks `CON`/`PRN`/`AUX`/`NUL`/`COM1..9`/`LPT1..9`, and caps length at 180 UTF-8 boundary bytes. |
| **Unpairing resurrects credentials from `.bak`** (*LocalSend `1.19.0` legacy settings fix*) | **Protected (v19)** | `credentials_store.dart` `clear()` now deletes primary, `.bak`, `.tmp`, and legacy files (unit-tested in `widget_test.dart`). |
| **Bearer token in query string** (*LocalSend `1.19.0` stripped URLs from errors*) | **Partial (v19)** | Client errors/logs scrub `token=***` via `_scrubError`. WebSocket URL still uses `?token=` because browser/Dart WS upgrades do not always allow custom headers in all fallback clients. |

---

## 2. Transfer Integrity, Large Files & Crashes

| Failure Mode & Upstream Source | OrbitalDrop Status | Evidence & Notes |
| --- | --- | --- |
| **Partial/corrupt files left on failed downloads** (*LocalSend `1.19.1` CLI fix; croc broken-pipe*) | **Protected (v19)** | Windows uploads use RAII `UploadPartGuard` + startup `.part` sweep; Android `downloadToFile` now writes to `$destPath.part`, deletes on error/truncation, and renames atomically. |
| **SHA-256 computed but not verified end-to-end** (*LocalSend `1.18.0`/`1.19.0` checksums*) | **Partial** | Server computes & returns `"sha256"` on upload; Android verifies exact byte count. Streaming client-side SHA-256 verification and `X-Content-SHA256` remain backlog items. |
| **Disk-full pre-check (`ENOSPC`)** (*Syncthing / croc / LocalSend multi-GB uploads*) | **Protected (v19, Win)** | `desktop/src/server.rs` calls Windows `GetDiskFreeSpaceExW` before creating `.part` (`expected + 16 MiB` headroom → HTTP `507 Insufficient Storage`). Android `StatFs` check remains backlog. |
| **Upload idle timeout & stream resume** (*croc resume; PairDrop >500 MB stall*) | **Partial (v19)** | Android adds `20s` per-chunk `req.flush()` timeout; HTTP `Range` offset resume for multi-GB drops remains backlog. |
| **Freezing / OOM on massive folders (10k+ files)** (*LocalSend `#489`, `#907`, `#1506`, `#2284`*) | **Partial** | Streaming `256 KB` buffers prevent file-content OOM. UI list virtualization / optional zip-before-send for 10k+ file batches remain backlog. |
| **`file.sync_all()` before atomic rename** (*Power-loss safety*) | **Protected (v19)** | `desktop/src/server.rs` calls `writer.flush()` + `sync_all()` before atomic `rename`. |
| **Preserving original `mtime` & EXIF metadata** (*LocalSend `#650`, `#2195`, `#2998`, `1.15.0`, `1.19.0`*) | **Partial (v19)** | Raw streaming preserves EXIF inside images, and `download_file` now sends `x-file-mtime` (tested); applying `mtime` on destination disk and forwarding on uploads remain backlog. |
| **Dotfile leading-dot preservation** (*LocalSend `1.19.0` leading dot fix*) | **Protected (v19)** | `desktop/src/util.rs` preserves `.gitignore`/`.env`, trims trailing dots/spaces, and rejects bare `.`/`..` (tested). |
| **Unicode NFC normalization & duplicate numbering** (*LocalSend `1.18.0`/`1.19.0`*) | **Protected** | `desktop/src/util.rs` normalizes to **NFC** and numbers collisions as `stem (1).ext`. |
| **Windows `MAX_PATH` (260-char) failures** (*Syncthing Windows issue*) | **Partial** | Filenames capped at 180 UTF-8 bytes; deeply nested `downloads_dir` paths still need `\\?\` / long-path manifest opt-in. |

---

## 3. Networking, Multi-Device & OS Lifecycle

| Failure Mode & Upstream Source | OrbitalDrop Status | Evidence & Notes |
| --- | --- | --- |
| **UDP multicast drops across Wi-Fi bands & routers** (*LocalSend; FlyingCarpet*) | **Protected** | Inverted topology: always-listening TCP host + unicast `/24` sweep + Windows Hotspot fallback (+ optional dev loopback tunnel). |
| **IPv6-only / CLAT mobile networks** (*LocalSend `1.18.0`/`1.19.0`; croc*) | **Gap** | IPv4-only today (`0.0.0.0`); proper dual-stack `[::]` with `IPV6_V6ONLY = false` requires adding `socket2` (deliberately skipped to avoid breaking Windows IPv4 localhost binding). |
| **Android 17+ `ACCESS_LOCAL_NETWORK` permission** (*LocalSend `1.18.1` hotfix*) | **Protected (v19)** | Declared in `AndroidManifest.xml`. |
| **Android background socket kill / screen sleep mid-transfer** (*PairDrop; Syncthing; LocalSend `1.18.0`*) | **Gap** | Foreground `dataSync` service and error-safe `FLAG_KEEP_SCREEN_ON` / wake lock remain backlog. |
| **PC sleep / wake or dead listener socket** (*LocalSend `1.18.2`; PairDrop zombie WS*) | **Partial** | Android recovers on `AppLifecycleState.resumed`; Windows uses `bind_with_retry`. Periodic listener watchdog after hibernate remains backlog. |
| **Cross-platform font / CJK filenames** (*LocalSend `1.10.0`/`1.18.0`*) | **Gap** | Windows bundles Latin/mono fonts only; system CJK/Arabic/Devanagari fallback font in egui remains backlog. |
| **Duplicate desktop process on relaunch** (*LocalSend `1.6.2`*) | **Protected** | `desktop/src/single_instance.rs` enforces Windows named mutex + wake event restoring the live tray window. |

---

## 4. Remaining Backlog (Not Yet Implemented)

1. Dual-stack IPv6 (`socket2` `IPV6_V6ONLY = false`) + Android IPv6 candidate ranking.
2. End-to-end streaming SHA-256 verification on both upload and download (`X-Content-SHA256`).
3. Android foreground `dataSync` service, error-safe wake lock / `FLAG_KEEP_SCREEN_ON`, and `StatFs` free-space pre-check.
4. Optional `Range` offset resume and UI cancel buttons for multi-GB transfers.
5. Applying `x-file-mtime` to saved files on disk + sending `x-file-mtime` on Android uploads.
6. Windows `\\?\` long-path support, sleep/wake listener watchdog, and CJK/Unicode fallback font in egui.
