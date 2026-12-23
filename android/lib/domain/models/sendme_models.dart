// Immutable domain models for the SendMe Android companion client.

enum HomeTab { receive, send, settings }

class DiscoveredHost {
  const DiscoveredHost({
    required this.ip,
    required this.port,
    required this.deviceName,
    required this.version,
    this.viaBle = false,
  });

  final String ip;
  final int port;
  final String deviceName;
  final String version;
  final bool viaBle;

  String get baseUrl => 'http://$ip:$port';
}

class BleBeaconHit {
  const BleBeaconHit({
    required this.ip,
    required this.port,
    required this.nonce,
    required this.rssi,
    this.hotspot = false,
  });

  final String ip;
  final int port;
  final String nonce;
  final int rssi;
  final bool hotspot;
}

class PairCredentials {
  const PairCredentials({
    required this.ip,
    required this.port,
    required this.token,
    required this.deviceName,
    this.lanIp,
    this.knownIps = const [],
  });

  final String ip;
  final int port;
  final String token;
  final String deviceName;
  final String? lanIp;
  final List<String> knownIps;

  String get baseUrl => 'http://$ip:$port';

  bool get isUsbBridge => ip == '127.0.0.1';

  String? get preferredLanIp {
    if (lanIp != null && lanIp!.isNotEmpty && lanIp != '127.0.0.1') {
      return lanIp;
    }
    if (ip.isNotEmpty && ip != '127.0.0.1') {
      return ip;
    }
    return null;
  }

  PairCredentials withResolvedHost({
    required String connectedIp,
    String? serverLanIp,
    String? resolvedDeviceName,
  }) {
    final validServerLan =
        (serverLanIp != null &&
            serverLanIp.isNotEmpty &&
            serverLanIp != '127.0.0.1')
        ? serverLanIp
        : null;
    final nextLanIp = connectedIp != '127.0.0.1'
        ? connectedIp
        : (validServerLan ?? preferredLanIp);

    final merged = <String>{
      ?nextLanIp,
      ?validServerLan,
      ...knownIps.where((e) => e.isNotEmpty && e != '127.0.0.1'),
    }.take(5).toList();

    return PairCredentials(
      ip: connectedIp,
      port: port,
      token: token,
      deviceName: (resolvedDeviceName != null && resolvedDeviceName.isNotEmpty)
          ? resolvedDeviceName
          : deviceName,
      lanIp: nextLanIp,
      knownIps: merged,
    );
  }

  Map<String, dynamic> toJson() => {
    'ip': ip,
    'port': port,
    'token': token,
    'device_name': deviceName,
    if (preferredLanIp != null) 'lan_ip': preferredLanIp,
    if (knownIps.isNotEmpty) 'known_ips': knownIps,
  };

  factory PairCredentials.fromJson(Map<String, dynamic> json) {
    final ip = json['ip'] as String? ?? '';
    final rawLan = json['lan_ip'] as String?;
    final rawKnown = (json['known_ips'] as List<dynamic>? ?? const [])
        .map((e) => e.toString())
        .where((e) => e.isNotEmpty && e != '127.0.0.1')
        .toList();
    final lanIp = (rawLan != null && rawLan.isNotEmpty && rawLan != '127.0.0.1')
        ? rawLan
        : (ip.isNotEmpty && ip != '127.0.0.1' ? ip : null);

    return PairCredentials(
      ip: ip,
      port: (json['port'] as num?)?.toInt() ?? 54321,
      token: json['token'] as String? ?? '',
      deviceName: json['device_name'] as String? ?? 'Windows PC',
      lanIp: lanIp,
      knownIps: rawKnown,
    );
  }
}

enum OrbitalStage { staged, orbit, deploy, returning }

OrbitalStage orbitalStageFromProgress({
  required double progress,
  required bool active,
  bool completedPulse = false,
}) {
  if (active) {
    if (progress < 0.16) return OrbitalStage.staged;
    if (progress < 0.50) return OrbitalStage.orbit;
    if (progress < 0.76) return OrbitalStage.deploy;
    return OrbitalStage.returning;
  }
  return completedPulse ? OrbitalStage.returning : OrbitalStage.staged;
}

