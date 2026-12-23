import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';

import '../../../../data/repositories/sendme_repository.dart';
import '../../../../domain/models/sendme_models.dart';

enum ConnectionPhase { initializing, unpaired, connecting, connected, offline }

/// Coordinates 3-tab navigation (Receive / Send / Settings), LocalSend-style
/// file staging & session transfers, QR/PIN pairing, and live WebSocket sync.
class SendMeViewModel extends ChangeNotifier with WidgetsBindingObserver {
  SendMeViewModel({required SendMeRepository repository}) : _repo = repository;

  final SendMeRepository _repo;

  HomeTab _currentTab = HomeTab.send;
  HomeTab get currentTab => _currentTab;

  ConnectionPhase _phase = ConnectionPhase.initializing;
  ConnectionPhase get phase => _phase;

  String _localDeviceName = 'MOBILE';
  String get localDeviceName => _localDeviceName;

  List<DiscoveredHost> _discovered = const [];
  List<DiscoveredHost> get discovered => _discovered;

  bool _scanning = false;
  bool get scanning => _scanning;

  PairCredentials? _creds;
  PairCredentials? get creds => _creds;

  SendMeStateSnapshot? _snapshot;
  SendMeStateSnapshot? get snapshot => _snapshot;

  final List<LocalFileSelection> _selectedFiles = [];
  List<LocalFileSelection> get selectedFiles =>
      List.unmodifiable(_selectedFiles);

  int get totalSelectedBytes =>
      _selectedFiles.fold(0, (sum, item) => sum + item.size);

  final List<TransferTaskStatus> _transfers = [];
  List<TransferTaskStatus> get transfers => List.unmodifiable(_transfers);

  final Set<String> _autoDownloadedIds = <String>{};
  final Set<String> _dismissedMessageIds = <String>{};
  final Set<String> _dismissedOfferedIds = <String>{};
  final Set<String> _knownOfferedIds = <String>{};
  final List<TransferHistoryEntry> _history = [];
  List<TransferHistoryEntry> get history => List.unmodifiable(_history);

  bool _sending = false;
  bool get sending => _sending;

  bool _instantSend = false;
  bool get instantSend => _instantSend;

  // First-time default OFF so new users experience the incoming payload -> ACCEPT -> landing flow.
  bool _autoReceive = false;
  bool get autoReceive => _autoReceive;

  bool _autoSwitchRetrieve = true;
  bool get autoSwitchRetrieve => _autoSwitchRetrieve;

  bool _autoClearDone = true;
  bool get autoClearDone => _autoClearDone;

  String? _statusMessage;
  String? get statusMessage => _statusMessage;

  String? _errorMessage;
  String? get errorMessage => _errorMessage;

  String? _offlineReason;
  String? get offlineReason => _offlineReason;

  bool _reconnectingNow = false;
  bool get reconnectingNow => _reconnectingNow;

  bool _localNetworkDenied = false;
  bool get localNetworkDenied => _localNetworkDenied;
  bool _promptedLocalNetwork = false;

  bool _isDarkTheme = true;
  bool get isDarkTheme => _isDarkTheme;

  bool _launchCompletedPulse = false;
  Timer? _pulseTimer;
  Timer? _statusTimer;
  int _launchPulseCount = 0;
  int get launchPulseCount => _launchPulseCount;
  double _launchPulseProgress = 0.0;
  double get launchPulseProgress => _launchPulseProgress;
  bool get isLaunchPulsing => _launchPulseTimer != null;
  Timer? _launchPulseTimer;

  int _descentPulseCount = 0;
  int get descentPulseCount => _descentPulseCount;
  double _descentPulseProgress = 0.0;
  double get descentPulseProgress => _descentPulseProgress;
  bool get isDescentPulsing => _descentPulseTimer != null;
  Timer? _descentPulseTimer;

  static const Duration _launchAnimDuration = Duration(milliseconds: 6800);
  static const Duration _descentAnimDuration = Duration(milliseconds: 5800);
  double? _lastRxRateBps;
  double? get lastRxRateBps => _lastRxRateBps;

  List<TransferTaskStatus> get uploadTransfers =>
      _transfers.where((t) => t.isUpload).toList(growable: false);

  List<TransferTaskStatus> get downloadTransfers =>
      _transfers.where((t) => !t.isUpload).toList(growable: false);

  List<SharedFileItem> get pendingOfferedFiles {
    final offered = _snapshot?.offeredFiles ?? const <SharedFileItem>[];
    final activeOrDoneIds = _transfers
        .where((t) => !t.isUpload && t.error == null && t.sharedFile != null)
        .map((t) => t.sharedFile!.id)
        .toSet();
    return offered
        .where(
          (f) =>
              !activeOrDoneIds.contains(f.id) &&
              !_dismissedOfferedIds.contains(f.id),
        )
        .toList(growable: false);
  }

  List<TextSnippetItem> get visibleInboxMessages {
    final msgs = _snapshot?.messages ?? const <TextSnippetItem>[];
    return msgs
        .where((m) => !_dismissedMessageIds.contains(m.id))
        .take(6)
        .toList(growable: false);
  }

  bool get canClearRetrieveInbox =>
      _transfers.any((t) => !t.isUpload && (t.completed || t.error != null)) ||
      visibleInboxMessages.isNotEmpty;

  bool get canClearTransit =>
      _selectedFiles.isNotEmpty ||
      _transfers.any((t) => t.isUpload && (t.completed || t.error != null));

  void dismissOfferedFile(String fileId) {
    if (_dismissedOfferedIds.add(fileId)) {
      _setStatusToast('Aborted pending payload');
      notifyListeners();
    }
  }

