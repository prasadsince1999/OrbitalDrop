import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import '../../domain/models/sendme_models.dart';
import '../services/credentials_store.dart';
import '../services/platform_bridge.dart';
import '../services/sendme_api_service.dart';

/// Coordinates LAN host discovery, authentication recovery, file streaming, and WebSocket sync.
class SendMeRepository {
  SendMeRepository({
    required this.api,
    required this.store,
    required this.platform,
  });

  final SendMeApiService api;
  final CredentialsStore store;
  final PlatformBridge platform;

  Future<PairCredentials?> loadSavedCredentials() => store.load();

  Future<void> clearSavedCredentials() => store.clear();

  Future<bool> hasLocalNetworkPermission() =>
      platform.hasLocalNetworkPermission();

  Future<bool> requestLocalNetworkPermission({
    bool allowSettingsFallback = false,
  }) => platform.requestLocalNetworkPermission(
    allowSettingsFallback: allowSettingsFallback,
  );

  /// Discovers hosts via BLE discovery beacons + unicast TCP /24 sweep in parallel.
  /// Every BLE hit is verified via direct Wi-Fi TCP `GET /api/health` before surfacing.
  Future<List<DiscoveredHost>> discoverHosts({int port = 54321}) async {
    final bleFuture = platform.scanBleBeacons();
    final lanFuture = api.discoverLanHosts(port: port);
    final results = await Future.wait<Object>([bleFuture, lanFuture]);
    final bleHits = results[0] as List<BleBeaconHit>;
    final lanHosts = results[1] as List<DiscoveredHost>;

    final merged = <String, DiscoveredHost>{};
    for (final h in lanHosts) {
      merged['${h.ip}:${h.port}'] = h;
    }

    final verifiedBle = <DiscoveredHost>[];
    if (bleHits.isNotEmpty) {
      final probed = await Future.wait(
        bleHits.map((b) async {
          final key = '${b.ip}:${b.port}';
          final existing = merged[key];
          if (existing != null) {
            return DiscoveredHost(
              ip: existing.ip,
              port: existing.port,
              deviceName: existing.deviceName.contains('(BLE)')
                  ? existing.deviceName
                  : '${existing.deviceName} (BLE)',
              version: existing.version,
              viaBle: true,
            );
          }
          final checked = await api.probeHost(b.ip, port: b.port);
          if (checked == null) return null;
          return DiscoveredHost(
            ip: checked.ip,
            port: checked.port,
            deviceName: '${checked.deviceName} (BLE)',
            version: checked.version,
            viaBle: true,
          );
        }),
      );
      for (final h in probed) {
        if (h != null) {
          verifiedBle.add(h);
          merged.remove('${h.ip}:${h.port}');
        }
      }
    }

    final out = <DiscoveredHost>[];
    for (final h in merged.values) {
      if (h.ip == '127.0.0.1') out.add(h);
    }
    out.addAll(verifiedBle);
    for (final h in merged.values) {
      if (h.ip != '127.0.0.1') out.add(h);
    }
    return out;
  }

  Future<DiscoveredHost?> probeHost(String ip, {int port = 54321}) =>
      api.probeHost(ip, port: port);

  Future<PairCredentials> pairWithPin({
    required String ip,
    required int port,
    required String pin,
  }) async {
    final label = await platform.getDeviceModel();
    final creds = await api.pair(
      ip: ip,
      port: port,
      pin: pin,
      deviceLabel: label,
    );
    await store.save(creds);
    return creds;
  }

  /// Parses a QR pair URL (`http://<ip>:<port>/?token=<qr_token>`) and exchanges it for a token.
  /// Automatically falls back to the USB ADB tunnel (127.0.0.1) while remembering the PC LAN IP.
  Future<PairCredentials> pairFromUrl(String rawUrl) async {
    final uri = Uri.tryParse(rawUrl.trim());
    if (uri == null || uri.host.isEmpty) {
      throw const FormatException('Invalid SendMe pair URL');
    }
    final port = uri.hasPort ? uri.port : SendMeApiService.defaultPort;
    final qrToken = uri.queryParameters['token'];
    if (qrToken == null || qrToken.isEmpty) {
      throw const FormatException('Missing token parameter in URL');
    }
    final label = await platform.getDeviceModel();
    final qrLanIp = uri.host != '127.0.0.1' ? uri.host : null;
    try {
      final creds = await api.pair(
        ip: uri.host,
        port: port,
        qrToken: qrToken,
        deviceLabel: label,
      );
      final normalized = creds.withResolvedHost(
        connectedIp: creds.ip,
        serverLanIp: qrLanIp,
      );
      await store.save(normalized);
      return normalized;
    } catch (e) {
      final canFallbackUsb =
          uri.host != '127.0.0.1' &&
          (e is SocketException || e is TimeoutException);
      if (canFallbackUsb) {
        try {
          final usbCreds = await api.pair(
            ip: '127.0.0.1',
            port: port,
            qrToken: qrToken,
            deviceLabel: label,
          );
          final normalized = usbCreds.withResolvedHost(
            connectedIp: '127.0.0.1',
            serverLanIp: qrLanIp,
          );
          await store.save(normalized);
          return normalized;
        } catch (_) {}
      }
      rethrow;
    }
  }