class SendMeConnectFailure implements Exception {
  const SendMeConnectFailure({
    required this.targetIp,
    required this.port,
    required this.deviceName,
    this.usbFailure,
    this.lanIp,
    this.lanFailure,
  });

  final String targetIp;
  final int port;
  final String deviceName;
  final String? usbFailure;
  final String? lanIp;
  final String? lanFailure;

  static bool _looksBlockedOrUnreachable(String msg) {
    return msg.contains('errno = 113') ||
        msg.contains('No route to host') ||
        msg.contains('errno = 101') ||
        msg.contains('Network is unreachable') ||
        msg.contains('timed out') ||
        msg.contains('TimeoutException');
  }

  String get userMessage {
    final hasLanIsolation =
        lanIp != null &&
        lanFailure != null &&
        _looksBlockedOrUnreachable(lanFailure!);
    if (hasLanIsolation) {
      return 'Wi-Fi to $lanIp:$port is blocked (router AP Isolation) and USB bridge is offline. Connect USB cable or enable Direct PC Hotspot in Windows OrbitalDrop.';
    }
    if (targetIp == '127.0.0.1' && lanIp == null) {
      return 'USB bridge at 127.0.0.1:$port is offline. Ensure OrbitalDrop is open on Windows and USB debugging or Wi-Fi is connected.';
    }
    if (lanFailure != null &&
        (lanFailure!.contains('errno = 111') ||
            lanFailure!.contains('Connection refused'))) {
      return 'OrbitalDrop on $deviceName ($targetIp:$port) refused connection. Ensure OrbitalDrop is open on Windows.';
    }
    return 'Waiting for $deviceName (USB & Wi-Fi offline). Ensure OrbitalDrop is open on Windows.';
  }

  @override
  String toString() => userMessage;
}

class InstalledAppInfo {
  const InstalledAppInfo({
    required this.label,
    required this.packageName,
    required this.versionName,
    required this.path,
    required this.size,
  });

  final String label;
  final String packageName;
  final String versionName;
  final String path;
  final int size;

  String get apkFileName {
    final safeLabel = label
        .replaceAll(RegExp(r'[^a-zA-Z0-9._-]+'), '_')
        .replaceAll(RegExp(r'^_+|_+$'), '');
    final base = safeLabel.isEmpty ? packageName : safeLabel;
    return versionName.isNotEmpty ? '${base}_$versionName.apk' : '$base.apk';
  }
}

class LocalFileSelection {
  const LocalFileSelection({
    required this.path,
    required this.name,
    required this.size,
    this.uri,
    this.kind = 'file',
    this.textContent,
  });

  final String path;
  final String? uri;
  final String name;
  final int size;
  final String kind;
  final String? textContent;

  String get uniqueKey => uri?.isNotEmpty == true
      ? uri!
      : (path.isNotEmpty ? path : '$name:$size:$textContent');

  LocalFileSelection copyWith({String? path, int? size}) => LocalFileSelection(
    path: path ?? this.path,
    uri: uri,
    name: name,
    size: size ?? this.size,
    kind: kind,
    textContent: textContent,
  );
}

class SharedIncomingPayload {
  const SharedIncomingPayload({required this.files, required this.text});

  final List<LocalFileSelection> files;
  final String text;
}

class SharedFileItem {
  const SharedFileItem({
    required this.id,
    required this.name,
    required this.size,
    required this.addedAt,
  });

  final String id;
  final String name;
  final int size;
  final String addedAt;

  factory SharedFileItem.fromJson(Map<String, dynamic> json) => SharedFileItem(
    id: json['id'] as String? ?? '',
    name: json['name'] as String? ?? 'file',
    size: (json['size'] as num?)?.toInt() ?? 0,
    addedAt: json['added_at'] as String? ?? '',
  );
}

class ReceivedFileItem {
  const ReceivedFileItem({
    required this.id,
    required this.name,
    required this.size,
    required this.receivedAt,
    this.sourceDevice = '',
  });

  final String id;
  final String name;
  final int size;
  final String receivedAt;
  final String sourceDevice;