  void dropAllOffered() {
    final ids = pendingOfferedFiles.map((f) => f.id).toList();
    if (ids.isEmpty) return;
    _dismissedOfferedIds.addAll(ids);
    _setStatusToast(
      ids.length == 1
          ? 'Aborted 1 pending payload'
          : 'Aborted ${ids.length} pending payloads',
    );
    notifyListeners();
  }

  void showNotice(String msg, {bool isError = false}) {
    if (isError) {
      _setErrorToast(msg);
    } else {
      _setStatusToast(msg);
    }
    notifyListeners();
  }

  void clearRetrieveInbox() {
    var cleared = 0;
    _transfers.removeWhere((t) {
      if (!t.isUpload && (t.completed || t.error != null)) {
        if (t.sharedFile != null) {
          _dismissedOfferedIds.add(t.sharedFile!.id);
        }
        cleared++;
        return true;
      }
      return false;
    });
    for (final m in _snapshot?.messages ?? const <TextSnippetItem>[]) {
      if (_dismissedMessageIds.add(m.id)) {
        cleared++;
      }
    }
    if (cleared > 0) {
      _setStatusToast('Cleared inbox (saved files kept)');
    } else {
      _setStatusToast('Pending PC files kept — tap SAVE');
    }
    notifyListeners();
  }

  TransferTaskStatus? get activeDownload {
    for (final t in _transfers) {
      if (!t.isUpload && !t.completed && t.error == null) return t;
    }
    return null;
  }

  double get activeTransferProgress {
    if (isLaunchPulsing) return _launchPulseProgress;
    for (final t in _transfers) {
      if (t.isUpload && !t.completed && t.error == null) {
        return t.progress;
      }
    }
    return _launchCompletedPulse ? 1.0 : 0.0;
  }

  double get activeDownloadProgress {
    if (isDescentPulsing) return _descentPulseProgress;
    final dl = activeDownload;
    if (dl != null) return dl.progress;
    return 0.0;
  }

  OrbitalStage get orbitalStage {
    if (isLaunchPulsing) {
      final p = _launchPulseProgress;
      if (p < 0.16) return OrbitalStage.staged;
      if (p < 0.50) return OrbitalStage.orbit;
      if (p < 0.76) return OrbitalStage.deploy;
      return OrbitalStage.returning;
    }
    for (final t in _transfers) {
      if (t.isUpload && !t.completed && t.error == null) {
        return orbitalStageFromProgress(progress: t.progress, active: true);
      }
    }
    return orbitalStageFromProgress(
      progress: _launchCompletedPulse ? 1.0 : 0.0,
      active: false,
      completedPulse: _launchCompletedPulse,
    );
  }

  OrbitalStage get retrieveStage {
    if (isDescentPulsing) {
      final p = _descentPulseProgress;
      if (p < 0.04) return OrbitalStage.staged;
      if (p < 0.36) return OrbitalStage.orbit;
      if (p < 0.88) return OrbitalStage.deploy;
      return OrbitalStage.returning;
    }
    final dl = activeDownload;
    if (dl != null) {
      if (dl.progress < 0.36) return OrbitalStage.orbit;
      if (dl.progress < 0.88) return OrbitalStage.deploy;
      return OrbitalStage.returning;
    }
    if (pendingOfferedFiles.isNotEmpty) {
      return OrbitalStage.staged;
    }
    final hasSaved =
        downloadTransfers.any((t) => t.completed) ||
        visibleInboxMessages.isNotEmpty;
    return hasSaved ? OrbitalStage.returning : OrbitalStage.staged;
  }

  void _setStatusToast(String msg) {
    _statusTimer?.cancel();
    _errorMessage = null;
    _statusMessage = msg;
    _statusTimer = Timer(const Duration(milliseconds: 2600), () {
      if (_disposed) return;
      _statusMessage = null;
      notifyListeners();
    });
  }

  void _setErrorToast(String msg) {
    _statusTimer?.cancel();
    _statusMessage = null;
    _errorMessage = msg;
    _statusTimer = Timer(const Duration(milliseconds: 3200), () {
      if (_disposed) return;
      _errorMessage = null;
      notifyListeners();
    });
  }

  void triggerDescentPulse() {
    _descentPulseCount++;
    _startDescentPulseTimer();
    notifyListeners();
  }

  void _startDescentPulseTimer() {
    _descentPulseTimer?.cancel();
    _descentPulseProgress = 0.0;
    var elapsedMs = 0;
    _descentPulseTimer = Timer.periodic(const Duration(milliseconds: 33), (t) {
      if (_disposed) {
        t.cancel();
        _descentPulseTimer = null;
        return;
      }
      elapsedMs += 33;
      final frac = elapsedMs / _descentAnimDuration.inMilliseconds;
      if (frac >= 1.0) {
        t.cancel();
        _descentPulseTimer = null;
        _descentPulseProgress = 0.0;
      } else {
        _descentPulseProgress = frac;
      }
      notifyListeners();
    });
  }

  WebSocket? _ws;
  Timer? _reconnectTimer;
  StreamSubscription<SharedIncomingPayload>? _shareSub;
  Future<bool>? _connectInFlight;
  int _reconnectFailures = 0;
  bool _observerRegistered = false;
  bool _disposed = false;

  void _recordHistory({
    required String id,
    required String direction,
    required String name,
    required int size,
    required String peer,
  }) {
    final now = DateTime.now();
    final hh = now.hour.toString().padLeft(2, '0');
    final mm = now.minute.toString().padLeft(2, '0');
    final ss = now.second.toString().padLeft(2, '0');
    _history.removeWhere((h) => h.id == id && h.direction == direction);
    _history.insert(
      0,
      TransferHistoryEntry(
        id: id,
        direction: direction,
        name: name,
        size: size,
        peer: peer,
        at: '$hh:$mm:$ss',
      ),
    );
    if (_history.length > 50) {
      _history.removeRange(50, _history.length);
    }
    unawaited(_repo.saveHistory(_history));
  }

