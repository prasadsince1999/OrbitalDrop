import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:sendme_android/data/repositories/sendme_repository.dart';
import 'package:sendme_android/data/services/credentials_store.dart';
import 'package:sendme_android/data/services/platform_bridge.dart';
import 'package:sendme_android/data/services/sendme_api_service.dart';
import 'package:sendme_android/domain/models/sendme_models.dart';
import 'package:sendme_android/ui/core/theme.dart';
import 'package:sendme_android/ui/features/home/view_models/sendme_view_model.dart';
import 'package:sendme_android/ui/features/home/views/sendme_home_screen.dart';

class _TestSendMeRepository extends SendMeRepository {
  _TestSendMeRepository({
    required super.api,
    required super.store,
    required super.platform,
  });

  Map<String, bool> _prefs = {};
  List<TransferHistoryEntry> _history = [];

  @override
  Future<Map<String, bool>> loadPreferences() async => _prefs;

  @override
  Future<void> savePreferences({
    required bool autoReceive,
    required bool autoSwitchRetrieve,
    required bool autoClearDone,
    required bool instantSend,
  }) async {
    _prefs = {
      'auto_receive': autoReceive,
      'auto_switch_retrieve': autoSwitchRetrieve,
      'auto_clear_done': autoClearDone,
      'instant_send': instantSend,
    };
  }

  @override
  Future<List<TransferHistoryEntry>> loadHistory() async => _history;

  @override
  Future<void> saveHistory(List<TransferHistoryEntry> entries) async {
    _history = List<TransferHistoryEntry>.from(entries);
  }
}

class _FakePlatformBridge extends PlatformBridge {
  _FakePlatformBridge({
    String? filesDir,
    this.localNetGranted = true,
    this.grantOnRequest = true,
    this.bleHits = const [],
  }) : _filesDir = filesDir ?? '.';

  final String _filesDir;
  bool localNetGranted;
  bool grantOnRequest;
  int localNetPromptCount = 0;
  List<BleBeaconHit> bleHits;

  @override
  Future<String> getFilesDir() async => _filesDir;

  @override
  Future<String> getCacheDir() async => _filesDir;

  @override
  Future<String> getDeviceModel() async => 'Nothing A059';

  @override
  Future<List<LocalFileSelection>> pickFiles() async => const [
    LocalFileSelection(
      path: '',
      uri: 'content://mock/photo.png',
      name: 'photo.png',
      size: 2048,
      kind: 'file',
    ),
  ];

  @override
  Future<List<InstalledAppInfo>> listInstalledApps() async => const [
    InstalledAppInfo(
      label: 'Orbital Calc',
      packageName: 'com.example.calc',
      versionName: '1.2',
      path: '/data/app/calc/base.apk',
      size: 4096,
    ),
  ];

  @override
  Future<LocalFileSelection> materializeUri(String uri, String name) async =>
      LocalFileSelection(path: '/tmp/$name', uri: uri, name: name, size: 1024);

  @override
  Future<String> saveToDownloads(String srcPath, String fileName) async =>
      'Downloads/OrbitalDrop/$fileName';

  @override
  Future<void> deleteCacheFile(String path) async {}

  @override
  Future<bool> hasLocalNetworkPermission() async => localNetGranted;

  @override
  Future<bool> requestLocalNetworkPermission({
    bool allowSettingsFallback = false,
  }) async {
    localNetPromptCount++;
    if (grantOnRequest) {
      localNetGranted = true;
    }
    return localNetGranted;
  }

  @override
  Future<List<BleBeaconHit>> scanBleBeacons({bool silent = false}) async =>
      bleHits;

  @override
  Future<SharedIncomingPayload?> consumeInitialShare() async => null;

  @override
  Stream<SharedIncomingPayload> shareStream() => const Stream.empty();
}

class _FakeCredentialsStore extends CredentialsStore {
  _FakeCredentialsStore({required super.platformBridge, this.initial});

  PairCredentials? initial;

  @override
  Future<PairCredentials?> load() async => initial;

  @override
  Future<void> save(PairCredentials creds) async {
    initial = creds;
  }

  @override
  Future<void> clear() async {
    initial = null;
  }
}

class _FakeApiService extends SendMeApiService {
  _FakeApiService({
    this.onlineHosts = const {},
    this.hostErrors = const {},
    this.discovered = const [
      DiscoveredHost(
        ip: '192.168.1.5',
        port: 54321,
        deviceName: 'PRASAD',
        version: '0.1.0',
      ),
    ],
    this.uploadHandler,
    this.downloadHandler,
  });