  factory ReceivedFileItem.fromJson(Map<String, dynamic> json) =>
      ReceivedFileItem(
        id: json['id'] as String? ?? '',
        name: json['name'] as String? ?? 'file',
        size: (json['size'] as num?)?.toInt() ?? 0,
        receivedAt: json['received_at'] as String? ?? '',
        sourceDevice:
            (json['source_device'] as String?) ??
            (json['from_ip'] as String?) ??
            '',
      );
}

class TextSnippetItem {
  const TextSnippetItem({
    required this.id,
    required this.from,
    required this.text,
    required this.createdAt,
  });

  final String id;
  final String from;
  final String text;
  final String createdAt;

  factory TextSnippetItem.fromJson(Map<String, dynamic> json) =>
      TextSnippetItem(
        id: json['id'] as String? ?? '',
        from: json['from'] as String? ?? '',
        text: json['text'] as String? ?? '',
        createdAt: json['created_at'] as String? ?? '',
      );
}

class SendMeStateSnapshot {
  const SendMeStateSnapshot({
    required this.deviceName,
    required this.lanIp,
    required this.port,
    required this.offeredFiles,
    required this.receivedFiles,
    required this.messages,
  });

  final String deviceName;
  final String lanIp;
  final int port;
  final List<SharedFileItem> offeredFiles;
  final List<ReceivedFileItem> receivedFiles;
  final List<TextSnippetItem> messages;

  factory SendMeStateSnapshot.fromJson(Map<String, dynamic> json) {
    final offeredRaw = json['offered_files'] as List<dynamic>? ?? const [];
    final recvRaw = json['received_files'] as List<dynamic>? ?? const [];
    final msgsRaw = json['messages'] as List<dynamic>? ?? const [];

    return SendMeStateSnapshot(
      deviceName: json['device_name'] as String? ?? 'Windows PC',
      lanIp: json['lan_ip'] as String? ?? '',
      port: (json['port'] as num?)?.toInt() ?? 54321,
      offeredFiles: offeredRaw
          .whereType<Map<String, dynamic>>()
          .map(SharedFileItem.fromJson)
          .toList(),
      receivedFiles: recvRaw
          .whereType<Map<String, dynamic>>()
          .map(ReceivedFileItem.fromJson)
          .toList(),
      messages: msgsRaw
          .whereType<Map<String, dynamic>>()
          .map(TextSnippetItem.fromJson)
          .toList(),
    );
  }
}

class TransferTaskStatus {
  const TransferTaskStatus({
    required this.id,
    required this.name,
    required this.totalBytes,
    required this.bytesDone,
    required this.isUpload,
    this.localFile,
    this.sharedFile,
    this.error,
    this.completed = false,
    this.startedAt,
    this.bytesPerSec = 0.0,
    this.etaSecs,
  });

  final String id;
  final String name;
  final int totalBytes;
  final int bytesDone;
  final bool isUpload;
  final LocalFileSelection? localFile;
  final SharedFileItem? sharedFile;
  final String? error;
  final bool completed;
  final DateTime? startedAt;
  final double bytesPerSec;
  final int? etaSecs;

  double get progress => totalBytes > 0
      ? (bytesDone / totalBytes).clamp(0.0, 1.0)
      : (completed ? 1.0 : 0.0);

  TransferTaskStatus copyWith({
    int? bytesDone,
    String? error,
    bool clearError = false,
    bool? completed,
    DateTime? startedAt,
    double? bytesPerSec,
    int? etaSecs,
    bool clearEta = false,
  }) => TransferTaskStatus(
    id: id,
    name: name,
    totalBytes: totalBytes,
    bytesDone: bytesDone ?? this.bytesDone,
    isUpload: isUpload,
    localFile: localFile,
    sharedFile: sharedFile,
    error: clearError ? null : (error ?? this.error),
    completed: completed ?? this.completed,
    startedAt: startedAt ?? this.startedAt,
    bytesPerSec: bytesPerSec ?? this.bytesPerSec,
    etaSecs: clearEta ? null : (etaSecs ?? this.etaSecs),
  );
}

String formatBytes(int bytes) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  var val = bytes.toDouble();
  var idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return idx == 0 ? '$bytes B' : '${val.toStringAsFixed(1)} ${units[idx]}';
}