  void clearHistory() {
    _history.clear();
    unawaited(_repo.saveHistory(const []));
    _setStatusToast('History cleared (files kept)');
    notifyListeners();
  }

  Future<void> openSavedFile(String fileName) async {
    final ok = await _repo.openSavedFile(fileName);
    if (!ok) {
      _setStatusToast('No viewer found or file moved from Downloads');
      notifyListeners();
    }
  }

  void _archiveCompletedInboxSilent() {
    _transfers.removeWhere((t) {
      if (!t.isUpload && t.completed && t.error == null) {
        if (t.sharedFile != null) {
          _dismissedOfferedIds.add(t.sharedFile!.id);
        }
        return true;
      }
      return false;
    });
    for (final m in _snapshot?.messages ?? const <TextSnippetItem>[]) {
      _dismissedMessageIds.add(m.id);
    }
  }

  void _clearCompletedTransitSilent() {
    _transfers.removeWhere((t) => t.isUpload && t.completed && t.error == null);
  }

  void setTab(HomeTab tab) {
    if (_currentTab == tab) return;
    if (_autoClearDone) {
      // Auto-archive completed Retrieve rows into History when leaving Retrieve with nothing active/pending
      if (_currentTab == HomeTab.receive &&
          tab != HomeTab.receive &&
          activeDownload == null &&
          pendingOfferedFiles.isEmpty) {
        _archiveCompletedInboxSilent();
      }
      // Auto-clear completed (never failed!) Transit rows when leaving Transit
      if (_currentTab == HomeTab.send && tab != HomeTab.send && !_sending) {
        _clearCompletedTransitSilent();
      }
    }
    _currentTab = tab;
    notifyListeners();
  }

  void toggleTheme() {
    _isDarkTheme = !_isDarkTheme;
    notifyListeners();
  }

  void toggleInstantSend() {
    _instantSend = !_instantSend;
    unawaited(_persistPrefs());
    notifyListeners();
  }

  void toggleAutoReceive() {
    _autoReceive = !_autoReceive;
    unawaited(_persistPrefs());
    notifyListeners();
  }

  void toggleAutoSwitchRetrieve() {
    _autoSwitchRetrieve = !_autoSwitchRetrieve;
    unawaited(_persistPrefs());
    notifyListeners();
  }

  void toggleAutoClearDone() {
    _autoClearDone = !_autoClearDone;
    unawaited(_persistPrefs());
    notifyListeners();
  }

  Future<void> _persistPrefs() => _repo.savePreferences(
    autoReceive: _autoReceive,
    autoSwitchRetrieve: _autoSwitchRetrieve,
    autoClearDone: _autoClearDone,
    instantSend: _instantSend,
  );

  Future<void> init() async {
    try {
      WidgetsBinding.instance.addObserver(this);
      _observerRegistered = true;
    } catch (_) {}

    try {
      _localDeviceName = await _repo.getDeviceModel();
    } catch (_) {}

    try {
      final prefs = await _repo.loadPreferences();
      _autoReceive = prefs['auto_receive'] ?? false;
      _autoSwitchRetrieve = prefs['auto_switch_retrieve'] ?? true;
      _autoClearDone = prefs['auto_clear_done'] ?? true;
      _instantSend = prefs['instant_send'] ?? false;
    } catch (_) {}
    try {
      final loaded = await _repo.loadHistory();
      _history
        ..clear()
        ..addAll(loaded);
    } catch (_) {}

    _shareSub = _repo.shareStream().listen(_enqueueIncomingShare);
    final initialShare = await _repo.consumeInitialShare();
    if (initialShare != null) {
      _enqueueIncomingShare(initialShare);
    }

    // Android 17+ silently drops LAN TCP SYNs until ACCESS_LOCAL_NETWORK is granted.
    await _ensureLocalNetworkPermission(promptIfDenied: true);

    final saved = await _repo.loadSavedCredentials();
    if (saved == null) {
      _phase = ConnectionPhase.unpaired;
      _currentTab = _selectedFiles.isNotEmpty ? HomeTab.send : HomeTab.settings;
      notifyListeners();
      await scanNetwork();
      return;
    }

    _creds = saved;
    await _connectSaved(saved);
  }

  Future<bool> _ensureLocalNetworkPermission({
    bool promptIfDenied = false,
  }) async {
    try {
      final hasPerm = await _repo.hasLocalNetworkPermission();
      _localNetworkDenied = !hasPerm;
      if (!hasPerm && promptIfDenied && !_promptedLocalNetwork) {
        _promptedLocalNetwork = true;
        final granted = await _repo.requestLocalNetworkPermission();
        _localNetworkDenied = !granted;
        return granted;
      }
      return hasPerm;
    } catch (_) {
      return true;
    }
  }

  Future<void> requestLocalNetworkPermission() async {
    final granted = await _repo.requestLocalNetworkPermission(
      allowSettingsFallback: true,
    );
    _localNetworkDenied = !granted;
    if (granted) {
      _offlineReason = null;
      _errorMessage = null;
      _setStatusToast('Local Network access granted');
      notifyListeners();
      if (_creds != null) {
        await retryConnection(silent: false);
      } else {
        await scanNetwork();
      }
      return;
    }
    _offlineReason = 'Local Network permission denied on Android. Tap ALLOW LOCAL NETWORK to enable Wi-Fi transfers.';
    _setErrorToast('Local Network permission required for Wi-Fi');
    notifyListeners();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (_disposed || state != AppLifecycleState.resumed) return;
    _reconnectTimer?.cancel();
    unawaited(_handleResume());
  }