  Set<String> onlineHosts;
  Map<String, Object> hostErrors;
  List<DiscoveredHost> discovered;
  Future<void> Function(
    PairCredentials creds,
    LocalFileSelection file,
    void Function(int, int) onProgress,
  )?
  uploadHandler;
  Future<void> Function(
    PairCredentials creds,
    SharedFileItem file,
    void Function(int, int) onProgress,
  )?
  downloadHandler;
  int fetchCalls = 0;

  @override
  Future<List<DiscoveredHost>> discoverLanHosts({
    int port = 54321,
    bool Function()? shouldCancel,
  }) async => discovered
      .where((h) => onlineHosts.isEmpty || onlineHosts.contains(h.ip))
      .toList();

  @override
  Future<SendMeStateSnapshot> fetchState(
    PairCredentials creds, {
    Duration timeout = const Duration(seconds: 5),
  }) async {
    fetchCalls++;
    if (onlineHosts.contains(creds.ip)) {
      return SendMeStateSnapshot(
        deviceName: creds.deviceName,
        lanIp: creds.ip == '127.0.0.1' ? '192.168.1.5' : creds.ip,
        port: creds.port,
        offeredFiles: const [],
        receivedFiles: const [],
        messages: const [],
      );
    }
    final err = hostErrors[creds.ip];
    if (err != null) throw err;
    throw const SocketException('Connection refused (errno = 111)');
  }

  @override
  Future<void> uploadFileStream({
    required PairCredentials creds,
    required LocalFileSelection file,
    required void Function(int bytesSent, int totalBytes) onProgress,
    String? deviceLabel,
  }) async {
    if (uploadHandler != null) {
      await uploadHandler!(creds, file, onProgress);
      return;
    }
    onProgress(file.size, file.size);
  }

  @override
  Future<void> downloadToFile({
    required PairCredentials creds,
    required SharedFileItem file,
    required String destPath,
    required void Function(int bytesRead, int totalBytes) onProgress,
  }) async {
    if (downloadHandler != null) {
      await downloadHandler!(creds, file, onProgress);
      return;
    }
    onProgress(file.size, file.size);
  }

  @override
  Future<WebSocket> connectWebSocket(
    PairCredentials creds, {
    String deviceLabel = 'Android Phone',
  }) {
    throw const SocketException('No WS in unit test');
  }
}