String formatRate(double bytesPerSec) {
  if (bytesPerSec <= 0 || !bytesPerSec.isFinite) return '—';
  return '${formatBytes(bytesPerSec.round())}/s';
}

String formatEta(int? secs) {
  if (secs == null || secs < 0) return '—';
  final m = secs ~/ 60;
  final s = secs % 60;
  return '${m.toString().padLeft(2, '0')}:${s.toString().padLeft(2, '0')}';
}

String shortNodeLabel(String raw, {int maxChars = 7}) {
  final trimmed = raw.trim();
  if (trimmed.isEmpty) return 'NODE';
  final parts = trimmed.split(RegExp(r'\s+'));
  final token = parts.last;
  if (token.length <= maxChars) return token;
  return token.substring(0, maxChars);
}

enum OrbitalPlanetKind { earth, moon, mars, europa, titan }

const List<String> _kPeerPlanetPool = [
  'LUNA-1',
  'MARS-2',
  'EUROPA-3',
  'TITAN-4',
  'CERES-5',
  'PHOBOS-6',
  'VENUS-7',
  'CALLISTO-8',
];

const List<String> _kKnownPlanetPrefixes = [
  'TERRA',
  'LUNA',
  'MARS',
  'EUROPA',
  'TITAN',
  'CERES',
  'PHOBOS',
  'VENUS',
  'CALLISTO',
  'IO',
  'ORION',
  'VEGA',
  'ATLAS',
];

/// Maps raw device models or hostnames to cohesive Solar System mission callsigns.
/// Desktop home hosts default to `TERRA-1` (Earth ocean recovery); mobile peers map
/// deterministically to lunar/planetary callsigns so badges never flicker between frames.
String orbitalPlanetCallsign(String raw, {bool isHostEarth = false}) {
  final upper = raw.trim().toUpperCase();
  if (upper.isNotEmpty) {
    final token = upper.split(RegExp(r'\s+')).last;
    for (final prefix in _kKnownPlanetPrefixes) {
      if (token == prefix || token.startsWith('$prefix-')) {
        return token.length > 8 ? token.substring(0, 8) : token;
      }
    }
  }
  if (isHostEarth) return 'TERRA-1';
  if (upper.isEmpty || upper == 'ANDROID PHONE' || upper == 'PHONE') {
    return 'LUNA-1';
  }
  // Deterministic FNV-1a hash so the same device always keeps the same planetary callsign.
  var h = 2166136261;
  for (final unit in upper.codeUnits) {
    h ^= unit;
    h = (h * 16777619) & 0xFFFFFFFF;
  }
  return _kPeerPlanetPool[h % _kPeerPlanetPool.length];
}

OrbitalPlanetKind orbitalPlanetKind(String callsign) {
  final u = callsign.toUpperCase();
  if (u.startsWith('TERRA')) return OrbitalPlanetKind.earth;
  if (u.startsWith('MARS')) return OrbitalPlanetKind.mars;
  if (u.startsWith('EUROPA') || u.startsWith('CALLISTO')) {
    return OrbitalPlanetKind.europa;
  }
  if (u.startsWith('TITAN') || u.startsWith('VENUS')) {
    return OrbitalPlanetKind.titan;
  }
  return OrbitalPlanetKind.moon;
}

class TransferHistoryEntry {
  const TransferHistoryEntry({
    required this.id,
    required this.direction,
    required this.name,
    required this.size,
    required this.peer,
    required this.at,
  });

  final String id;
  final String direction; // 'rx' or 'tx'
  final String name;
  final int size;
  final String peer;
  final String at;

  Map<String, dynamic> toJson() => {
    'id': id,
    'direction': direction,
    'name': name,
    'size': size,
    'peer': peer,
    'at': at,
  };

  factory TransferHistoryEntry.fromJson(Map<String, dynamic> json) =>
      TransferHistoryEntry(
        id: json['id']?.toString() ?? '',
        direction: json['direction']?.toString() ?? 'rx',
        name: json['name']?.toString() ?? 'payload',
        size: (json['size'] as num?)?.toInt() ?? 0,
        peer: json['peer']?.toString() ?? 'PEER',
        at: json['at']?.toString() ?? '',
      );
}