  Future<void> _handleResume() async {
    final wasDenied = _localNetworkDenied;
    final granted = await _ensureLocalNetworkPermission();
    if (_disposed) return;
    if (wasDenied && granted) {
      _offlineReason = null;
      _errorMessage = null;
      _setStatusToast('Local Network access granted');
      notifyListeners();
    }
    if (_creds == null || _phase == ConnectionPhase.unpaired) {
      await scanNetwork();
    } else if (_phase == ConnectionPhase.offline || (wasDenied && granted)) {
      await retryConnection(silent: true);
    } else if (_phase == ConnectionPhase.connected) {
      await _verifyOnResume();
    }
  }

  Future<void> _verifyOnResume() async {
    final c = _creds;
    if (c == null || _disposed) return;
    try {
      _snapshot = await _repo.fetchState(c);
      _errorMessage = null;
      _offlineReason = null;
      if (_ws == null || _ws!.readyState != WebSocket.open) {
        unawaited(_openLiveSocket(c));
      }
      notifyListeners();
    } on HttpException catch (e) {
      if (e.message == '401') {
        await unpair();
      }
    } catch (_) {
      await retryConnection(silent: true);
    }
  }

  Future<void> scanNetwork() async {
    if (_scanning) return;
    _scanning = true;
    _errorMessage = null;
    notifyListeners();

    try {
      _discovered = await _repo.discoverHosts();
      final bleCount = _discovered.where((h) => h.viaBle).length;
      if (bleCount > 0) {
        _setStatusToast(
          bleCount == 1
              ? 'BLE beacon verified 1 host on LAN'
              : 'BLE beacon verified $bleCount hosts on LAN',
        );
      }
    } catch (e) {
      _errorMessage = 'LAN scan failed: $e';
    } finally {
      _scanning = false;
      notifyListeners();
    }
  }

  Future<void> pairWithHost({
    required String ip,
    required int port,
    required String pin,
  }) async {
    _errorMessage = null;
    _phase = ConnectionPhase.connecting;
    notifyListeners();

    try {
      final creds = await _repo.pairWithPin(
        ip: ip.trim(),
        port: port,
        pin: pin,
      );
      _creds = creds;
      _currentTab = HomeTab.send;
      await _connectSaved(creds);
    } catch (e) {
      _phase = ConnectionPhase.unpaired;
      _errorMessage = _formatConnectError(e, ip.trim(), port);
      notifyListeners();
    }
  }

  Future<void> pairWithUrl(String rawUrl) async {
    _errorMessage = null;
    _phase = ConnectionPhase.connecting;
    notifyListeners();

    try {
      final creds = await _repo.pairFromUrl(rawUrl);
      _creds = creds;
      _currentTab = HomeTab.send;
      await _connectSaved(creds);
    } catch (e) {
      final parsed = Uri.tryParse(rawUrl.trim());
      final host = (parsed != null && parsed.host.isNotEmpty)
          ? parsed.host
          : 'PC';
      final port = (parsed != null && parsed.hasPort) ? parsed.port : 54321;
      _phase = ConnectionPhase.unpaired;
      _errorMessage = _formatConnectError(e, host, port);
      notifyListeners();
    }
  }

  Future<void> retryConnection({bool silent = true}) async {
    final saved = _creds ?? await _repo.loadSavedCredentials();
    if (saved == null) {
      _phase = ConnectionPhase.unpaired;
      _currentTab = HomeTab.settings;
      notifyListeners();
      await scanNetwork();
      return;
    }
    await _connectSaved(saved, silent: silent);
  }

  Future<void> unpair() async {
    _closeSocket();
    for (final t in _transfers) {
      if (t.localFile != null && t.localFile!.path.isNotEmpty) {
        unawaited(_repo.cleanupCacheFile(t.localFile!.path));
      }
    }
    await _repo.clearSavedCredentials();
    _creds = null;
    _snapshot = null;
    _transfers.clear();
    _autoDownloadedIds.clear();
    _dismissedMessageIds.clear();
    _dismissedOfferedIds.clear();
    _phase = ConnectionPhase.unpaired;
    _currentTab = HomeTab.settings;
    _statusMessage = 'Unpaired from PC';
    notifyListeners();
    await scanNetwork();
  }

  Future<void> pickAndStageFiles() async {
    await _pickAndStage(() => _repo.pickFiles(), 'file picker');
  }

  Future<void> pickAndStageMedia() async {
    await _pickAndStage(() => _repo.pickMedia(), 'media picker');
  }

  Future<void> pickAndStageFolder() async {
    await _pickAndStage(() => _repo.pickDirectory(), 'folder picker');
  }

  Future<List<InstalledAppInfo>> listInstalledApps() =>
      _repo.listInstalledApps();

  Future<Uint8List?> getAppIcon(String packageName) =>
      _repo.getAppIcon(packageName);

  Future<Map<String, dynamic>?> readClipboardPayload() =>
      _repo.readClipboardPayload();

  Future<Map<String, String>?> scanOrbitalCloud() => _repo.scanOrbitalCloud();

  void stageInstalledApps(List<InstalledAppInfo> apps) {
    if (apps.isEmpty) return;
    _errorMessage = null;
    final items = apps
        .map(
          (app) => LocalFileSelection(
            path: app.path,
            name: app.apkFileName,
            size: app.size,
            kind: 'apk',
          ),
        )
        .toList();
    _appendSelections(items);
    _currentTab = HomeTab.send;
    _setStatusToast(
      items.length == 1
          ? 'Staged ${apps.first.label} APK'
          : 'Staged ${items.length} app APKs',
    );
    notifyListeners();
  }