  /// Fetches PC state across saved host, USB loopback (127.0.0.1), PC LAN / Hotspot IPs, and /24 subnet.
  Future<(PairCredentials, SendMeStateSnapshot)> connectOrRecover(
    PairCredentials saved,
  ) async {
    String? usbError;
    String? lanIpTried = saved.preferredLanIp;
    String? lanError;

    // 1. Race fast priority candidates concurrently without waiting on dead/timed-out IPs.
    final fastTargets = <String>{
      if (saved.ip.isNotEmpty) saved.ip,
      '127.0.0.1',
      if (saved.preferredLanIp != null) saved.preferredLanIp!,
      ...saved.knownIps,
      '192.168.137.1',
    }.toList();

    final fastWinner = await _raceFastCandidates(saved, fastTargets);
    if (fastWinner.authError != null) {
      throw fastWinner.authError!;
    }
    if (fastWinner.hit != null) {
      final (hitIp, state) = fastWinner.hit!;
      final updated = saved.withResolvedHost(
        connectedIp: hitIp,
        serverLanIp: state.lanIp,
        resolvedDeviceName: state.deviceName,
      );
      await store.save(updated);
      return (updated, state);
    }

    usbError = fastWinner.usbError;
    lanIpTried = fastWinner.lanIpTried ?? saved.preferredLanIp;
    lanError = fastWinner.lanError;

    // 2. Race silent BLE beacon against /24 LAN sweep; return the instant either verifies
    //    `/api/state` and cancel remaining /24 batches immediately.
    final raced = await _raceBleAndLanSweep(saved);
    if (raced.authError != null) {
      throw raced.authError!;
    }
    if (raced.hit != null) {
      final (ip, state) = raced.hit!;
      final updated = saved.withResolvedHost(
        connectedIp: ip,
        serverLanIp: state.lanIp,
        resolvedDeviceName: state.deviceName,
      );
      await store.save(updated);
      return (updated, state);
    }

    throw SendMeConnectFailure(
      targetIp: saved.ip.isEmpty ? '127.0.0.1' : saved.ip,
      port: saved.port,
      deviceName: saved.deviceName,
      usbFailure: usbError,
      lanIp: lanIpTried,
      lanFailure: lanError,
    );
  }

  Future<
    ({
      (String, SendMeStateSnapshot)? hit,
      HttpException? authError,
      String? usbError,
      String? lanIpTried,
      String? lanError,
    })
  >
  _raceFastCandidates(PairCredentials saved, List<String> fastTargets) async {
    if (fastTargets.isEmpty) {
      return (
        hit: null,
        authError: null,
        usbError: null,
        lanIpTried: null,
        lanError: null,
      );
    }

    final completer =
        Completer<
          ({
            (String, SendMeStateSnapshot)? hit,
            HttpException? authError,
            String? usbError,
            String? lanIpTried,
            String? lanError,
          })
        >();
    final finished = List<bool>.filled(fastTargets.length, false);
    var remaining = fastTargets.length;
    var bestIdx = fastTargets.length;
    (String, SendMeStateSnapshot)? bestHit;
    HttpException? authError;
    String? usbError;
    String? lanIpTried = saved.preferredLanIp;
    String? lanError;
    Timer? graceTimer;

    void finishNow() {
      graceTimer?.cancel();
      graceTimer = null;
      if (completer.isCompleted) return;
      if (bestHit != null) {
        completer.complete((
          hit: bestHit,
          authError: null,
          usbError: usbError,
          lanIpTried: lanIpTried,
          lanError: lanError,
        ));
      } else {
        completer.complete((
          hit: null,
          authError: authError,
          usbError: usbError,
          lanIpTried: lanIpTried,
          lanError: lanError,
        ));
      }
    }

    bool higherPriorityStillPending() {
      for (var j = 0; j < bestIdx; j++) {
        if (!finished[j]) return true;
      }
      return false;
    }

    for (var i = 0; i < fastTargets.length; i++) {
      final ip = fastTargets[i];
      final candidate = saved.withResolvedHost(connectedIp: ip);
      unawaited(
        api
            .fetchState(candidate, timeout: const Duration(milliseconds: 1200))
            .then(
              (state) {
                finished[i] = true;
                remaining--;
                if (completer.isCompleted) return;
                if (i < bestIdx) {
                  bestIdx = i;
                  bestHit = (ip, state);
                }
                if (i == 0 || !higherPriorityStillPending() || remaining == 0) {
                  finishNow();
                } else {
                  graceTimer ??= Timer(
                    const Duration(milliseconds: 120),
                    finishNow,
                  );
                }
              },
              onError: (Object e) {
                finished[i] = true;
                remaining--;
                if (completer.isCompleted) return;
                if (e is HttpException && e.message == '401') {
                  authError ??= e;
                } else {
                  final errStr = e.toString();
                  if (ip == '127.0.0.1') {
                    usbError = errStr;
                  } else if (ip == saved.preferredLanIp || lanIpTried == null) {
                    lanIpTried = ip;
                    lanError ??= errStr;
                  }
                }
                if (remaining == 0 ||
                    (bestHit != null && !higherPriorityStillPending())) {
                  finishNow();
                }
              },
            ),
      );
    }

    return completer.future;
  }

