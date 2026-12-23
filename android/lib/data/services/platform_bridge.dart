import 'dart:async';

import 'package:flutter/services.dart';

import '../../domain/models/sendme_models.dart';

/// Wraps the native Android MethodChannel/EventChannel for files, folders, downloads, and Share intents.
class PlatformBridge {
  static const MethodChannel _channel = MethodChannel(
    'com.ksmxtech.sendme/platform',
  );
  static const EventChannel _shareEvents = EventChannel(
    'com.ksmxtech.sendme/share_events',
  );

  Future<String> getFilesDir() async {
    final path = await _channel.invokeMethod<String>('getFilesDir');
    return path ?? '.';
  }

  Future<String> getCacheDir() async {
    final path = await _channel.invokeMethod<String>('getCacheDir');
    return path ?? '.';
  }

  Future<String> getDeviceModel() async {
    final name = await _channel.invokeMethod<String>('getDeviceModel');
    return (name != null && name.trim().isNotEmpty)
        ? name.trim()
        : 'Android Phone';
  }

  Future<List<LocalFileSelection>> pickFiles() async {
    final raw = await _channel.invokeMethod<List<dynamic>>('pickFiles');
    return _parseFileList(raw);
  }

  Future<List<LocalFileSelection>> pickMedia() async {
    final raw = await _channel.invokeMethod<List<dynamic>>('pickMedia');
    return _parseFileList(raw);
  }

  Future<List<LocalFileSelection>> pickDirectory() async {
    final raw = await _channel.invokeMethod<List<dynamic>>('pickDirectory');
    return _parseFileList(raw);
  }

  Future<List<InstalledAppInfo>> listInstalledApps() async {
    final raw = await _channel.invokeMethod<List<dynamic>>('listInstalledApps');
    if (raw == null) return const [];
    final out = <InstalledAppInfo>[];
    for (final entry in raw) {
      if (entry is Map) {
        final path = entry['path']?.toString() ?? '';
        if (path.isEmpty) continue;
        out.add(
          InstalledAppInfo(
            label: entry['label']?.toString() ?? 'App',
            packageName: entry['packageName']?.toString() ?? '',
            versionName: entry['versionName']?.toString() ?? '',
            path: path,
            size: (entry['size'] as num?)?.toInt() ?? 0,
          ),
        );
      }
    }
    return out;
  }

  Future<Uint8List?> getAppIcon(String packageName) async {
    try {
      return await _channel.invokeMethod<Uint8List>('getAppIcon', {
        'packageName': packageName,
      });
    } catch (_) {
      return null;
    }
  }

  Future<Map<String, dynamic>?> readClipboardPayload() async {
    final raw = await _channel.invokeMethod<Map<dynamic, dynamic>>(
      'readClipboardPayload',
    );
    if (raw == null) return null;
    return raw.map((k, v) => MapEntry(k.toString(), v));
  }

  Future<Map<String, String>?> scanOrbitalCloud() async {
    final raw = await _channel.invokeMethod<Map<dynamic, dynamic>>(
      'scanOrbitalCloud',
    );
    if (raw == null) return null;
    return raw.map((k, v) => MapEntry(k.toString(), v?.toString() ?? ''));
  }

  Future<LocalFileSelection> materializeUri(String uri, String name) async {
    final raw = await _channel.invokeMethod<Map<dynamic, dynamic>>(
      'materializeUri',
      {'uri': uri, 'name': name},
    );
    if (raw == null) {
      throw StateError('Failed to read content URI for $name');
    }
    return LocalFileSelection(
      path: raw['path']?.toString() ?? '',
      uri: raw['uri']?.toString() ?? uri,
      name: raw['name']?.toString() ?? name,
      size: (raw['size'] as num?)?.toInt() ?? 0,
      kind: raw['kind']?.toString() ?? 'file',
    );
  }

  Future<SharedIncomingPayload?> consumeInitialShare() async {
    final raw = await _channel.invokeMethod<Map<dynamic, dynamic>>(
      'consumeInitialShare',
    );
    if (raw == null) return null;
    return _parseSharePayload(raw);
  }

  Stream<SharedIncomingPayload> shareStream() {
    return _shareEvents.receiveBroadcastStream().map((event) {
      if (event is Map) {
        return _parseSharePayload(event);
      }
      return const SharedIncomingPayload(files: [], text: '');
    });
  }

  Future<String> saveToDownloads(String srcPath, String fileName) async {
    final saved = await _channel.invokeMethod<String>('saveToDownloads', {
      'srcPath': srcPath,
      'fileName': fileName,
    });
    return saved ?? fileName;
  }

  Future<bool> openSavedFile(String fileName) async {
    try {
      final ok = await _channel.invokeMethod<bool>('openSavedFile', {
        'fileName': fileName,
      });
      return ok ?? false;
    } catch (_) {
      return false;
    }
  }

  Future<bool> hasLocalNetworkPermission() async {
    try {
      final ok = await _channel.invokeMethod<bool>('hasLocalNetworkPermission');
      return ok ?? true;
    } catch (_) {
      return true;
    }
  }

  Future<bool> requestLocalNetworkPermission({
    bool allowSettingsFallback = false,
  }) async {
    try {
      final ok = await _channel.invokeMethod<bool>(
        'requestLocalNetworkPermission',
        {'allowSettingsFallback': allowSettingsFallback},
      );
      return ok ?? true;
    } catch (_) {
      return true;
    }
  }

  Future<List<BleBeaconHit>> scanBleBeacons({bool silent = false}) async {
    try {
      final raw = await _channel.invokeMethod<List<dynamic>>('scanBleBeacons', {
        'silent': silent,
      });
      if (raw == null) return const [];
      final out = <BleBeaconHit>[];
      for (final entry in raw) {
        if (entry is Map) {
          final ip = entry['ip']?.toString() ?? '';
          final port = (entry['port'] as num?)?.toInt() ?? 0;
          if (ip.isEmpty || port <= 0) continue;
          out.add(
            BleBeaconHit(
              ip: ip,
              port: port,
              nonce: entry['nonce']?.toString() ?? '',
              rssi: (entry['rssi'] as num?)?.toInt() ?? -100,
              hotspot: entry['hotspot'] == true,
            ),
          );
        }
      }
      return out;
    } catch (_) {
      return const [];
    }
  }

  Future<void> deleteCacheFile(String path) async {
    await _channel.invokeMethod<bool>('deleteCacheFile', {'path': path});
  }

  SharedIncomingPayload _parseSharePayload(Map<dynamic, dynamic> raw) {
    final files = _parseFileList(raw['files'] as List<dynamic>?);
    final text = raw['text']?.toString() ?? '';
    return SharedIncomingPayload(files: files, text: text);
  }

  List<LocalFileSelection> _parseFileList(List<dynamic>? raw) {
    if (raw == null) return const [];
    final out = <LocalFileSelection>[];
    for (final entry in raw) {
      if (entry is Map) {
        final path = entry['path']?.toString() ?? '';
        final uri = entry['uri']?.toString();
        final name = entry['name']?.toString() ?? 'file';
        final size = (entry['size'] as num?)?.toInt() ?? 0;
        final kind = entry['kind']?.toString() ?? 'file';
        if (path.isNotEmpty || (uri != null && uri.isNotEmpty)) {
          out.add(
            LocalFileSelection(
              path: path,
              uri: uri,
              name: name,
              size: size,
              kind: kind,
            ),
          );
        }
      }
    }
    return out;
  }
}