  Future<void> _pickAndStage(
    Future<List<LocalFileSelection>> Function() picker,
    String label,
  ) async {
    _errorMessage = null;
    try {
      final picked = await picker();
      if (picked.isEmpty) return;
      _appendSelections(picked);
      _currentTab = HomeTab.send;
      notifyListeners();
      if (_instantSend && _phase == ConnectionPhase.connected) {
        await sendSelectedFiles();
      }
    } catch (e) {
      _errorMessage = 'Could not open $label: $e';
      notifyListeners();
    }
  }

  bool stageClipboardPayload(Map<String, dynamic>? payload) {
    if (payload == null) {
      _setErrorToast(
        'Clipboard is empty — copy a screenshot, file, or text first.',
      );
      notifyListeners();
      return false;
    }
    final kind = payload['kind']?.toString() ?? '';
    if (kind == 'file') {
      final path = payload['path']?.toString() ?? '';
      final name = payload['name']?.toString() ?? 'clipboard.png';
      final size = (payload['size'] as num?)?.toInt() ?? 0;
      final uri = payload['uri']?.toString();
      if (path.isEmpty) {
        _setErrorToast('Could not read copied image from clipboard.');
        notifyListeners();
        return false;
      }
      _errorMessage = null;
      _appendSelections([
        LocalFileSelection(
          path: path,
          uri: uri,
          name: name,
          size: size,
          kind: 'file',
        ),
      ]);
      _currentTab = HomeTab.send;
      _setStatusToast('Pasted $name into fairing');
      notifyListeners();
      return true;
    }
    return stageClipboardText(payload['text']?.toString());
  }

  bool stageClipboardText(String? rawClipboard) {
    final clean = rawClipboard?.trim() ?? '';
    if (clean.isEmpty) {
      _setErrorToast('Clipboard is empty — copy text or a URL first.');
      notifyListeners();
      return false;
    }
    _errorMessage = null;
    stageTextSelection(clean);
    _setStatusToast('Pasted text into fairing');
    notifyListeners();
    return true;
  }

  void stageTextSelection(String rawText) {
    final clean = rawText.trim();
    if (clean.isEmpty) return;
    final bytes = utf8.encode(clean);
    final previewName = clean.length > 28
        ? 'Note: ${clean.substring(0, 28)}...'
        : 'Note: $clean';
    _appendSelections([
      LocalFileSelection(
        path: '',
        name: previewName,
        size: bytes.length,
        kind: 'text',
        textContent: clean,
      ),
    ]);
    _currentTab = HomeTab.send;
    notifyListeners();
  }

  void _appendSelections(List<LocalFileSelection> incoming) {
    final existing = _selectedFiles.map((e) => e.uniqueKey).toSet();
    for (final item in incoming) {
      if (existing.add(item.uniqueKey)) {
        _selectedFiles.add(item);
      }
    }
  }

  void removeSelectedAt(int index) {
    if (index < 0 || index >= _selectedFiles.length) return;
    _selectedFiles.removeAt(index);
    notifyListeners();
  }

  void clearSelection() {
    _selectedFiles.clear();
    notifyListeners();
  }

  void clearTransit() {
    final hadStaged = _selectedFiles.isNotEmpty;
    _selectedFiles.clear();
    final before = _transfers.length;
    _transfers.removeWhere(
      (t) => t.isUpload && (t.completed || t.error != null),
    );
    final removedDone = before - _transfers.length;
    if (removedDone > 0) {
      _setStatusToast('Cleared Transit bay (history kept)');
    } else if (hadStaged) {
      _setStatusToast('Cleared staged queue');
    }
    notifyListeners();
  }

  Future<void> sendSelectedFiles() async {
    if (_selectedFiles.isEmpty || _sending) return;
    var c = _creds;
    if (c == null) {
      _errorMessage = 'Pair your Windows PC first (QR or PIN in Control).';
      _currentTab = HomeTab.settings;
      notifyListeners();
      return;
    }

    _sending = true;
    _errorMessage = null;
    notifyListeners();

    if (_phase != ConnectionPhase.connected) {
      await _connectSaved(c, silent: true);
      c = _creds ?? c;
    }

    final batch = List<LocalFileSelection>.from(_selectedFiles);
    _selectedFiles.clear();
    notifyListeners();

    var sentCount = 0;
    final failedBack = <LocalFileSelection>[];
    for (final item in batch) {
      final ok = await _uploadSingle(_creds ?? c, item);
      if (ok) {
        sentCount++;
      } else {
        failedBack.add(item);
      }
    }

    if (failedBack.isNotEmpty) {
      _appendSelections(failedBack);
    } else if (sentCount > 0) {
      _triggerLaunchPulse();
      _setStatusToast(
        sentCount == 1
            ? 'Launched ${batch.first.name} to ${(_creds ?? c).deviceName}'
            : 'Launched $sentCount payloads to ${(_creds ?? c).deviceName}',
      );
    }
    _sending = false;
    notifyListeners();
  }

  void _triggerLaunchPulse() {
    _pulseTimer?.cancel();
    _launchPulseTimer?.cancel();
    _launchCompletedPulse = true;
    _launchPulseCount++;
    _launchPulseProgress = 0.0;
    final start = DateTime.now();
    notifyListeners();
    _launchPulseTimer = Timer.periodic(const Duration(milliseconds: 33), (t) {
      if (_disposed) {
        t.cancel();
        _launchPulseTimer = null;
        return;
      }
      final frac =
          DateTime.now().difference(start).inMilliseconds /
          _launchAnimDuration.inMilliseconds;
      if (frac >= 1.0) {
        t.cancel();
        _launchPulseTimer = null;
        _launchPulseProgress = 0.0;
        _launchCompletedPulse = false;
      } else {
        _launchPulseProgress = frac;
      }
      notifyListeners();
    });
  }