  Future<({(String, SendMeStateSnapshot)? hit, HttpException? authError})>
  _raceBleAndLanSweep(PairCredentials saved) async {
    final completer =
        Completer<
          ({(String, SendMeStateSnapshot)? hit, HttpException? authError})
        >();
    var cancelled = false;
    var pendingBranches = 2;
    final probedIps = <String>{};
    HttpException? authError;

    void markBranchDone() {
      pendingBranches--;
      if (pendingBranches <= 0 && !completer.isCompleted) {
        completer.complete((hit: null, authError: authError));
      }
    }

    Future<void> probeCandidates(Iterable<String> ips) async {
      for (final ip in ips) {
        if (cancelled || completer.isCompleted) return;
        if (!probedIps.add(ip)) continue;
        final candidate = saved.withResolvedHost(connectedIp: ip);
        try {
          final state = await api.fetchState(
            candidate,
            timeout: const Duration(milliseconds: 1600),
          );
          if (!completer.isCompleted) {
            cancelled = true;
            completer.complete((hit: (ip, state), authError: null));
          }
          return;
        } on HttpException catch (e) {
          if (e.message == '401') {
            authError ??= e;
            cancelled = true;
            if (!completer.isCompleted) {
              completer.complete((hit: null, authError: authError));
            }
            return;
          }
        } catch (_) {}
      }
    }

    // Branch A: Silent BLE beacon listener (~2.6s burst, never blocks on /24 sweep).
    unawaited(
      platform
          .scanBleBeacons(silent: true)
          .then((hits) => probeCandidates(hits.map((b) => b.ip)))
          .catchError((_) {})
          .whenComplete(markBranchDone),
    );

    // Branch B: Unicast /24 TCP sweep (cancels between batches once BLE succeeds).
    unawaited(
      api
          .discoverLanHosts(port: saved.port, shouldCancel: () => cancelled)
          .then(
            (hosts) =>
                probeCandidates([...hosts.map((h) => h.ip), '127.0.0.1']),
          )
          .catchError((_) {})
          .whenComplete(markBranchDone),
    );

    return completer.future;
  }

  Future<SendMeStateSnapshot> fetchState(PairCredentials creds) =>
      api.fetchState(creds);

  Future<void> sendText(PairCredentials creds, String text) async {
    final label = await platform.getDeviceModel();
    await api.sendText(creds, text, deviceLabel: label);
  }

  Future<void> uploadFile({
    required PairCredentials creds,
    required LocalFileSelection file,
    required void Function(int sent, int total) onProgress,
  }) async {
    final label = await platform.getDeviceModel();
    if (file.kind == 'text' && file.textContent != null) {
      await api.sendText(creds, file.textContent!, deviceLabel: label);
      onProgress(file.size, file.size);
      return;
    }

    var local = file;
    var createdTemp = false;
    if (local.path.isEmpty) {
      final uri = local.uri;
      if (uri == null || uri.isEmpty) {
        throw StateError('No readable path or URI for ${file.name}');
      }
      local = await platform.materializeUri(uri, local.name);
      createdTemp = true;
    }

    try {
      await api.uploadFileStream(
        creds: creds,
        file: local,
        onProgress: onProgress,
        deviceLabel: label,
      );
      await platform.deleteCacheFile(local.path);
    } catch (_) {
      // Leave materialized cache intact only if created locally and delete on explicit cleanup or retry success.
      if (createdTemp && local.path.isNotEmpty) {
        // Keep for retry cleanly.
      }
      rethrow;
    }
  }

  Future<void> cleanupCacheFile(String path) => platform.deleteCacheFile(path);

  Future<bool> openSavedFile(String fileName) =>
      platform.openSavedFile(fileName);

