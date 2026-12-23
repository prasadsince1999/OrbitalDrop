import 'dart:async';
import 'dart:convert';
import 'dart:io';

import '../../domain/models/sendme_models.dart';

/// Stateless HTTP, WebSocket, and TCP subnet discovery client for SendMe desktop hosts.
class SendMeApiService {
  static const int defaultPort = 54321;

  /// Creates an HTTP client that always connects directly on LAN/USB (never hijacked by VPN/system proxies).
  HttpClient _directClient(Duration timeout) {
    return HttpClient()
      ..connectionTimeout = timeout
      ..findProxy = (_) => 'DIRECT';
  }

  /// Strips query secrets (`?token=...`) before surfacing network errors to the UI.
  String _scrubError(Object err) {
    return err.toString().replaceAll(RegExp(r'token=[^&\s)]+'), 'token=***');
  }

  /// Probes USB loopback (127.0.0.1 via adb reverse) plus all /24 Wi-Fi/LAN subnets.
  /// Stops starting new batches immediately once [shouldCancel] returns true.
  Future<List<DiscoveredHost>> discoverLanHosts({
    int port = defaultPort,
    bool Function()? shouldCancel,
  }) async {
    final found = <DiscoveredHost>[];
    if (shouldCancel?.call() == true) return found;
    final usbHost = await probeHost('127.0.0.1', port: port);
    if (usbHost != null) {
      found.add(
        DiscoveredHost(
          ip: usbHost.ip,
          port: usbHost.port,
          deviceName: '${usbHost.deviceName} (USB)',
          version: usbHost.version,
        ),
      );
    }
    if (shouldCancel?.call() == true) return found;

    final localNet = await _localNetworkInfo();
    if (localNet.prefixes.isEmpty) return found;

    final candidateIps = <String>[];
    for (final prefix in localNet.prefixes) {
      for (var last = 1; last <= 254; last++) {
        final ip = '$prefix.$last';
        if (!localNet.selfIps.contains(ip)) {
          candidateIps.add(ip);
        }
      }
    }

    const batchSize = 24;
    for (var i = 0; i < candidateIps.length; i += batchSize) {
      if (shouldCancel?.call() == true) break;
      final end = (i + batchSize).clamp(0, candidateIps.length);
      final batch = candidateIps.sublist(i, end);
      final results = await Future.wait(
        batch.map((ip) => probeHost(ip, port: port)),
      );
      for (final h in results) {
        if (h != null) found.add(h);
      }
    }
    return found;
  }

  /// Checks whether a specific IP:port is an active SendMe server.
  Future<DiscoveredHost?> probeHost(String ip, {int port = defaultPort}) async {
    Socket? sock;
    try {
      sock = await Socket.connect(
        ip,
        port,
        timeout: const Duration(milliseconds: 900),
      );
      sock.destroy();
    } catch (_) {
      return null;
    }

    final client = _directClient(const Duration(seconds: 2));
    try {
      final req = await client.getUrl(Uri.parse('http://$ip:$port/api/health'));
      req.followRedirects = false;
      final resp = await req.close().timeout(const Duration(seconds: 2));
      if (resp.statusCode != 200) return null;
      final body = await resp.transform(utf8.decoder).join();
      final decoded = jsonDecode(body);
      if (decoded is Map<String, dynamic> &&
          (decoded['app'] == 'OrbitalDrop' ||
              decoded['app'] == 'SendMe' ||
              decoded['legacy_app'] == 'SendMe')) {
        return DiscoveredHost(
          ip: ip,
          port: (decoded['port'] as num?)?.toInt() ?? port,
          deviceName: decoded['device_name'] as String? ?? 'Windows PC',
          version: decoded['version'] as String? ?? '0.1.0',
        );
      }
    } catch (_) {
      return null;
    } finally {
      client.close(force: true);
    }
    return null;
  }

  Future<PairCredentials> pair({
    required String ip,
    required int port,
    String? pin,
    String? qrToken,
    String deviceLabel = 'Android Phone',
  }) async {
    final client = _directClient(const Duration(seconds: 5));
    try {
      final req = await client.postUrl(Uri.parse('http://$ip:$port/api/pair'));
      req.followRedirects = false;
      req.headers.contentType = ContentType.json;
      req.write(
        jsonEncode({
          if (pin != null) 'pin': pin.trim(),
          if (qrToken != null) 'qr_token': qrToken.trim(),
          'device_label': deviceLabel,
        }),
      );
      final resp = await req.close();
      final body = await resp.transform(utf8.decoder).join();
      if (resp.statusCode != 200) {
        throw HttpException(
          body.isEmpty ? 'Pairing rejected (${resp.statusCode})' : body,
        );
      }
      final json = jsonDecode(body) as Map<String, dynamic>;
      return PairCredentials(
        ip: ip,
        port: port,
        token: json['token'] as String,
        deviceName: json['device_name'] as String? ?? 'Windows PC',
      );
    } finally {
      client.close(force: true);
    }
  }