  Future<void> retrieveAllPending() async {
    final files = pendingOfferedFiles;
    if (files.isEmpty) {
      if (_phase == ConnectionPhase.connected) {
        await refreshState();
      } else {
        await retryConnection(silent: true);
      }
      return;
    }
    for (final f in files) {
      await downloadFromPc(f);
    }
  }

  Future<void> sendText(String text) async {
    final c = _creds;
    final clean = text.trim();
    if (c == null || clean.isEmpty) return;
    try {
      await _repo.sendText(c, clean);
      _statusMessage = 'Sent note to ${c.deviceName}';
      await refreshState();
    } catch (e) {
      if (e is SocketException || e is TimeoutException) {
        try {
          final (recovered, state) = await _repo.connectOrRecover(c);
          _creds = recovered;
          _snapshot = state;
          _phase = ConnectionPhase.connected;
          await _repo.sendText(recovered, clean);
          _statusMessage = 'Sent note to ${recovered.deviceName}';
          await refreshState();
          return;
        } catch (err2) {
          _phase = ConnectionPhase.offline;
          _offlineReason = _formatConnectError(err2, c.ip, c.port);
          _scheduleReconnect();
          notifyListeners();
          return;
        }
      }
      _errorMessage = 'Failed to send text: $e';
      notifyListeners();
    }
  }

  Future<void> downloadFromPc(SharedFileItem file) async {
    final c = _creds;
    if (c == null) return;
    final taskId = 'dl_${file.id}_${DateTime.now().millisecondsSinceEpoch}';
    _transfers.insert(
      0,
      TransferTaskStatus(
        id: taskId,
        name: file.name,
        totalBytes: file.size,
        bytesDone: 0,
        isUpload: false,
        sharedFile: file,
        startedAt: DateTime.now(),
      ),
    );
    triggerDescentPulse();
    await _runDownloadAttempt(taskId, c, file);
  }

  Future<void> retryDownloadTask(String taskId) async {
    final idx = _transfers.indexWhere((t) => t.id == taskId);
    if (idx < 0) return;
    final task = _transfers[idx];
    final c = _creds;
    final file = task.sharedFile;
    if (c == null || file == null) return;
    _transfers[idx] = task.copyWith(
      bytesDone: 0,
      clearError: true,
      completed: false,
    );
    _errorMessage = null;
    notifyListeners();
    await _runDownloadAttempt(taskId, c, file);
  }

  Future<bool> _runDownloadAttempt(
    String taskId,
    PairCredentials creds,
    SharedFileItem file,
  ) async {
    var activeCreds = creds;
    try {
      String savedLocation;
      try {
        savedLocation = await _repo.downloadFile(
          creds: activeCreds,
          file: file,
          onProgress: (read, total) {
            _updateTransfer(
              taskId,
              bytesDone: read,
              completed: total > 0 ? read >= total : false,
            );
          },
        );
      } catch (firstErr) {
        if (firstErr is HttpException && firstErr.message == '401') {
          await unpair();
          return false;
        }
        if (firstErr is SocketException || firstErr is TimeoutException) {
          final (recovered, state) = await _repo.connectOrRecover(activeCreds);
          activeCreds = recovered;
          _creds = recovered;
          _snapshot = state;
          _phase = ConnectionPhase.connected;
          savedLocation = await _repo.downloadFile(
            creds: recovered,
            file: file,
            onProgress: (read, total) {
              _updateTransfer(
                taskId,
                bytesDone: read,
                completed: total > 0 ? read >= total : false,
              );
            },
          );
        } else {
          rethrow;
        }
      }
      _updateTransfer(
        taskId,
        bytesDone: file.size,
        clearError: true,
        completed: true,
      );
      _recordHistory(
        id: file.id,
        direction: 'rx',
        name: file.name,
        size: file.size,
        peer: activeCreds.deviceName,
      );
      _setStatusToast('Saved to $savedLocation');
      notifyListeners();
      return true;
    } catch (e) {
      _autoDownloadedIds.remove(file.id);
      final msg = _formatConnectError(e, activeCreds.ip, activeCreds.port);
      _updateTransfer(taskId, error: msg);
      if (e is SocketException ||
          e is TimeoutException ||
          e is SendMeConnectFailure) {
        _phase = ConnectionPhase.offline;
        _offlineReason = msg;
        _scheduleReconnect();
      } else {
        _errorMessage = msg;
      }
      notifyListeners();
      return false;
    }
  }

  Future<void> retryUploadTask(String taskId) async {
    final idx = _transfers.indexWhere((t) => t.id == taskId);
    if (idx < 0) return;
    final task = _transfers[idx];
    final c = _creds;
    final file = task.localFile;
    if (c == null || file == null) return;
    _transfers[idx] = task.copyWith(
      bytesDone: 0,
      clearError: true,
      completed: false,
    );
    _errorMessage = null;
    notifyListeners();
    await _runUploadAttempt(taskId, c, file);
  }

