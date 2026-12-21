import 'dart:convert';
import 'dart:io';

import '../../domain/models/sendme_models.dart';
import 'platform_bridge.dart';

/// Persists paired OrbitalDrop host credentials (migrating legacy SendMe credentials seamlessly).
class CredentialsStore {
  CredentialsStore({required this.platformBridge});

  final PlatformBridge platformBridge;

  Future<File> _file() async {
    final dir = await platformBridge.getFilesDir();
    return File('$dir/orbitaldrop_credentials.json');
  }

  Future<File> _legacyFile() async {
    final dir = await platformBridge.getFilesDir();
    return File('$dir/sendme_credentials.json');
  }

  Future<PairCredentials?> load() async {
    final primary = await _file();
    final backup = File('${primary.path}.bak');
    for (final candidate in [primary, backup, await _legacyFile()]) {
      try {
        if (!await candidate.exists()) continue;
        final raw = await candidate.readAsString();
        final decoded = jsonDecode(raw);
        if (decoded is Map<String, dynamic>) {
          final creds = PairCredentials.fromJson(decoded);
          if (creds.ip.isNotEmpty && creds.token.isNotEmpty) {
            return creds;
          }
        }
      } catch (_) {}
    }
    return null;
  }

  Future<void> save(PairCredentials creds) async {
    final f = await _file();
    final tmp = File('${f.path}.tmp');
    final bak = File('${f.path}.bak');
    await tmp.writeAsString(jsonEncode(creds.toJson()));
    if (await f.exists()) {
      try {
        await f.copy(bak.path);
      } catch (_) {}
    }
    await tmp.rename(f.path);
  }

  Future<void> clear() async {
    final primary = await _file();
    for (final candidate in [
      primary,
      File('${primary.path}.bak'),
      File('${primary.path}.tmp'),
      await _legacyFile(),
    ]) {
      try {
        if (await candidate.exists()) {
          await candidate.delete();
        }
      } catch (_) {}
    }
  }
}