  Future<String> downloadFile({
    required PairCredentials creds,
    required SharedFileItem file,
    required void Function(int read, int total) onProgress,
  }) async {
    final cacheDir = await platform.getCacheDir();
    final safeTemp =
        '$cacheDir/dl_${DateTime.now().millisecondsSinceEpoch}.tmp';
    try {
      await api.downloadToFile(
        creds: creds,
        file: file,
        destPath: safeTemp,
        onProgress: onProgress,
      );
      return await platform.saveToDownloads(safeTemp, file.name);
    } catch (e) {
      await platform.deleteCacheFile(safeTemp);
      rethrow;
    }
  }

  Future<WebSocket> openLiveSocket(
    PairCredentials creds, {
    required void Function() onStateChanged,
    required void Function(List<String> fileIds) onPushFiles,
    required void Function() onClosed,
  }) async {
    final label = await platform.getDeviceModel();
    final ws = await api.connectWebSocket(creds, deviceLabel: label);
    ws.listen(
      (event) {
        if (event is String) {
          try {
            final msg = jsonDecode(event);
            if (msg is Map && msg['type'] == 'state_changed') {
              onStateChanged();
            } else if (msg is Map && msg['type'] == 'push_files') {
              final rawIds = msg['file_ids'] as List<dynamic>? ?? const [];
              onPushFiles(rawIds.map((e) => e.toString()).toList());
            }
          } catch (_) {}
        }
      },
      onDone: onClosed,
      onError: (_) => onClosed(),
      cancelOnError: true,
    );
    return ws;
  }

  Future<String> getDeviceModel() => platform.getDeviceModel();

  Future<List<LocalFileSelection>> pickFiles() => platform.pickFiles();

  Future<List<LocalFileSelection>> pickMedia() => platform.pickMedia();

  Future<List<LocalFileSelection>> pickDirectory() => platform.pickDirectory();

  Future<List<InstalledAppInfo>> listInstalledApps() =>
      platform.listInstalledApps();

  Future<Uint8List?> getAppIcon(String packageName) =>
      platform.getAppIcon(packageName);

  Future<Map<String, dynamic>?> readClipboardPayload() =>
      platform.readClipboardPayload();

  Future<Map<String, String>?> scanOrbitalCloud() =>
      platform.scanOrbitalCloud();

  Future<Map<String, bool>> loadPreferences() async {
    try {
      final dir = await platform.getFilesDir();
      final f = File('$dir/orbitaldrop_prefs.json');
      if (!await f.exists()) return const {};
      final decoded = jsonDecode(await f.readAsString());
      if (decoded is Map<String, dynamic>) {
        return {
          if (decoded['auto_receive'] is bool)
            'auto_receive': decoded['auto_receive'] as bool,
          if (decoded['auto_switch_retrieve'] is bool)
            'auto_switch_retrieve': decoded['auto_switch_retrieve'] as bool,
          if (decoded['auto_clear_done'] is bool)
            'auto_clear_done': decoded['auto_clear_done'] as bool,
          if (decoded['instant_send'] is bool)
            'instant_send': decoded['instant_send'] as bool,
        };
      }
    } catch (_) {}
    return const {};
  }

  Future<void> savePreferences({
    required bool autoReceive,
    required bool autoSwitchRetrieve,
    required bool autoClearDone,
    required bool instantSend,
  }) async {
    try {
      final dir = await platform.getFilesDir();
      final f = File('$dir/orbitaldrop_prefs.json');
      await f.writeAsString(
        jsonEncode({
          'auto_receive': autoReceive,
          'auto_switch_retrieve': autoSwitchRetrieve,
          'auto_clear_done': autoClearDone,
          'instant_send': instantSend,
        }),
      );
    } catch (_) {}
  }

  Future<List<TransferHistoryEntry>> loadHistory() async {
    try {
      final dir = await platform.getFilesDir();
      final f = File('$dir/orbitaldrop_history.json');
      if (!await f.exists()) return const [];
      final decoded = jsonDecode(await f.readAsString());
      if (decoded is List) {
        return decoded
            .whereType<Map<String, dynamic>>()
            .map(TransferHistoryEntry.fromJson)
            .take(50)
            .toList();
      }
    } catch (_) {}
    return const [];
  }

  Future<void> saveHistory(List<TransferHistoryEntry> entries) async {
    try {
      final dir = await platform.getFilesDir();
      final f = File('$dir/orbitaldrop_history.json');
      final tmp = File('$dir/orbitaldrop_history.json.tmp');
      await tmp.writeAsString(
        jsonEncode(entries.take(50).map((e) => e.toJson()).toList()),
      );
      if (await f.exists()) {
        await f.delete();
      }
      await tmp.rename(f.path);
    } catch (_) {}
  }

  Future<SharedIncomingPayload?> consumeInitialShare() =>
      platform.consumeInitialShare();

  Stream<SharedIncomingPayload> shareStream() => platform.shareStream();
}