  Future<void> refreshState() async {
    final c = _creds;
    if (c == null) return;
    try {
      _snapshot = await _repo.fetchState(c);
      _errorMessage = null;
      _offlineReason = null;
      final offered = _snapshot?.offeredFiles ?? const <SharedFileItem>[];
      final hasNewOffered = offered.any(
        (f) =>
            !_knownOfferedIds.contains(f.id) &&
            !_dismissedOfferedIds.contains(f.id),
      );
      _knownOfferedIds.addAll(offered.map((f) => f.id));
      if (hasNewOffered &&
          _autoSwitchRetrieve &&
          _currentTab != HomeTab.receive) {
        _currentTab = HomeTab.receive;
        _setStatusToast('Incoming payload — switched to Retrieve');
      }
    } on HttpException catch (e) {
      if (e.message == '401') {
        await unpair();
        return;
      }
      _errorMessage = e.message;
    } catch (e) {
      _phase = ConnectionPhase.offline;
      _offlineReason = _formatConnectError(e, c.ip, c.port);
      _scheduleReconnect();
    }
    notifyListeners();
  }

  void clearBanner() {
    _statusMessage = null;
    _errorMessage = null;
    notifyListeners();
  }

  Future<bool> _connectSaved(
    PairCredentials saved, {
    bool silent = false,
  }) async {
    if (_connectInFlight != null) {
      return _connectInFlight!;
    }
    final completer = Completer<bool>();
    _connectInFlight = completer.future;

    _reconnectTimer?.cancel();
    if (silent && _phase == ConnectionPhase.offline) {
      _reconnectingNow = true;
    } else {
      _phase = ConnectionPhase.connecting;
      _errorMessage = null;
    }
    notifyListeners();

    try {
      final (resolvedCreds, state) = await _repo.connectOrRecover(saved);
      _creds = resolvedCreds;
      _snapshot = state;
      _knownOfferedIds
        ..clear()
        ..addAll(state.offeredFiles.map((f) => f.id));
      _phase = ConnectionPhase.connected;
      _reconnectFailures = 0;
      _offlineReason = null;
      _errorMessage = null;
      _reconnectingNow = false;
      if (!resolvedCreds.isUsbBridge) {
        _localNetworkDenied = false;
      }
      if (_currentTab == HomeTab.settings && _selectedFiles.isEmpty) {
        _currentTab = HomeTab.send;
      }
      notifyListeners();
      unawaited(_openLiveSocket(resolvedCreds));
      completer.complete(true);
      return true;
    } on HttpException catch (e) {
      _reconnectingNow = false;
      if (e.message == '401') {
        await _repo.clearSavedCredentials();
        _creds = null;
        _phase = ConnectionPhase.unpaired;
        _offlineReason = null;
        _currentTab = HomeTab.settings;
        _errorMessage =
            'Pairing expired or revoked. Scan QR or enter PIN in Settings.';
        notifyListeners();
        await scanNetwork();
        completer.complete(false);
        return false;
      }
      _phase = ConnectionPhase.offline;
      _offlineReason = e.message;
      notifyListeners();
      _scheduleReconnect();
      completer.complete(false);
      return false;
    } catch (e) {
      _reconnectingNow = false;
      _phase = ConnectionPhase.offline;
      _reconnectFailures++;
      _offlineReason = _formatConnectError(e, saved.ip, saved.port);
      notifyListeners();
      _scheduleReconnect();
      completer.complete(false);
      return false;
    } finally {
      _connectInFlight = null;
    }
  }

  String _formatConnectError(Object e, String host, int port) {
    if (_localNetworkDenied) {
      return 'Local Network permission denied on Android. Tap ALLOW LOCAL NETWORK to enable Wi-Fi transfers.';
    }
    if (e is SendMeConnectFailure) {
      return e.userMessage;
    }
    final raw = e.toString();
    if (raw.contains('errno = 113') ||
        raw.contains('No route to host') ||
        raw.contains('errno = 101') ||
        raw.contains('Network is unreachable')) {
      return 'Wi-Fi to $host:$port is blocked (router AP Isolation). Connect USB cable or enable Direct PC Hotspot in Windows OrbitalDrop.';
    }
    if (raw.contains('errno = 111') || raw.contains('Connection refused')) {
      return 'OrbitalDrop on Windows ($host:$port) is closed or restarting.';
    }
    if (raw.contains('timed out') || e is TimeoutException) {
      return 'Timed out connecting to $host:$port. Ensure OrbitalDrop is open on Windows.';
    }
    return raw;
  }

  Future<void> _openLiveSocket(PairCredentials creds) async {
    _closeSocket();
    try {
      _ws = await _repo.openLiveSocket(
        creds,
        onStateChanged: () {
          if (!_disposed) unawaited(refreshState());
        },
        onPushFiles: (fileIds) {
          if (!_disposed) unawaited(_handlePushedFiles(fileIds));
        },
        onClosed: () {
          if (_disposed) return;
          if (_phase == ConnectionPhase.connected) {
            _phase = ConnectionPhase.offline;
            notifyListeners();
            _scheduleReconnect();
          }
        },
      );
    } catch (_) {
      _scheduleReconnect();
    }
  }

  Future<void> _handlePushedFiles(List<String> fileIds) async {
    _dismissedOfferedIds.removeAll(fileIds);
    await refreshState();
    final offered = _snapshot?.offeredFiles ?? const <SharedFileItem>[];
    if (offered.isEmpty) return;

    if (_autoSwitchRetrieve && _currentTab != HomeTab.receive) {
      _currentTab = HomeTab.receive;
      notifyListeners();
    }

    if (!_autoReceive) {
      // Hover cleanly at DROP RDY without a premature splashdown + snap-back!
      _setStatusToast(
        offered.length == 1
            ? '1 payload waiting in Drop Bay'
            : '${offered.length} payloads waiting in Drop Bay',
      );
      notifyListeners();
      return;
    }

    final wanted = fileIds.isEmpty
        ? offered
        : offered.where((f) => fileIds.contains(f.id)).toList();

    for (final file in wanted) {
      if (_autoDownloadedIds.contains(file.id)) continue;
      _autoDownloadedIds.add(file.id);
      await downloadFromPc(file);
    }
  }