  Future<SendMeStateSnapshot> fetchState(
    PairCredentials creds, {
    Duration timeout = const Duration(seconds: 5),
  }) async {
    final client = _directClient(timeout);
    try {
      final req = await client
          .getUrl(Uri.parse('${creds.baseUrl}/api/state'))
          .timeout(timeout);
      req.followRedirects = false;
      req.headers.set('Authorization', 'Bearer ${creds.token}');
      final resp = await req.close().timeout(timeout);
      if (resp.statusCode == 401) {
        throw const HttpException('401');
      }
      if (resp.statusCode != 200) {
        throw HttpException('HTTP ${resp.statusCode}');
      }
      final body = await resp.transform(utf8.decoder).join().timeout(timeout);
      return SendMeStateSnapshot.fromJson(
        jsonDecode(body) as Map<String, dynamic>,
      );
    } finally {
      client.close(force: true);
    }
  }

  Future<void> sendText(
    PairCredentials creds,
    String text, {
    String? deviceLabel,
  }) async {
    final client = _directClient(const Duration(seconds: 5));
    try {
      final req = await client.postUrl(Uri.parse('${creds.baseUrl}/api/text'));
      req.followRedirects = false;
      req.headers.set('Authorization', 'Bearer ${creds.token}');
      if (deviceLabel != null && deviceLabel.trim().isNotEmpty) {
        req.headers.set('X-Device-Label', deviceLabel.trim());
      }
      req.headers.contentType = ContentType.json;
      req.write(jsonEncode({'text': text}));
      final resp = await req.close();
      await resp.drain<void>();
      if (resp.statusCode == 401) throw const HttpException('401');
      if (resp.statusCode < 200 || resp.statusCode >= 300) {
        throw HttpException('Send text failed (${resp.statusCode})');
      }
    } finally {
      client.close(force: true);
    }
  }

  Future<void> uploadFileStream({
    required PairCredentials creds,
    required LocalFileSelection file,
    required void Function(int bytesSent, int totalBytes) onProgress,
    String? deviceLabel,
  }) async {
    final ioFile = File(file.path);
    final total = await ioFile.length();
    final client = _directClient(const Duration(seconds: 8));
    try {
      final devParam = (deviceLabel != null && deviceLabel.trim().isNotEmpty)
          ? '&device=${Uri.encodeQueryComponent(deviceLabel.trim())}'
          : '';
      final uri = Uri.parse(
        '${creds.baseUrl}/api/upload-raw?name=${Uri.encodeQueryComponent(file.name)}&size=$total$devParam',
      );
      final req = await client.postUrl(uri);
      req.followRedirects = false;
      req.headers.set('Authorization', 'Bearer ${creds.token}');
      if (deviceLabel != null && deviceLabel.trim().isNotEmpty) {
        req.headers.set('X-Device-Label', deviceLabel.trim());
      }
      req.contentLength = total;

      var sent = 0;
      var unflushed = 0;
      var lastEmit = DateTime.fromMillisecondsSinceEpoch(0);
      if (total == 0) {
        onProgress(0, 0);
      } else {
        await for (final chunk in ioFile.openRead()) {
          req.add(chunk);
          sent += chunk.length;
          unflushed += chunk.length;
          if (unflushed >= 1024 * 1024) {
            await req.flush().timeout(const Duration(seconds: 20));
            unflushed = 0;
          }
          final now = DateTime.now();
          if (now.difference(lastEmit).inMilliseconds >= 80 || sent == total) {
            onProgress(sent, total);
            lastEmit = now;
          }
        }
      }
      final resp = await req.close().timeout(const Duration(seconds: 30));
      final body = await resp.transform(utf8.decoder).join();
      if (resp.statusCode == 401) throw const HttpException('401');
      if (resp.statusCode < 200 || resp.statusCode >= 300) {
        throw HttpException(
          body.isNotEmpty
              ? 'Upload failed (${resp.statusCode}): ${_scrubError(body)}'
              : 'Upload failed (${resp.statusCode})',
        );
      }
      if (body.trim().isNotEmpty) {
        try {
          final json = jsonDecode(body);
          if (json is Map<String, dynamic>) {
            final receivedBytes = (json['bytes'] as num?)?.toInt();
            if (receivedBytes != null && total > 0 && receivedBytes != total) {
              throw HttpException(
                'Integrity mismatch: sent $total bytes, host wrote $receivedBytes',
              );
            }
          }
        } on FormatException {
          // Ignore non-JSON bodies from older compatible hosts.
        }
      }
    } finally {
      client.close(force: true);
    }
  }