void main() {
  test(
    'formatBytes, snapshot parsing, and orbital stage mapping work cleanly',
    () {
      expect(formatBytes(512), '512 B');
      expect(formatBytes(2048), '2.0 KB');
      final snap = SendMeStateSnapshot.fromJson({
        'device_name': 'TERRA-01',
        'lan_ip': '192.168.1.5',
        'port': 54321,
        'offered_files': [
          {
            'id': 'f1',
            'name': 'report.pdf',
            'size': 4096,
            'added_at': '12:00:00',
          },
        ],
        'received_files': <dynamic>[],
        'messages': [
          {
            'id': 'm1',
            'from': 'PC',
            'text': 'https://example.com',
            'created_at': '12:01:00',
          },
        ],
      });
      expect(snap.deviceName, 'TERRA-01');
      expect(snap.offeredFiles.single.name, 'report.pdf');
      expect(snap.messages.single.text, 'https://example.com');

      expect(
        orbitalStageFromProgress(progress: 0.0, active: false),
        OrbitalStage.staged,
      );
      expect(
        orbitalStageFromProgress(progress: 0.10, active: true),
        OrbitalStage.staged,
      );
      expect(
        orbitalStageFromProgress(progress: 0.4, active: true),
        OrbitalStage.orbit,
      );
      expect(
        orbitalStageFromProgress(progress: 0.62, active: true),
        OrbitalStage.deploy,
      );
      expect(
        orbitalStageFromProgress(progress: 0.85, active: true),
        OrbitalStage.returning,
      );
      expect(
        orbitalStageFromProgress(progress: 1.0, active: true),
        OrbitalStage.returning,
      );
    },
  );

  testWidgets(
    'OrbitalDrop Android screen renders 3 aerospace tabs, 5 working fairing tiles, and Launch button',
    (tester) async {
      final platform = _FakePlatformBridge();
      final repo = _TestSendMeRepository(
        api: _FakeApiService(),
        store: _FakeCredentialsStore(platformBridge: platform),
        platform: platform,
      );
      final vm = SendMeViewModel(repository: repo);
      await vm.init();

      await tester.pumpWidget(
        MediaQuery(
          data: const MediaQueryData(disableAnimations: true),
          child: MaterialApp(
            theme: buildSendMeTheme(),
            home: SendMeHomeScreen(viewModel: vm),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('ORBITALDROP'), findsOneWidget);
      expect(find.text('RETRIEVE'), findsOneWidget);
      expect(find.text('TRANSIT'), findsOneWidget);
      expect(find.text('CONTROL'), findsOneWidget);
      expect(find.textContaining('PRASAD'), findsWidgets);

      await tester.tap(find.text('TRANSIT'));
      await tester.pumpAndSettle();

      expect(find.text('FILE'), findsOneWidget);
      expect(find.text('MEDIA'), findsOneWidget);
      expect(find.text('FOLDER'), findsOneWidget);
      expect(find.text('TEXT'), findsOneWidget);
      expect(find.text('PASTE'), findsOneWidget);
      expect(find.text('APP'), findsOneWidget);

      await tester.tap(find.text('FILE'));
      await tester.pumpAndSettle();

      expect(find.text('PAYLOAD STAGING'), findsOneWidget);
      expect(find.text('photo.png'), findsOneWidget);
      expect(find.text('LAUNCH 1 PAYLOAD'), findsOneWidget);

      // Verify empty clipboard fails cleanly without staging phantom item
      expect(vm.stageClipboardText('   '), isFalse);
      expect(vm.selectedFiles.length, 1);
      expect(vm.stageClipboardText('https://orbital.local'), isTrue);
      expect(vm.selectedFiles.length, 2);

      vm.dispose();
    },
  );

  test('PairCredentials preserves lanIp and CredentialsStore migrates legacy SendMe creds', () async {
    final creds = PairCredentials.fromJson({
      'ip': '127.0.0.1',
      'lan_ip': '192.168.1.5',
      'known_ips': ['192.168.1.5', '192.168.137.1'],
      'port': 54321,
      'token': 'tok-1',
      'device_name': 'PRASAD',
    });
    expect(creds.isUsbBridge, isTrue);
    expect(creds.preferredLanIp, '192.168.1.5');
    expect(creds.knownIps, contains('192.168.137.1'));

    final tmpDir = await Directory.systemTemp.createTemp('od_creds_');
    try {
      await File('${tmpDir.path}/sendme_credentials.json').writeAsString(
        '{"ip":"127.0.0.1","port":54321,"token":"legacy-tok","device_name":"PRASAD"}',
      );
      final store = CredentialsStore(
        platformBridge: _FakePlatformBridge(filesDir: tmpDir.path),
      );
      final loaded = await store.load();
      expect(loaded?.token, 'legacy-tok');
      await store.save(loaded!.withResolvedHost(connectedIp: '192.168.1.5'));
      await store.save(loaded.withResolvedHost(connectedIp: '192.168.1.5'));
      expect(
        await File('${tmpDir.path}/orbitaldrop_credentials.json').exists(),
        isTrue,
      );
      expect(
        await File('${tmpDir.path}/orbitaldrop_credentials.json.bak').exists(),
        isTrue,
      );
      // Clearing credentials must delete .bak/.tmp too so Unpair never resurrects creds.
      await File('${tmpDir.path}/orbitaldrop_credentials.json.tmp')
          .writeAsString('{}');
      await store.clear();
      expect(await store.load(), isNull);
      expect(
        await File('${tmpDir.path}/orbitaldrop_credentials.json.bak').exists(),
        isFalse,
      );
      expect(
        await File('${tmpDir.path}/orbitaldrop_credentials.json.tmp').exists(),
        isFalse,
      );
    } finally {
      await tmpDir.delete(recursive: true);
    }
  });

  test('connectOrRecover preserves lanIp over USB and never blames 127.0.0.1 on Wi-Fi', () async {
    final platform = _FakePlatformBridge();
    final store = _FakeCredentialsStore(platformBridge: platform);
    final api = _FakeApiService(
      onlineHosts: {},
      hostErrors: {
        '127.0.0.1': const SocketException('Connection refused (errno = 111)'),
        '192.168.1.5': const SocketException('No route to host (errno = 113)'),
      },
      discovered: const [],
    );
    final repo = _TestSendMeRepository(
      api: api,
      store: store,
      platform: platform,
    );
    const saved = PairCredentials(
      ip: '127.0.0.1',
      lanIp: '192.168.1.5',
      port: 54321,
      token: 'tok-1',
      deviceName: 'PRASAD',
    );

    await expectLater(
      () => repo.connectOrRecover(saved),
      throwsA(
        isA<SendMeConnectFailure>().having(
          (e) => e.userMessage,
          'userMessage',
          allOf(
            contains('192.168.1.5'),
            contains('AP Isolation'),
            isNot(contains('Cannot reach 127.0.0.1:54321 over Wi-Fi')),
          ),
        ),
      ),
    );

    api.onlineHosts = {'127.0.0.1'};
    final (recovered, _) = await repo.connectOrRecover(saved);
    expect(recovered.ip, '127.0.0.1');
    expect(recovered.lanIp, '192.168.1.5');
    expect(store.initial?.lanIp, '192.168.1.5');
  });

  testWidgets(
    'AppLifecycleState.resumed recovers immediately from offline without duplicate SocketException banner',
    (tester) async {
      final platform = _FakePlatformBridge();
      final store = _FakeCredentialsStore(
        platformBridge: platform,
        initial: const PairCredentials(
          ip: '127.0.0.1',
          lanIp: '192.168.1.5',
          port: 54321,
          token: 'tok-1',
          deviceName: 'PRASAD',
        ),
      );
      final api = _FakeApiService(
        onlineHosts: {},
        hostErrors: {
          '127.0.0.1': const SocketException(
            'Connection refused (errno = 111)',
          ),
          '192.168.1.5': const SocketException(
            'No route to host (errno = 113)',
          ),
        },
        discovered: const [],
      );
      final repo = _TestSendMeRepository(
        api: api,
        store: store,
        platform: platform,
      );
      final vm = SendMeViewModel(repository: repo);
      await vm.init();

      expect(vm.phase, ConnectionPhase.offline);

      await tester.pumpWidget(
        MediaQuery(
          data: const MediaQueryData(disableAnimations: true),
          child: MaterialApp(
            theme: buildSendMeTheme(),
            home: SendMeHomeScreen(viewModel: vm),
          ),
        ),
      );
      await tester.pump();

      // Offline state blends cleanly into Transit pill & Retrieve empty card (zero squeezing top banner!)
      expect(find.text('NO LINK • DETAILS'), findsOneWidget);
      expect(find.textContaining('SocketException:'), findsNothing);
      await tester.tap(find.text('RETRIEVE'));
      await tester.pump();
      expect(find.text('Waiting for PRASAD'), findsOneWidget);
      expect(find.text('OFFLINE • RETRY'), findsOneWidget);

      api.onlineHosts = {'127.0.0.1'};
      vm.didChangeAppLifecycleState(AppLifecycleState.resumed);
      await tester.pumpAndSettle();

      expect(vm.phase, ConnectionPhase.connected);
      expect(vm.errorMessage, isNull);
      expect(find.text('Waiting for PRASAD'), findsNothing);
      expect(find.text('Drop bay armed'), findsOneWidget);

      vm.dispose();
    },
  );

  test('Batch upload retains failed file, auto-recovers host switch, handles 0-byte, and unpairs on 401', () async {
    final platform = _FakePlatformBridge();
    final store = _FakeCredentialsStore(
      platformBridge: platform,
      initial: const PairCredentials(
        ip: '127.0.0.1',
        lanIp: '192.168.1.5',
        port: 54321,
        token: 'tok-1',
        deviceName: 'PRASAD',
      ),
    );

    final attempts = <String, int>{};
    final api = _FakeApiService(
      onlineHosts: {'192.168.1.5'},
      uploadHandler: (creds, file, onProgress) async {
        attempts[file.name] = (attempts[file.name] ?? 0) + 1;
        if (file.name == 'flaky.bin' && creds.ip == '127.0.0.1') {
          throw const SocketException('USB dropped mid-transfer');
        }
        if (file.name == 'broken.bin') {
          throw const HttpException('Disk write error');
        }
        onProgress(file.size, file.size);
      },
    );
    final repo = _TestSendMeRepository(
      api: api,
      store: store,
      platform: platform,
    );
    final vm = SendMeViewModel(repository: repo);
    await vm.init();

    // Stage flaky (auto-recovers via LAN), zero-byte (completes cleanly), and broken (kept for retry)
    vm.stageTextSelection('placeholder');
    vm.clearSelection();
    await vm.pickAndStageFiles(); // photo.png
    final batchVm = SendMeViewModel(repository: repo);
    await batchVm.init();
    // Directly exercise sendSelectedFiles via public API through mock picker
    final customPlatform = _MultiPickPlatform([
      const LocalFileSelection(
        path: '/tmp/flaky.bin',
        name: 'flaky.bin',
        size: 500,
      ),
      const LocalFileSelection(
        path: '/tmp/zero.bin',
        name: 'zero.bin',
        size: 0,
      ),
      const LocalFileSelection(
        path: '/tmp/broken.bin',
        name: 'broken.bin',
        size: 100,
      ),
    ]);
    final batchRepo = _TestSendMeRepository(
      api: api,
      store: store,
      platform: customPlatform,
    );
    final vm2 = SendMeViewModel(repository: batchRepo);
    await vm2.init();
    await vm2.pickAndStageFiles();
    await vm2.sendSelectedFiles();

    // broken.bin stays staged so user never loses failed file
    expect(vm2.selectedFiles.map((e) => e.name), ['broken.bin']);
    // flaky.bin recovered across host switch; zero.bin completed cleanly
    final flakyTask = vm2.transfers.firstWhere((t) => t.name == 'flaky.bin');
    final zeroTask = vm2.transfers.firstWhere((t) => t.name == 'zero.bin');
    final brokenTask = vm2.transfers.firstWhere((t) => t.name == 'broken.bin');
    expect(flakyTask.completed, isTrue);
    expect(zeroTask.completed, isTrue);
    expect(zeroTask.progress, 1.0);
    expect(brokenTask.error, contains('Disk write error'));

    // 401 token revocation unpairs cleanly without infinite retry
    api.uploadHandler = (_, _, _) async {
      throw const HttpException('401');
    };
    await vm2.sendSelectedFiles();
    expect(vm2.phase, ConnectionPhase.unpaired);
    expect(vm2.creds, isNull);
    expect(vm2.currentTab, HomeTab.settings);

    vm.dispose();
    batchVm.dispose();
    vm2.dispose();
  });

  test('Download failure auto-recovers across USB->LAN and exposes Retry on permanent 404', () async {
    final platform = _FakePlatformBridge();
    final store = _FakeCredentialsStore(
      platformBridge: platform,
      initial: const PairCredentials(
        ip: '127.0.0.1',
        lanIp: '192.168.1.5',
        port: 54321,
        token: 'tok-1',
        deviceName: 'PRASAD',
      ),
    );
    var failFirst = true;
    final api = _FakeApiService(
      onlineHosts: {'192.168.1.5'},
      downloadHandler: (creds, file, onProgress) async {
        if (file.id == 'ok_recover' && failFirst) {
          failFirst = false;
          throw const SocketException('Dropped');
        }
        if (file.id == 'missing_404') {
          throw const HttpException('Download failed (404)');
        }
        onProgress(file.size, file.size);
      },
    );
    final repo = _TestSendMeRepository(
      api: api,
      store: store,
      platform: platform,
    );
    final vm = SendMeViewModel(repository: repo);
    await vm.init();

    await vm.downloadFromPc(
      const SharedFileItem(
        id: 'ok_recover',
        name: 'recover.pdf',
        size: 2000,
        addedAt: '01:00',
      ),
    );
    expect(vm.transfers.first.completed, isTrue);

    await vm.downloadFromPc(
      const SharedFileItem(
        id: 'missing_404',
        name: 'gone.pdf',
        size: 100,
        addedAt: '01:01',
      ),
    );
    expect(vm.transfers.first.error, contains('404'));
    expect(vm.transfers.first.sharedFile?.id, 'missing_404');

    vm.dispose();
  });

  testWidgets(
    'Android Retrieve tab renders Orbital Inbox split layout with telemetry and PKT cards',
    (tester) async {
      final platform = _FakePlatformBridge();
      final store = _FakeCredentialsStore(
        platformBridge: platform,
        initial: const PairCredentials(
          ip: '127.0.0.1',
          lanIp: '192.168.1.5',
          port: 54321,
          token: 'tok-1',
          deviceName: 'LAB-PC',
        ),
      );
      final api = _OfferedApiService(
        onlineHosts: {'127.0.0.1'},
        offered: const [
          SharedFileItem(
            id: 'f1',
            name: 'mission_brief.pdf',
            size: 4096,
            addedAt: '08:00:00',
          ),
          SharedFileItem(
            id: 'f2',
            name: 'telemetry_logs.json',
            size: 2048,
            addedAt: '08:01:00',
          ),
        ],
      );
      final repo = _TestSendMeRepository(
        api: api,
        store: store,
        platform: platform,
      );
      final vm = SendMeViewModel(repository: repo);
      await vm.init();

      await tester.pumpWidget(
        MediaQuery(
          data: const MediaQueryData(disableAnimations: true),
          child: MaterialApp(
            theme: buildSendMeTheme(),
            home: SendMeHomeScreen(viewModel: vm),
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.text('RETRIEVE'));
      await tester.pumpAndSettle();

      expect(find.text('ORBITAL INBOX'), findsOneWidget);
      expect(find.text('Payloads'), findsOneWidget);
      expect(find.text('2 READY'), findsOneWidget);
      expect(find.text('TOTAL MASS'), findsOneWidget);
      expect(find.text('LINK RATE'), findsOneWidget);
      expect(find.text('ETA'), findsOneWidget);
      expect(find.text('mission_brief.pdf'), findsOneWidget);
      expect(find.text('telemetry_logs.json'), findsOneWidget);
      expect(find.text('DOCK'), findsNWidgets(2));
      expect(find.text('DROP BAY DESTINATION'), findsOneWidget);
      expect(find.text('RETRIEVE 2 PAYLOADS'), findsOneWidget);
      expect(find.text('ARMED'), findsOneWidget);
      expect(find.text('CHUTE'), findsOneWidget);

      vm.dispose();
    },
  );

  testWidgets(
    'Android Retrieve inbox shows notes, deduplicates downloaded files, supports Clear, and clipboard image staging',
    (tester) async {
      final platform = _FakePlatformBridge();
      final store = _FakeCredentialsStore(
        platformBridge: platform,
        initial: const PairCredentials(
          ip: '127.0.0.1',
          lanIp: '192.168.1.5',
          port: 54321,
          token: 'tok-1',
          deviceName: 'LAB-PC',
        ),
      );
      final api = _OfferedApiService(
        onlineHosts: {'127.0.0.1'},
        offered: const [
          SharedFileItem(
            id: 'f1',
            name: 'drop_me.pdf',
            size: 1024,
            addedAt: '09:00:00',
          ),
        ],
        messages: const [
          TextSnippetItem(
            id: 'm1',
            from: 'PC',
            text: 'https://orbital.example',
            createdAt: '09:01:00',
          ),
        ],
      );
      final repo = _TestSendMeRepository(
        api: api,
        store: store,
        platform: platform,
      );
      final vm = SendMeViewModel(repository: repo);
      await vm.init();

      await tester.pumpWidget(
        MediaQuery(
          data: const MediaQueryData(disableAnimations: true),
          child: MaterialApp(
            theme: buildSendMeTheme(),
            home: SendMeHomeScreen(viewModel: vm),
          ),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.text('RETRIEVE'));
      await tester.pumpAndSettle();

      // Incoming PC note and file both appear inside Orbital Inbox, with dynamic Abort All chip while offered
      expect(find.text('drop_me.pdf'), findsOneWidget);
      expect(find.text('https://orbital.example'), findsOneWidget);
      expect(find.text('COPY'), findsOneWidget);
      expect(find.text('Abort All'), findsOneWidget);
      expect(find.text('DOCK'), findsOneWidget);

      // Default autoReceive is OFF so first-time users see incoming approval + landing sequence
      expect(vm.autoReceive, isFalse);

      // Download transitions row smoothly, plays ONE 5.8s descent, records History, flips Abort All -> Clear, and parks at BAY
      await vm.downloadFromPc(api.offered.first);
      await tester.pump();
      expect(find.text('drop_me.pdf'), findsOneWidget);
      expect(find.text('1 SAVED'), findsOneWidget);
      expect(find.text('SYNC DROP'), findsOneWidget);
      expect(find.text('Clear'), findsOneWidget);
      expect(vm.isDescentPulsing, isTrue);
      await tester.pump(const Duration(seconds: 6));
      expect(vm.isDescentPulsing, isFalse);
      expect(vm.retrieveStage, OrbitalStage.returning);
      expect(vm.history.length, 1);
      expect(vm.history.first.name, 'drop_me.pdf');

      // Clear archives inbox rows & notes -> returns capsule to ARMED sky standby, keeps History intact
      await tester.tap(find.text('Clear'));
      await tester.pump();
      expect(find.text('drop_me.pdf'), findsNothing);
      expect(find.text('https://orbital.example'), findsNothing);
      expect(find.text('Drop bay armed'), findsOneWidget);
      expect(vm.retrieveStage, OrbitalStage.staged);
      expect(vm.history.length, 1);

      // Compact Control tab drops redundant COMMS RELAY card and exposes single-box pairing + Mission Rules
      await tester.tap(find.text('CONTROL'));
      await tester.pumpAndSettle();
      expect(find.text('DISCOVERY & LINK'), findsOneWidget);
      expect(find.text('Mission Rules'), findsOneWidget);
      expect(find.text('COMMS RELAY'), findsNothing);

      // Native clipboard image payload stages cleanly into Transit fairing
      expect(
        vm.stageClipboardPayload({
          'kind': 'file',
          'path': '/tmp/clipboard_test.png',
          'name': 'clipboard_test.png',
          'size': 4096,
        }),
        isTrue,
      );
      expect(vm.selectedFiles.single.name, 'clipboard_test.png');
      expect(vm.currentTab, HomeTab.send);

      vm.dispose();
    },
  );

  testWidgets(
    'Android 17 ACCESS_LOCAL_NETWORK denied prompts once, surfaces ALLOW CTA instead of AP Isolation, and recovers on grant',
    (tester) async {
      final platform = _FakePlatformBridge(
        localNetGranted: false,
        grantOnRequest: false,
      );
      final store = _FakeCredentialsStore(
        platformBridge: platform,
        initial: const PairCredentials(
          ip: '192.168.1.4',
          lanIp: '192.168.1.4',
          port: 54321,
          token: 'tok-1',
          deviceName: 'PRASAD',
        ),
      );
      final api = _FakeApiService(
        onlineHosts: {},
        hostErrors: {
          '192.168.1.4': const SocketException(
            'Connection timed out (errno = 110)',
          ),
        },
        discovered: const [],
      );
      final repo = _TestSendMeRepository(
        api: api,
        store: store,
        platform: platform,
      );
      final vm = SendMeViewModel(repository: repo);
      await vm.init();

      expect(platform.localNetPromptCount, 1);
      expect(vm.localNetworkDenied, isTrue);
      expect(vm.phase, ConnectionPhase.offline);
      expect(vm.offlineReason, contains('Local Network permission denied'));
      expect(vm.offlineReason, isNot(contains('AP Isolation')));

      await tester.pumpWidget(
        MediaQuery(
          data: const MediaQueryData(disableAnimations: true),
          child: MaterialApp(
            theme: buildSendMeTheme(),
            home: SendMeHomeScreen(viewModel: vm),
          ),
        ),
      );
      await tester.pumpAndSettle();

      expect(find.text('ALLOW LOCAL NETWORK'), findsOneWidget);
      await tester.tap(find.text('CONTROL'));
      await tester.pumpAndSettle();
      expect(find.text('ALLOW'), findsOneWidget);

      platform.grantOnRequest = true;
      api.onlineHosts = {'192.168.1.4'};
      await tester.tap(find.text('ALLOW'));
      await tester.pumpAndSettle();

      expect(vm.localNetworkDenied, isFalse);
      expect(vm.phase, ConnectionPhase.connected);
      expect(vm.creds?.ip, '192.168.1.4');

      vm.dispose();
    },
  );

  test('connectOrRecover returns fast from healthy LAN IP and cancels /24 sweep when BLE hits', () async {
    final platform = _FakePlatformBridge(
      bleHits: const [
        BleBeaconHit(
          ip: '192.168.1.4',
          port: 54321,
          nonce: 'deadbeef',
          rssi: -52,
        ),
      ],
    );
    final store = _FakeCredentialsStore(platformBridge: platform);
    final slowApi = _RacingFakeApiService(
      fastWinnerIp: '192.168.1.4',
      hangingIps: {'192.168.1.5', '192.168.137.1'},
    );
    final repo = _TestSendMeRepository(
      api: slowApi,
      store: store,
      platform: platform,
    );
    const saved = PairCredentials(
      ip: '192.168.1.5',
      lanIp: '192.168.1.5',
      knownIps: ['192.168.1.5', '192.168.1.4'],
      port: 54321,
      token: 'tok-1',
      deviceName: 'PRASAD',
    );

    final sw = Stopwatch()..start();
    final (recovered, _) = await repo.connectOrRecover(saved);
    sw.stop();
    expect(recovered.ip, '192.168.1.4');
    // Must not wait for hanging 192.168.1.5 (2.5s) or 192.168.137.1 (2.5s)!
    expect(sw.elapsedMilliseconds, lessThan(800));

    // Now test fallback BLE racing against a hanging /24 sweep.
    final bleSweepApi = _RacingFakeApiService(
      fastWinnerIp: '192.168.1.4',
      hangingIps: {'192.168.1.5', '127.0.0.1', '192.168.137.1'},
      failFastIps: {'192.168.1.5', '127.0.0.1', '192.168.137.1'},
      sweepHangDuration: const Duration(seconds: 3),
    );
    final bleRepo = _TestSendMeRepository(
      api: bleSweepApi,
      store: store,
      platform: platform,
    );
    const movedSaved = PairCredentials(
      ip: '192.168.1.5',
      lanIp: '192.168.1.5',
      port: 54321,
      token: 'tok-1',
      deviceName: 'PRASAD',
    );
    final sw2 = Stopwatch()..start();
    final (bleRecovered, _) = await bleRepo.connectOrRecover(movedSaved);
    sw2.stop();
    expect(bleRecovered.ip, '192.168.1.4');
    expect(sw2.elapsedMilliseconds, lessThan(900));
    await Future<void>.delayed(const Duration(milliseconds: 80));
    expect(bleSweepApi.sweepCancelled, isTrue);
  });

  testWidgets(
    'Transit Clear removes completed LAUNCHED rows and Auto-Clear Completed toggles tab-switch cleanup',
    (tester) async {
      final platform = _MultiPickPlatform(const [
        LocalFileSelection(path: '/tmp/shot.png', name: 'shot.png', size: 2048),
      ]);
      final store = _FakeCredentialsStore(
        platformBridge: platform,
        initial: const PairCredentials(
          ip: '192.168.1.4',
          lanIp: '192.168.1.4',
          port: 54321,
          token: 'tok-1',
          deviceName: 'PRASAD',
        ),
      );
      final api = _FakeApiService(onlineHosts: {'192.168.1.4'});
      final repo = _TestSendMeRepository(
        api: api,
        store: store,
        platform: platform,
      );
      final vm = SendMeViewModel(repository: repo);
      await vm.init();

      await tester.pumpWidget(
        MediaQuery(
          data: const MediaQueryData(disableAnimations: true),
          child: MaterialApp(
            theme: buildSendMeTheme(),
            home: SendMeHomeScreen(viewModel: vm),
          ),
        ),
      );
      await tester.pumpAndSettle();

      // Launch 1 file -> 0 STAGED, LAUNCHED row stays visible, Clear MUST remain visible!
      await vm.pickAndStageFiles();
      await vm.sendSelectedFiles();
      await tester.pump(const Duration(seconds: 7));
      await tester.pumpAndSettle();
      expect(find.text('0 STAGED'), findsOneWidget);
      expect(find.text('shot.png'), findsOneWidget);
      expect(find.text('Clear'), findsOneWidget);
      expect(vm.autoClearDone, isTrue);
      expect(vm.history.length, 1);

      // Default autoClearDone=true clears completed row on leaving Transit (history kept).
      await tester.tap(find.text('CONTROL'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('TRANSIT'));
      await tester.pumpAndSettle();
      expect(find.text('shot.png'), findsNothing);
      expect(vm.history.length, 1);

      // Turn Auto-Clear Completed OFF in Control -> leaving Transit keeps completed row until Clear tap.
      await tester.tap(find.text('CONTROL'));
      await tester.pumpAndSettle();
      expect(find.text('Auto-Clear Completed'), findsOneWidget);
      vm.toggleAutoClearDone();
      expect(vm.autoClearDone, isFalse);

      await tester.tap(find.text('TRANSIT'));
      await tester.pumpAndSettle();
      await vm.pickAndStageFiles();
      await vm.sendSelectedFiles();
      await tester.pump(const Duration(seconds: 7));
      await tester.pumpAndSettle();
      expect(find.text('shot.png'), findsOneWidget);

      await tester.tap(find.text('CONTROL'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('TRANSIT'));
      await tester.pumpAndSettle();
      expect(find.text('shot.png'), findsOneWidget);
      expect(find.text('Clear'), findsOneWidget);

      await tester.tap(find.text('Clear'));
      await tester.pumpAndSettle();
      expect(find.text('shot.png'), findsNothing);
      expect(find.text('Clear'), findsNothing);
      expect(vm.history.length, 2);

      vm.dispose();
    },
  );
}

class _RacingFakeApiService extends SendMeApiService {
  _RacingFakeApiService({
    required this.fastWinnerIp,
    this.hangingIps = const {},
    this.failFastIps = const {},
    this.sweepHangDuration = Duration.zero,
  });

  final String fastWinnerIp;
  final Set<String> hangingIps;
  final Set<String> failFastIps;
  final Duration sweepHangDuration;
  bool sweepCancelled = false;

  @override
  Future<List<DiscoveredHost>> discoverLanHosts({
    int port = 54321,
    bool Function()? shouldCancel,
  }) async {
    for (var i = 0; i < 30; i++) {
      if (shouldCancel?.call() == true) {
        sweepCancelled = true;
        return const [];
      }
      await Future<void>.delayed(
        Duration(milliseconds: sweepHangDuration == Duration.zero ? 1 : 50),
      );
    }
    return const [];
  }

  @override
  Future<SendMeStateSnapshot> fetchState(
    PairCredentials creds, {
    Duration timeout = const Duration(seconds: 5),
  }) async {
    if (failFastIps.contains(creds.ip)) {
      throw const SocketException('Connection refused (errno = 111)');
    }
    if (hangingIps.contains(creds.ip)) {
      await Future<void>.delayed(const Duration(seconds: 2, milliseconds: 500));
      throw TimeoutException('Timed out');
    }
    if (creds.ip == fastWinnerIp) {
      await Future<void>.delayed(const Duration(milliseconds: 25));
      return SendMeStateSnapshot(
        deviceName: 'PRASAD',
        lanIp: fastWinnerIp,
        port: creds.port,
        offeredFiles: const [],
        receivedFiles: const [],
        messages: const [],
      );
    }
    throw const SocketException('Connection refused (errno = 111)');
  }
}

class _OfferedApiService extends _FakeApiService {
  _OfferedApiService({
    super.onlineHosts,
    required this.offered,
    this.messages = const [],
  });

  final List<SharedFileItem> offered;
  final List<TextSnippetItem> messages;

  @override
  Future<SendMeStateSnapshot> fetchState(
    PairCredentials creds, {
    Duration timeout = const Duration(seconds: 5),
  }) async {
    return SendMeStateSnapshot(
      deviceName: creds.deviceName,
      lanIp: '192.168.1.5',
      port: creds.port,
      offeredFiles: offered,
      receivedFiles: const [],
      messages: messages,
    );
  }
}

class _MultiPickPlatform extends _FakePlatformBridge {
  _MultiPickPlatform(this._items);

  final List<LocalFileSelection> _items;

  @override
  Future<List<LocalFileSelection>> pickFiles() async => _items;
}