  void _scheduleReconnect() {
    if (_disposed) return;
    _reconnectTimer?.cancel();
    final delaySecs = _reconnectFailures <= 2
        ? 2
        : (_reconnectFailures <= 5 ? 3 : 5);
    _reconnectTimer = Timer(Duration(seconds: delaySecs), () {
      if (!_disposed && _phase == ConnectionPhase.offline) {
        unawaited(retryConnection(silent: true));
      }
    });
  }

  void _enqueueIncomingShare(SharedIncomingPayload payload) {
    if (payload.files.isNotEmpty) {
      _appendSelections(payload.files);
    }
    if (payload.text.trim().isNotEmpty) {
      stageTextSelection(payload.text);
    }
    _currentTab = HomeTab.send;
    notifyListeners();
    if (_instantSend && _phase == ConnectionPhase.connected) {
      unawaited(sendSelectedFiles());
    }
  }

  Future<bool> _uploadSingle(
    PairCredentials creds,
    LocalFileSelection file,
  ) async {
    final taskId = 'up_${DateTime.now().microsecondsSinceEpoch}_${file.name}';
    _transfers.insert(
      0,
      TransferTaskStatus(
        id: taskId,
        name: file.name,
        totalBytes: file.size,
        bytesDone: 0,
        isUpload: true,
        localFile: file,
        startedAt: DateTime.now(),
      ),
    );
    _launchPulseCount++;
    _triggerLaunchPulse();
    notifyListeners();
    return _runUploadAttempt(taskId, creds, file);
  }

  Future<bool> _runUploadAttempt(
    String taskId,
    PairCredentials creds,
    LocalFileSelection file,
  ) async {
    var activeCreds = creds;
    try {
      try {
        await _repo.uploadFile(
          creds: activeCreds,
          file: file,
          onProgress: (sent, total) {
            _updateTransfer(
              taskId,
              bytesDone: sent,
              completed: total > 0 ? sent >= total : false,
            );
          },
        );
      } catch (firstErr) {
        if (firstErr is HttpException && firstErr.message == '401') {
          await unpair();
          return false;
        }
        if (firstErr is SocketException || firstErr is TimeoutException) {
          final (recoveredCreds, state) = await _repo.connectOrRecover(
            activeCreds,
          );
          activeCreds = recoveredCreds;
          _creds = recoveredCreds;
          _snapshot = state;
          await _repo.uploadFile(
            creds: recoveredCreds,
            file: file,
            onProgress: (sent, total) {
              _updateTransfer(
                taskId,
                bytesDone: sent,
                completed: total > 0 ? sent >= total : false,
              );
            },
          );
        } else {
          rethrow;
        }
      }
      _updateTransfer(
        taskId,
        bytesDone: file.size,
        clearError: true,
        completed: true,
      );
      _recordHistory(
        id: taskId,
        direction: 'tx',
        name: file.name,
        size: file.size,
        peer: activeCreds.deviceName,
      );
      _phase = ConnectionPhase.connected;
      _offlineReason = null;
      _errorMessage = null;
      if (_ws == null || _ws!.readyState != WebSocket.open) {
        unawaited(_openLiveSocket(activeCreds));
      }
      await refreshState();
      return true;
    } catch (e) {
      final msg = _formatConnectError(e, activeCreds.ip, activeCreds.port);
      _updateTransfer(taskId, error: msg);
      if (e is SocketException ||
          e is TimeoutException ||
          e is SendMeConnectFailure) {
        _phase = ConnectionPhase.offline;
        _offlineReason = msg;
        _scheduleReconnect();
      } else {
        _errorMessage = msg;
      }
      notifyListeners();
      return false;
    }
  }

  void _updateTransfer(
    String id, {
    int? bytesDone,
    String? error,
    bool clearError = false,
    bool? completed,
  }) {
    final idx = _transfers.indexWhere((t) => t.id == id);
    if (idx < 0) return;
    final prev = _transfers[idx];
    final nextBytes = bytesDone ?? prev.bytesDone;
    var nextBps = prev.bytesPerSec;
    int? nextEta = prev.etaSecs;
    if (prev.startedAt != null && nextBytes > 0) {
      final elapsedSec =
          DateTime.now().difference(prev.startedAt!).inMilliseconds / 1000.0;
      if (elapsedSec >= 0.05) {
        nextBps = nextBytes / elapsedSec;
        if (!prev.isUpload) {
          _lastRxRateBps = nextBps;
        }
        final remaining = prev.totalBytes - nextBytes;
        nextEta = (remaining > 0 && nextBps > 1.0)
            ? (remaining / nextBps).ceil()
            : 0;
      }
    }
    _transfers[idx] = prev.copyWith(
      bytesDone: nextBytes,
      error: error,
      clearError: clearError,
      completed: completed,
      bytesPerSec: nextBps,
      etaSecs: nextEta,
      clearEta: completed == true || error != null,
    );
    notifyListeners();
  }

  void _closeSocket() {
    _ws?.close();
    _ws = null;
  }

  @override
  void dispose() {
    _disposed = true;
    _pulseTimer?.cancel();
    _launchPulseTimer?.cancel();
    _descentPulseTimer?.cancel();
    _statusTimer?.cancel();
    if (_observerRegistered) {
      try {
        WidgetsBinding.instance.removeObserver(this);
      } catch (_) {}
    }
    _reconnectTimer?.cancel();
    _shareSub?.cancel();
    _closeSocket();
    super.dispose();
  }
}