  Future<void> downloadToFile({
    required PairCredentials creds,
    required SharedFileItem file,
    required String destPath,
    required void Function(int bytesRead, int totalBytes) onProgress,
  }) async {
    final client = _directClient(const Duration(seconds: 8));
    final partFile = File('$destPath.part');
    IOSink? sink;
    var committed = false;
    try {
      final req = await client.getUrl(
        Uri.parse(
          '${creds.baseUrl}/api/download/${Uri.encodeComponent(file.id)}',
        ),
      );
      req.followRedirects = false;
      req.headers.set('Authorization', 'Bearer ${creds.token}');
      final resp = await req.close().timeout(const Duration(seconds: 20));
      if (resp.statusCode == 401) throw const HttpException('401');
      if (resp.statusCode != 200) {
        throw HttpException('Download failed (${resp.statusCode})');
      }
      final total = resp.contentLength >= 0 ? resp.contentLength : file.size;
      sink = partFile.openWrite();
      var done = 0;
      var lastEmit = DateTime.fromMillisecondsSinceEpoch(0);
      await for (final chunk in resp.timeout(const Duration(seconds: 20))) {
        sink.add(chunk);
        done += chunk.length;
        final now = DateTime.now();
        if (now.difference(lastEmit).inMilliseconds >= 80 || done >= total) {
          onProgress(done, total);
          lastEmit = now;
        }
      }
      if (total > 0 && done != total) {
        throw HttpException('Truncated download ($done / $total bytes)');
      }
      await sink.flush();
      await sink.close();
      sink = null;
      await partFile.rename(destPath);
      committed = true;
    } catch (e) {
      if (e is HttpException) {
        if (e.message.contains('token=')) {
          throw HttpException(_scrubError(e.message));
        }
        rethrow;
      }
      throw HttpException(_scrubError(e));
    } finally {
      await sink?.close();
      if (!committed) {
        try {
          if (await partFile.exists()) await partFile.delete();
        } catch (_) {}
      }
      client.close(force: true);
    }
  }

  Future<WebSocket> connectWebSocket(
    PairCredentials creds, {
    String deviceLabel = 'Android Phone',
  }) async {
    final client = _directClient(const Duration(seconds: 8));
    final uri =
        'ws://${creds.ip}:${creds.port}/api/ws?token=${Uri.encodeQueryComponent(creds.token)}&device=${Uri.encodeQueryComponent(deviceLabel)}';
    try {
      final ws = await WebSocket.connect(uri, customClient: client);
      ws.pingInterval = const Duration(seconds: 10);
      return ws;
    } catch (e) {
      client.close(force: true);
      throw WebSocketException(_scrubError(e));
    }
  }

  Future<({List<String> prefixes, Set<String> selfIps})>
  _localNetworkInfo() async {
    try {
      final ifaces = await NetworkInterface.list(
        includeLoopback: false,
        type: InternetAddressType.IPv4,
      );
      final prefixes = <String>{};
      final selfIps = <String>{};
      for (final iface in ifaces) {
        for (final addr in iface.addresses) {
          final ip = addr.address;
          selfIps.add(ip);
          final parts = ip.split('.');
          if (parts.length != 4) continue;
          final o0 = int.tryParse(parts[0]) ?? 0;
          final o1 = int.tryParse(parts[1]) ?? 0;
          final isPrivate =
              o0 == 192 && o1 == 168 ||
              o0 == 10 ||
              (o0 == 172 && o1 >= 16 && o1 <= 31);
          if (isPrivate) {
            prefixes.add('${parts[0]}.${parts[1]}.${parts[2]}');
          }
        }
      }
      return (prefixes: prefixes.toList(), selfIps: selfIps);
    } catch (_) {
      return (prefixes: const <String>[], selfIps: const <String>{});
    }
  }
}
