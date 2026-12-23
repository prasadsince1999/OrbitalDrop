import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../../../domain/models/sendme_models.dart';
import '../../../core/orbital_components.dart';
import '../../../core/orbital_icons.dart';
import '../../../core/theme.dart';
import '../view_models/sendme_view_model.dart';
import 'orbital_painters.dart';
import 'qr_scanner_screen.dart';

class SendMeHomeScreen extends StatefulWidget {
  const SendMeHomeScreen({super.key, required this.viewModel});

  final SendMeViewModel viewModel;

  @override
  State<SendMeHomeScreen> createState() => _SendMeHomeScreenState();
}

class _SendMeHomeScreenState extends State<SendMeHomeScreen> {
  final _ipCtrl = TextEditingController();
  final _pinCtrl = TextEditingController();
  int _selectedPort = 54321;
  bool _userEditedIp = false;
  String? _lastAutoIp;

  @override
  void dispose() {
    _ipCtrl.dispose();
    _pinCtrl.dispose();
    super.dispose();
  }

  void _syncIpFromDiscovery(SendMeViewModel vm) {
    if (_userEditedIp) return;
    final preferred = vm.creds?.preferredLanIp;
    final candidate = vm.discovered.isNotEmpty
        ? vm.discovered.first.ip
        : preferred;
    if (candidate == null || candidate.isEmpty) return;
    final alreadyListed = vm.discovered.any((h) => h.ip == _ipCtrl.text.trim());
    if (alreadyListed && _ipCtrl.text.trim().isNotEmpty) return;
    if (_lastAutoIp == candidate && _ipCtrl.text.trim() == candidate) return;
    _lastAutoIp = candidate;
    final nextPort = vm.discovered.isNotEmpty
        ? vm.discovered.first.port
        : (vm.creds?.port ?? _selectedPort);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || _userEditedIp) return;
      setState(() {
        _ipCtrl.text = candidate;
        _selectedPort = nextPort;
      });
    });
  }

  Future<void> _openQrScanner(SendMeViewModel vm) async {
    vm.clearBanner();
    // Launch Apple-style circular Orbital Cloud optical scanner first; fall back to Classic Galaxy QR on request.
    try {
      final res = await vm.scanOrbitalCloud();
      if (!mounted) return;
      if (res == null) return;
      if (res['fallback'] != 'qr') {
        final ip = res['ip'] ?? '';
        final pin = res['pin'] ?? '';
        if (ip.isNotEmpty && pin.isNotEmpty) {
          await vm.pairWithHost(ip: ip, port: _selectedPort, pin: pin);
        }
        return;
      }
    } catch (_) {
      // Fallback gracefully to ML Kit QR scanner if device camera bridge fails.
    }
    if (!mounted) return;
    final scanned = await Navigator.of(
      context,
    ).push<String>(MaterialPageRoute(builder: (_) => const QrScannerScreen()));
    if (!mounted || scanned == null || scanned.isEmpty) return;
    await vm.pairWithUrl(scanned);
  }

  Future<void> _promptTextStage(SendMeViewModel vm) async {
    final ctrl = TextEditingController();
    final pal = SendMePalette.of(context);
    final result = await showDialog<String>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: pal.surfaceLow,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(18),
          side: BorderSide(color: pal.border),
        ),
        title: Text(
          'Add Text / Link',
          style: TextStyle(color: pal.text, fontWeight: FontWeight.w700),
        ),
        content: TextField(
          controller: ctrl,
          autofocus: true,
          maxLines: 4,
          style: TextStyle(color: pal.text),
          decoration: const InputDecoration(
            hintText: 'Type message or paste URL...',
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: Text('Cancel', style: TextStyle(color: pal.muted)),
          ),
          FilledButton(
            onPressed: () => Navigator.of(ctx).pop(ctrl.text),
            child: const Text('Stage'),
          ),
        ],
      ),
    );
    ctrl.dispose();
    if (result != null && result.trim().isNotEmpty) {
      vm.stageTextSelection(result);
    }
  }

  Future<void> _openAppPicker(SendMeViewModel vm) async {
    final pal = SendMePalette.of(context);
    final selected = await showModalBottomSheet<List<InstalledAppInfo>>(
      context: context,
      isScrollControlled: true,
      backgroundColor: pal.surfaceLow,
      shape: RoundedRectangleBorder(
        borderRadius: const BorderRadius.vertical(top: Radius.circular(22)),
        side: BorderSide(color: pal.border),
      ),
      builder: (ctx) => _AppPickerSheet(
        loadApps: vm.listInstalledApps,
        loadIcon: vm.getAppIcon,
        pal: pal,
      ),
    );
    if (!mounted || selected == null || selected.isEmpty) return;
    vm.stageInstalledApps(selected);
  }

  Future<void> _pasteFromClipboard(SendMeViewModel vm) async {
    try {
      final payload = await vm.readClipboardPayload();
      if (payload != null) {
        vm.stageClipboardPayload(payload);
        return;
      }
    } catch (_) {
      // Fallback to plain-text Flutter clipboard if native bridge fails.
    }
    final data = await Clipboard.getData(Clipboard.kTextPlain);
    vm.stageClipboardText(data?.text);
  }

  void _showLinkDiagnosticsSheet(SendMeViewModel vm, SendMePalette pal) {
    final targetName = vm.creds?.deviceName ?? 'PC HOST';
    final reason =
        vm.offlineReason ??
        'Ensure OrbitalDrop is open on Windows and both devices share Wi-Fi, Hotspot, or USB ADB bridge.';
    showModalBottomSheet<void>(
      context: context,
      backgroundColor: pal.surfaceLow,
      shape: RoundedRectangleBorder(
        borderRadius: const BorderRadius.vertical(top: Radius.circular(20)),
        side: BorderSide(color: pal.cyan.withValues(alpha: 0.28)),
      ),
      builder: (ctx) => Padding(
        padding: const EdgeInsets.fromLTRB(16, 12, 16, 20),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Center(
              child: Container(
                width: 36,
                height: 4,
                decoration: BoxDecoration(
                  color: pal.border,
                  borderRadius: BorderRadius.circular(2),
                ),
              ),
            ),
            const SizedBox(height: 12),
            OrbitalSectionHeader(
              eyebrow: 'TELEMETRY DIAGNOSTICS',
              title: vm.phase == ConnectionPhase.connected
                  ? 'Link Nominal: $targetName'
                  : 'Signal Lost: $targetName',
              pal: pal,
              badgeText: vm.phase == ConnectionPhase.connected
                  ? 'LIVE'
                  : (vm.reconnectingNow ? 'SYNCING' : 'OFFLINE'),
              badgeColor: vm.phase == ConnectionPhase.connected
                  ? pal.success
                  : (vm.reconnectingNow ? pal.amber : pal.error),
            ),
            const SizedBox(height: 10),
            Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: pal.well,
                borderRadius: BorderRadius.circular(12),
                border: Border.all(
                  color: vm.phase == ConnectionPhase.connected
                      ? pal.success.withValues(alpha: 0.35)
                      : pal.error.withValues(alpha: 0.35),
                ),
              ),
              child: Text(
                vm.phase == ConnectionPhase.connected
                    ? 'Connected over ${vm.creds?.isUsbBridge == true ? "USB ADB Tunnel" : "Wi-Fi / LAN"} (${vm.creds?.ip}:${vm.creds?.port}).'
                    : reason,
                style: TextStyle(
                  fontFamily: 'JetBrainsMono',
                  fontSize: 10.2,
                  height: 1.45,
                  color: pal.text,
                ),
              ),
            ),
            const SizedBox(height: 12),
            Row(
              children: [
                if (vm.localNetworkDenied) ...[
                  Expanded(
                    child: OrbitalPrimaryCta(
                      label: 'ALLOW LOCAL NETWORK',
                      glyph: OrbitalIconKind.shield,
                      pal: pal,
                      height: 46,
                      onPressed: () {
                        Navigator.of(ctx).pop();
                        vm.requestLocalNetworkPermission();
                      },
                    ),
                  ),
                ] else ...[
                  Expanded(
                    child: OrbitalActionButton(
                      label: 'OPEN CONTROL',
                      glyph: OrbitalIconKind.control,
                      pal: pal,
                      accent: pal.cyan,
                      onPressed: () {
                        Navigator.of(ctx).pop();
                        vm.setTab(HomeTab.settings);
                      },
                    ),
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: OrbitalPrimaryCta(
                      label: vm.reconnectingNow ? 'SYNCING…' : 'RETRY LINK',
                      glyph: OrbitalIconKind.reconnect,
                      animateGlyph: vm.reconnectingNow,
                      pal: pal,
                      height: 46,
                      onPressed: () {
                        Navigator.of(ctx).pop();
                        vm.retryConnection(silent: false);
                      },
                    ),
                  ),
                ],
              ],
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.viewModel,
      builder: (context, _) {
        final vm = widget.viewModel;
        _syncIpFromDiscovery(vm);
        final pal = SendMePalette.of(context);
        final incomingCount = vm.pendingOfferedFiles.length;
        final toastText = vm.errorMessage ?? vm.statusMessage;
        final toastIsError = vm.errorMessage != null;

        return Scaffold(
          backgroundColor: const Color(0xFF05070B),
          body: SafeArea(
            child: Container(
              color: pal.bg,
              child: Column(
                children: [
                  _buildHeader(vm, pal),
                  Expanded(
                    child:
                        vm.phase == ConnectionPhase.initializing ||
                            vm.phase == ConnectionPhase.connecting
                        ? Center(
                            child: CircularProgressIndicator(color: pal.cyan),
                          )
                        : Padding(
                            padding: const EdgeInsets.fromLTRB(12, 4, 12, 6),
                            child: switch (vm.currentTab) {
                              HomeTab.send => _buildTransitTab(vm, pal),
                              HomeTab.receive => _buildRetrieveTab(vm, pal),
                              HomeTab.settings => _buildControlTab(
                                context,
                                vm,
                                pal,
                              ),
                            },
                          ),
                  ),
                  _buildTelemetryTicker(vm, pal, toastText, toastIsError),
                  _buildBottomDock(vm, pal, incomingCount),
                ],
              ),
            ),
          ),
        );
      },
    );
  }

  Widget _buildHeader(SendMeViewModel vm, SendMePalette pal) {
    final freqLeft = 'FREQ';
    final displayIp = vm.creds == null
        ? null
        : (vm.phase == ConnectionPhase.offline &&
                  vm.creds!.isUsbBridge &&
                  vm.creds!.preferredLanIp != null
              ? vm.creds!.preferredLanIp!
              : vm.creds!.ip);
    final freqRight = vm.creds != null
        ? '$displayIp:${vm.creds!.port}'
        : 'UNPAIRED';
    final chipDot = switch (vm.phase) {
      ConnectionPhase.connected => pal.success,
      ConnectionPhase.offline => pal.error,
      _ => pal.muted,
    };
    final chipText = switch (vm.phase) {
      ConnectionPhase.connected => vm.creds?.deviceName ?? 'LINKED',
      ConnectionPhase.connecting => 'SYNCING',
      ConnectionPhase.offline => 'OFFLINE',
      ConnectionPhase.unpaired => 'UNPAIRED',
      ConnectionPhase.initializing => 'BOOT',
    };

    return Padding(
      padding: const EdgeInsets.fromLTRB(12, 10, 12, 8),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          const OrbitalLogoMark(size: 38),
          const SizedBox(width: 10),
          Expanded(
            child: Align(
              alignment: Alignment.centerLeft,
              child: FittedBox(
                fit: BoxFit.scaleDown,
                alignment: Alignment.centerLeft,
                child: IntrinsicWidth(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        'ORBITALDROP',
                        maxLines: 1,
                        style: TextStyle(
                          fontFamily: 'JetBrainsMono',
                          fontSize: 15.2,
                          fontWeight: FontWeight.w800,
                          letterSpacing: 1.55,
                          height: 1.08,
                          color: pal.text,
                        ),
                      ),
                      const SizedBox(height: 4),
                      // Left edge (`■ FREQ`) flush with `O`, right edge (`ip:port`) flush with `P`!
                      Row(
                        mainAxisAlignment: MainAxisAlignment.spaceBetween,
                        children: [
                          Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Container(
                                width: 5.0,
                                height: 5.0,
                                decoration: BoxDecoration(
                                  borderRadius: BorderRadius.circular(1),
                                  color: chipDot,
                                ),
                              ),
                              const SizedBox(width: 4.0),
                              Text(
                                freqLeft,
                                style: TextStyle(
                                  fontFamily: 'JetBrainsMono',
                                  fontSize: 7.4,
                                  fontWeight: FontWeight.w700,
                                  letterSpacing: 0.25,
                                  color: pal.cyan.withValues(alpha: 0.85),
                                ),
                              ),
                            ],
                          ),
                          const SizedBox(width: 5),
                          Text(
                            freqRight,
                            style: TextStyle(
                              fontFamily: 'JetBrainsMono',
                              fontSize: 7.4,
                              fontWeight: FontWeight.w600,
                              letterSpacing: 0.15,
                              color: pal.cyan,
                            ),
                          ),
                        ],
                      ),
                    ],
                  ),
                ),
              ),
            ),
          ),
          const SizedBox(width: 8),
          OrbitalNodeBadge(
            tag: vm.phase == ConnectionPhase.connected
                ? 'UPLINK'
                : (vm.phase == ConnectionPhase.offline ? 'ALERT' : 'NODE'),
            label: shortNodeLabel(chipText, maxChars: 9),
            accent: chipDot,
            bgColor: vm.phase == ConnectionPhase.offline
                ? pal.errorContainer
                : const Color(0xFF0A111D),
            textColor: vm.phase == ConnectionPhase.offline
                ? pal.onErrorContainer
                : pal.text,
            height: 38,
            onTap: () => vm.phase == ConnectionPhase.offline
                ? _showLinkDiagnosticsSheet(vm, pal)
                : vm.setTab(HomeTab.settings),
          ),
          const SizedBox(width: 8),
          InkWell(
            borderRadius: BorderRadius.circular(6),
            onTap: () => _openQrScanner(vm),
            child: Tooltip(
              message: 'Orbital Sync Beacon — Pair Device',
              child: Container(
                width: 38,
                height: 38,
                alignment: Alignment.center,
                decoration: BoxDecoration(
                  color: const Color(0xFF0A111D),
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(color: pal.cyan.withValues(alpha: 0.42)),
                ),
                child: OrbitalGlyph(
                  kind: OrbitalIconKind.scanner,
                  color: pal.cyan,
                  size: 21,
                  animate: true,
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildTransitTab(SendMeViewModel vm, SendMePalette pal) {
    final targetName = vm.creds?.deviceName ?? 'TERRA-01';
    final stage = vm.orbitalStage;
    final progress = vm.activeTransferProgress;
    final activeIp = vm.creds == null
        ? null
        : (vm.phase == ConnectionPhase.offline &&
                  vm.creds!.isUsbBridge &&
                  vm.creds!.preferredLanIp != null
              ? vm.creds!.preferredLanIp!
              : vm.creds!.ip);
    final padLabel =
        (vm.creds?.isUsbBridge == true && vm.phase != ConnectionPhase.offline)
        ? 'LUNA-PAD • USB'
        : (activeIp?.startsWith('192.168.137.') == true
              ? 'LUNA-PAD • HOT'
              : 'LUNA-PAD • LAN');
    final stageLabel = switch (stage) {
      OrbitalStage.staged => 'STAGED',
      OrbitalStage.orbit => 'ORBIT',
      OrbitalStage.deploy => 'DEPLOY',
      OrbitalStage.returning => 'RTN',
    };

    // Active & recent outgoing uploads live DIRECTLY INSIDE Payload Staging (zero bottom strip!).
    final uploads = vm.uploadTransfers.take(6).toList();
    final stagingCount = vm.selectedFiles.length + uploads.length;

    return Column(
      children: [
        Expanded(
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              OrbitalRocketBay(
                targetName: targetName,
                padLabel: padLabel,
                linked: vm.phase == ConnectionPhase.connected,
                offline: vm.phase == ConnectionPhase.offline,
                reconnecting: vm.reconnectingNow,
                stage: stage,
                progress: progress,
                pulseToken: vm.launchPulseCount,
                stagedCount: vm.selectedFiles.length,
                stagedColors: vm.selectedFiles.isNotEmpty
                    ? vm.selectedFiles
                          .map((f) => orbitalFileVisual(f.name, pal).$2)
                          .toList()
                    : uploads
                          .map((u) => orbitalFileVisual(u.name, pal).$2)
                          .toList(),
                pal: pal,
                onNodeTap: vm.phase == ConnectionPhase.offline
                    ? () => _showLinkDiagnosticsSheet(vm, pal)
                    : null,
              ),
              const SizedBox(width: 10),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    // Payload Staging + Active Uploads + 5 Working Fairing Tiles
                    Expanded(
                      child: Container(
                        decoration: BoxDecoration(
                          color: pal.surfaceLow,
                          borderRadius: BorderRadius.circular(18),
                          border: Border.all(
                            color: pal.cyan.withValues(alpha: 0.30),
                          ),
                        ),
                        padding: const EdgeInsets.all(10),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            OrbitalSectionHeader(
                              eyebrow: 'PAYLOAD STAGING',
                              title: vm.creds != null
                                  ? 'To ${shortNodeLabel(targetName, maxChars: 10)}'
                                  : 'Fairing Bay',
                              pal: pal,
                              badgeText: '${vm.selectedFiles.length} STAGED',
                              badgeColor: pal.cyan,
                              trailingIcon: OrbitalIconKind.history,
                              onTrailingIcon: () =>
                                  _showHistorySheet(context, vm, pal),
                              actionLabel: vm.canClearTransit ? 'Clear' : null,
                              onAction: vm.clearTransit,
                            ),
                            const SizedBox(height: 8),
                            Expanded(
                              child: stagingCount == 0
                                  ? Container(
                                      padding: const EdgeInsets.all(10),
                                      decoration: BoxDecoration(
                                        color: pal.well,
                                        borderRadius: BorderRadius.circular(11),
                                        border: Border.all(color: pal.border),
                                      ),
                                      alignment: Alignment.center,
                                      child: SingleChildScrollView(
                                        child: Column(
                                          mainAxisSize: MainAxisSize.min,
                                          children: [
                                            OrbitalIconBadge(
                                              glyph: OrbitalIconKind.transit,
                                              accent: pal.cyan,
                                              size: 40,
                                              iconSize: 20,
                                              circular: true,
                                              animate: true,
                                            ),
                                            const SizedBox(height: 8),
                                            Text(
                                              vm.creds != null
                                                  ? 'Fairing ready'
                                                  : 'Pair PC first',
                                              style: TextStyle(
                                                fontSize: 11.8,
                                                fontWeight: FontWeight.w700,
                                                color: pal.text,
                                              ),
                                            ),
                                            const SizedBox(height: 3),
                                            Text(
                                              vm.creds != null
                                                  ? 'Load files below to\nlaunch to $targetName'
                                                  : 'Open Control tab,\nthen load fairing below',
                                              textAlign: TextAlign.center,
                                              style: TextStyle(
                                                fontFamily: 'JetBrainsMono',
                                                fontSize: 8.6,
                                                height: 1.35,
                                                color: pal.muted,
                                              ),
                                            ),
                                            if (vm.phase ==
                                                ConnectionPhase.offline) ...[
                                              const SizedBox(height: 9),
                                              GestureDetector(
                                                behavior:
                                                    HitTestBehavior.opaque,
                                                onTap: () =>
                                                    vm.localNetworkDenied
                                                    ? vm.requestLocalNetworkPermission()
                                                    : _showLinkDiagnosticsSheet(
                                                        vm,
                                                        pal,
                                                      ),
                                                child: OrbitalStatusPill(
                                                  label: vm.localNetworkDenied
                                                      ? 'ALLOW LOCAL NETWORK'
                                                      : (vm.reconnectingNow
                                                            ? 'SYNCING…'
                                                            : 'NO LINK • DETAILS'),
                                                  color: vm.localNetworkDenied
                                                      ? pal.amber
                                                      : (vm.reconnectingNow
                                                            ? pal.amber
                                                            : pal.error),
                                                  showDot: true,
                                                ),
                                              ),
                                            ],
                                          ],
                                        ),
                                      ),
                                    )
                                  : ListView(
                                      padding: EdgeInsets.zero,
                                      children: [
                                        for (
                                          var i = 0;
                                          i < vm.selectedFiles.length;
                                          i++
                                        )
                                          Padding(
                                            padding: const EdgeInsets.only(
                                              bottom: 5,
                                            ),
                                            child: OrbitalPayloadRow(
                                              fileName:
                                                  vm.selectedFiles[i].name,
                                              subtitle:
                                                  '${formatBytes(vm.selectedFiles[i].size)} • STAGED • PKT-${(i + 1).toString().padLeft(2, '0')}',
                                              pal: pal,
                                              onRemove: () =>
                                                  vm.removeSelectedAt(i),
                                            ),
                                          ),
                                        for (final t in uploads)
                                          Padding(
                                            padding: const EdgeInsets.only(
                                              bottom: 5,
                                            ),
                                            child: OrbitalPayloadRow(
                                              fileName: t.name,
                                              subtitle: t.error != null
                                                  ? t.error!
                                                  : (t.completed
                                                        ? '${formatBytes(t.totalBytes)} • LAUNCHED'
                                                        : '${(t.progress * 100).round()}% • ${formatRate(t.bytesPerSec)}'),
                                              pal: pal,
                                              progress: t.completed
                                                  ? null
                                                  : t.progress,
                                              completed: t.completed,
                                              isError: t.error != null,
                                              actionLabel:
                                                  (t.error != null &&
                                                      t.localFile != null)
                                                  ? 'RETRY'
                                                  : null,
                                              onAction:
                                                  (t.error != null &&
                                                      t.localFile != null)
                                                  ? () =>
                                                        vm.retryUploadTask(t.id)
                                                  : null,
                                            ),
                                          ),
                                      ],
                                    ),
                            ),
                            const SizedBox(height: 6),
                            Container(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 8,
                                vertical: 5,
                              ),
                              decoration: BoxDecoration(
                                color: pal.well.withValues(alpha: 0.78),
                                borderRadius: BorderRadius.circular(8),
                                border: Border.all(color: pal.border),
                              ),
                              child: Text(
                                '${vm.selectedFiles.length} ITEM(S) • ${formatBytes(vm.totalSelectedBytes)} READY',
                                textAlign: TextAlign.center,
                                style: TextStyle(
                                  fontFamily: 'JetBrainsMono',
                                  fontSize: 8.2,
                                  color: pal.muted,
                                ),
                              ),
                            ),
                            const SizedBox(height: 7),
                            Divider(height: 1, color: pal.border),
                            const SizedBox(height: 6),
                            Text(
                              'ADD TO FAIRING',
                              style: TextStyle(
                                fontFamily: 'JetBrainsMono',
                                fontSize: 8.0,
                                letterSpacing: 0.7,
                                color: pal.muted,
                              ),
                            ),
                            const SizedBox(height: 5),
                            // 3x2 Fairing Matrix matching OrbitalRocketAndroid.html: File, Media, Folder, Text, Paste, App
                            Row(
                              children: [
                                Expanded(
                                  child: _FairingTile(
                                    glyph: OrbitalIconKind.file,
                                    label: 'FILE',
                                    accent: const Color(0xFFEF4444),
                                    pal: pal,
                                    onTap: vm.pickAndStageFiles,
                                  ),
                                ),
                                const SizedBox(width: 6),
                                Expanded(
                                  child: _FairingTile(
                                    glyph: OrbitalIconKind.media,
                                    label: 'MEDIA',
                                    accent: pal.cyan,
                                    pal: pal,
                                    onTap: vm.pickAndStageMedia,
                                  ),
                                ),
                              ],
                            ),
                            const SizedBox(height: 5),
                            Row(
                              children: [
                                Expanded(
                                  child: _FairingTile(
                                    glyph: OrbitalIconKind.folder,
                                    label: 'FOLDER',
                                    accent: pal.amber,
                                    pal: pal,
                                    onTap: vm.pickAndStageFolder,
                                  ),
                                ),
                                const SizedBox(width: 6),
                                Expanded(
                                  child: _FairingTile(
                                    glyph: OrbitalIconKind.textLink,
                                    label: 'TEXT',
                                    accent: pal.success,
                                    pal: pal,
                                    onTap: () => _promptTextStage(vm),
                                  ),
                                ),
                              ],
                            ),
                            const SizedBox(height: 5),
                            Row(
                              children: [
                                Expanded(
                                  child: _FairingTile(
                                    glyph: OrbitalIconKind.paste,
                                    label: 'PASTE',
                                    accent: pal.purple,
                                    pal: pal,
                                    onTap: () => _pasteFromClipboard(vm),
                                  ),
                                ),
                                const SizedBox(width: 6),
                                Expanded(
                                  child: _FairingTile(
                                    glyph: OrbitalIconKind.appGrid,
                                    label: 'APP',
                                    accent: const Color(0xFFF472B6),
                                    pal: pal,
                                    onTap: () => _openAppPicker(vm),
                                  ),
                                ),
                              ],
                            ),
                          ],
                        ),
                      ),
                    ),
                    const SizedBox(height: 7),
                    OrbitalStageStrip(
                      stage: stage,
                      labels: const ['STAGED', 'ORBIT', 'DEPLOY', 'RTN'],
                      progress: progress,
                      active: vm.isLaunchPulsing || vm.sending,
                      pal: pal,
                    ),
                    const SizedBox(height: 7),
                    OrbitalPrimaryCta(
                      label: vm.sending
                          ? '$stageLabel...'
                          : vm.selectedFiles.isEmpty
                          ? 'LAUNCH'
                          : vm.selectedFiles.length == 1
                          ? 'LAUNCH 1 PAYLOAD'
                          : 'LAUNCH ${vm.selectedFiles.length} PAYLOADS',
                      glyph: OrbitalIconKind.transit,
                      pal: pal,
                      busy: vm.sending,
                      onPressed: vm.selectedFiles.isEmpty
                          ? null
                          : vm.sendSelectedFiles,
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  /// Exact mirror of the Windows compact split-screen `Retrieve` tab + Orbital Inbox reference box!
  Widget _buildRetrieveTab(SendMeViewModel vm, SendMePalette pal) {
    final offered = vm.pendingOfferedFiles;
    final downloads = vm.downloadTransfers.take(10).toList();
    final inboxMsgs = vm.visibleInboxMessages;
    final activeDl = vm.activeDownload;
    final totalMass =
        offered.fold<int>(0, (sum, f) => sum + f.size) +
        downloads.fold<int>(0, (sum, t) => sum + t.totalBytes);
    final peer = vm.creds?.deviceName ?? 'PC HOST';
    final linkLabel = vm.creds?.isUsbBridge == true ? 'USB' : 'TCP LAN';
    final rateValue = activeDl != null
        ? formatRate(activeDl.bytesPerSec)
        : (vm.lastRxRateBps != null
              ? formatRate(vm.lastRxRateBps!)
              : linkLabel);
    final etaValue = activeDl != null
        ? formatEta(activeDl.etaSecs)
        : (offered.isNotEmpty
              ? 'READY'
              : (downloads.isNotEmpty ? '00:00' : '—'));
    final badgeText = activeDl != null
        ? 'RX LIVE'
        : (offered.isNotEmpty
              ? '${offered.length} READY'
              : (downloads.isNotEmpty
                    ? '${downloads.length} SAVED'
                    : '0 READY'));
    final badgeColor = activeDl != null
        ? pal.cyan
        : (offered.isNotEmpty
              ? const Color(0xFFFF9266)
              : (downloads.isNotEmpty ? pal.success : const Color(0xFFFF9266)));
    final inboxEmpty =
        offered.isEmpty && downloads.isEmpty && inboxMsgs.isEmpty;

    return Column(
      children: [
        Expanded(
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              OrbitalParachuteBay(
                peerLabel: peer,
                linkLabel: linkLabel,
                armed: vm.phase == ConnectionPhase.connected,
                offline: vm.phase == ConnectionPhase.offline,
                reconnecting: vm.reconnectingNow,
                receiving: activeDl != null || vm.isDescentPulsing,
                hasPayload:
                    downloads.any((t) => t.completed && t.error == null) &&
                    offered.isEmpty,
                hasPending: offered.isNotEmpty,
                stage: vm.retrieveStage,
                progress: vm.activeDownloadProgress,
                pulseToken: vm.descentPulseCount,
                pal: pal,
                onNodeTap: vm.phase == ConnectionPhase.offline
                    ? () => _showLinkDiagnosticsSheet(vm, pal)
                    : null,
              ),
              const SizedBox(width: 10),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    // Exact Orbital Inbox Reference Box
                    Expanded(
                      child: Container(
                        decoration: BoxDecoration(
                          color: pal.surfaceLow,
                          borderRadius: BorderRadius.circular(18),
                          border: Border.all(
                            color: pal.cyan.withValues(alpha: 0.28),
                          ),
                        ),
                        padding: const EdgeInsets.all(10),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            OrbitalSectionHeader(
                              eyebrow: 'ORBITAL INBOX',
                              title: 'Payloads',
                              pal: pal,
                              trailingIcon: OrbitalIconKind.history,
                              onTrailingIcon: () =>
                                  _showHistorySheet(context, vm, pal),
                              actionLabel: offered.isNotEmpty
                                  ? 'Abort All'
                                  : (vm.canClearRetrieveInbox ? 'Clear' : null),
                              actionColor: offered.isNotEmpty
                                  ? pal.error
                                  : pal.orange,
                              onAction: offered.isNotEmpty
                                  ? vm.dropAllOffered
                                  : vm.clearRetrieveInbox,
                              badgeText: badgeText,
                              badgeColor: badgeColor,
                            ),
                            const SizedBox(height: 8),
                            OrbitalTelemetryStrip(
                              cells: [
                                (
                                  'TOTAL MASS',
                                  formatBytes(totalMass),
                                  pal.text,
                                ),
                                ('LINK RATE', rateValue, pal.cyan),
                                ('ETA', etaValue, pal.success),
                              ],
                              pal: pal,
                            ),
                            const SizedBox(height: 8),
                            Expanded(
                              child: inboxEmpty
                                  ? Container(
                                      padding: const EdgeInsets.all(10),
                                      decoration: BoxDecoration(
                                        color: pal.well,
                                        borderRadius: BorderRadius.circular(11),
                                        border: Border.all(color: pal.border),
                                      ),
                                      alignment: Alignment.center,
                                      child: SingleChildScrollView(
                                        child: Column(
                                          mainAxisSize: MainAxisSize.min,
                                          children: [
                                            OrbitalIconBadge(
                                              glyph:
                                                  vm.phase ==
                                                      ConnectionPhase.offline
                                                  ? (vm.reconnectingNow
                                                        ? OrbitalIconKind
                                                              .reconnect
                                                        : OrbitalIconKind
                                                              .wifiOff)
                                                  : OrbitalIconKind.inbox,
                                              accent:
                                                  vm.phase ==
                                                      ConnectionPhase.offline
                                                  ? (vm.reconnectingNow
                                                        ? pal.amber
                                                        : pal.error)
                                                  : pal.cyan,
                                              size: 40,
                                              iconSize: 19,
                                              circular: true,
                                              animate: true,
                                            ),
                                            const SizedBox(height: 8),
                                            Text(
                                              vm.phase ==
                                                      ConnectionPhase.offline
                                                  ? 'Waiting for ${shortNodeLabel(peer, maxChars: 10)}'
                                                  : 'Drop bay armed',
                                              style: TextStyle(
                                                fontSize: 11.8,
                                                fontWeight: FontWeight.w700,
                                                color: pal.text,
                                              ),
                                            ),
                                            const SizedBox(height: 3),
                                            Text(
                                              vm.phase ==
                                                      ConnectionPhase.offline
                                                  ? (vm.reconnectingNow
                                                        ? 'Scanning USB & Wi-Fi link…'
                                                        : 'Tap pill below for retry\nor link diagnostics')
                                                  : 'Waiting for payload from\n${shortNodeLabel(peer, maxChars: 12)}',
                                              textAlign: TextAlign.center,
                                              style: TextStyle(
                                                fontFamily: 'JetBrainsMono',
                                                fontSize: 8.4,
                                                height: 1.35,
                                                color: pal.muted,
                                              ),
                                            ),
                                            const SizedBox(height: 9),
                                            GestureDetector(
                                              behavior: HitTestBehavior.opaque,
                                              onTap: () =>
                                                  vm.phase ==
                                                      ConnectionPhase.offline
                                                  ? (vm.localNetworkDenied
                                                        ? vm.requestLocalNetworkPermission()
                                                        : _showLinkDiagnosticsSheet(
                                                            vm,
                                                            pal,
                                                          ))
                                                  : vm.refreshState(),
                                              child: OrbitalStatusPill(
                                                label:
                                                    vm.phase ==
                                                        ConnectionPhase.offline
                                                    ? (vm.localNetworkDenied
                                                          ? 'ALLOW LOCAL NETWORK'
                                                          : (vm.reconnectingNow
                                                                ? 'SYNCING…'
                                                                : 'OFFLINE • RETRY'))
                                                    : '$linkLabel • ARMED',
                                                color:
                                                    vm.phase ==
                                                        ConnectionPhase.offline
                                                    ? ((vm.reconnectingNow ||
                                                              vm.localNetworkDenied)
                                                          ? pal.amber
                                                          : pal.error)
                                                    : (vm.phase ==
                                                              ConnectionPhase
                                                                  .connected
                                                          ? pal.success
                                                          : pal.cyan),
                                                showDot: true,
                                              ),
                                            ),
                                          ],
                                        ),
                                      ),
                                    )
                                  : ListView(
                                      padding: EdgeInsets.zero,
                                      children: [
                                        for (var i = 0; i < offered.length; i++)
                                          Padding(
                                            padding: const EdgeInsets.only(
                                              bottom: 5,
                                            ),
                                            child: OrbitalPayloadRow(
                                              fileName: offered[i].name,
                                              subtitle:
                                                  '${formatBytes(offered[i].size)} • ${shortNodeLabel(peer)} • PKT-${(i + 1).toString().padLeft(2, '0')}',
                                              pal: pal,
                                              actionLabel: 'DOCK',
                                              onAction: () =>
                                                  vm.downloadFromPc(offered[i]),
                                              onRemove: () =>
                                                  vm.dismissOfferedFile(
                                                    offered[i].id,
                                                  ),
                                            ),
                                          ),
                                        for (final dl in downloads)
                                          Padding(
                                            padding: const EdgeInsets.only(
                                              bottom: 5,
                                            ),
                                            child: OrbitalPayloadRow(
                                              fileName: dl.name,
                                              subtitle: dl.error != null
                                                  ? dl.error!
                                                  : (dl.completed
                                                        ? '${formatBytes(dl.totalBytes)} • SAVED'
                                                        : '${(dl.progress * 100).round()}% • ${formatRate(dl.bytesPerSec)}'),
                                              pal: pal,
                                              progress: dl.completed
                                                  ? null
                                                  : dl.progress,
                                              completed: dl.completed,
                                              isError: dl.error != null,
                                              actionLabel:
                                                  (dl.error != null &&
                                                      dl.sharedFile != null)
                                                  ? 'RETRY'
                                                  : (dl.completed
                                                        ? 'OPEN'
                                                        : null),
                                              onAction:
                                                  (dl.error != null &&
                                                      dl.sharedFile != null)
                                                  ? () => vm.retryDownloadTask(
                                                      dl.id,
                                                    )
                                                  : (dl.completed
                                                        ? () =>
                                                              vm.openSavedFile(
                                                                dl.name,
                                                              )
                                                        : null),
                                            ),
                                          ),
                                        for (final m in inboxMsgs)
                                          Padding(
                                            padding: const EdgeInsets.only(
                                              bottom: 5,
                                            ),
                                            child: OrbitalPayloadRow(
                                              fileName: m.text,
                                              subtitle:
                                                  'NOTE • ${shortNodeLabel(m.from, maxChars: 8)} • ${m.createdAt}',
                                              pal: pal,
                                              actionLabel: 'COPY',
                                              onAction: () async {
                                                await Clipboard.setData(
                                                  ClipboardData(text: m.text),
                                                );
                                                if (!mounted) return;
                                                vm.showNotice('Note copied');
                                              },
                                            ),
                                          ),
                                      ],
                                    ),
                            ),
                            const SizedBox(height: 6),
                            Divider(height: 1, color: pal.border),
                            const SizedBox(height: 7),
                            OrbitalDestBox(
                              label: 'DROP BAY DESTINATION',
                              pathText: 'Downloads/OrbitalDrop',
                              pal: pal,
                              actionLabel: 'Refresh',
                              onAction: () => vm.refreshState(),
                            ),
                            const SizedBox(height: 7),
                            OrbitalPrimaryCta(
                              label: offered.isEmpty
                                  ? 'SYNC DROP'
                                  : offered.length == 1
                                  ? 'RETRIEVE 1 PAYLOAD'
                                  : 'RETRIEVE ${offered.length} PAYLOADS',
                              glyph: OrbitalIconKind.download,
                              pal: pal,
                              calmIdle: offered.isEmpty,
                              height: 38,
                              onPressed: () {
                                if (offered.isNotEmpty) {
                                  vm.retrieveAllPending();
                                } else {
                                  vm.refreshState();
                                }
                              },
                            ),
                          ],
                        ),
                      ),
                    ),
                    const SizedBox(height: 7),
                    OrbitalStageStrip(
                      stage: vm.retrieveStage,
                      labels: const ['ARMED', 'ENTRY', 'CHUTE', 'BAY'],
                      progress: vm.activeDownloadProgress,
                      active: activeDl != null || vm.isDescentPulsing,
                      pal: pal,
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  void _showHistorySheet(
    BuildContext context,
    SendMeViewModel vm,
    SendMePalette pal,
  ) {
    showModalBottomSheet<void>(
      context: context,
      backgroundColor: pal.surfaceLow,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(18)),
      ),
      builder: (ctx) {
        return ListenableBuilder(
          listenable: vm,
          builder: (ctx, _) {
            final items = vm.history;
            return SafeArea(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(14, 12, 14, 14),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        OrbitalGlyph(
                          kind: OrbitalIconKind.history,
                          color: pal.cyan,
                          size: 16,
                        ),
                        const SizedBox(width: 8),
                        Text(
                          'MISSION HISTORY',
                          style: TextStyle(
                            fontFamily: 'JetBrainsMono',
                            fontSize: 11.5,
                            fontWeight: FontWeight.w800,
                            color: pal.text,
                          ),
                        ),
                        const Spacer(),
                        if (items.isNotEmpty)
                          Material(
                            color: pal.tile,
                            borderRadius: BorderRadius.circular(6),
                            child: InkWell(
                              borderRadius: BorderRadius.circular(6),
                              onTap: vm.clearHistory,
                              child: Container(
                                height: 22,
                                alignment: Alignment.center,
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 8,
                                ),
                                decoration: BoxDecoration(
                                  borderRadius: BorderRadius.circular(6),
                                  border: Border.all(
                                    color: pal.error.withValues(alpha: 0.7),
                                  ),
                                ),
                                child: Text(
                                  'Clear',
                                  style: TextStyle(
                                    fontFamily: 'JetBrainsMono',
                                    fontSize: 8.8,
                                    fontWeight: FontWeight.w800,
                                    color: pal.error,
                                  ),
                                ),
                              ),
                            ),
                          ),
                        const SizedBox(width: 12),
                        GestureDetector(
                          onTap: () => Navigator.of(ctx).pop(),
                          child: Text(
                            'Close',
                            style: TextStyle(
                              fontFamily: 'JetBrainsMono',
                              fontSize: 9.5,
                              color: pal.muted,
                            ),
                          ),
                        ),
                      ],
                    ),
                    const SizedBox(height: 8),
                    Divider(height: 1, color: pal.border),
                    const SizedBox(height: 8),
                    if (items.isEmpty)
                      Padding(
                        padding: const EdgeInsets.symmetric(vertical: 28),
                        child: Text(
                          'No archived transfers yet.\nMetadata only — saved files stay in Downloads.',
                          textAlign: TextAlign.center,
                          style: TextStyle(
                            fontFamily: 'JetBrainsMono',
                            fontSize: 9.5,
                            color: pal.muted,
                          ),
                        ),
                      )
                    else
                      ConstrainedBox(
                        constraints: const BoxConstraints(maxHeight: 320),
                        child: ListView.separated(
                          shrinkWrap: true,
                          itemCount: items.length,
                          separatorBuilder: (_, _) => const SizedBox(height: 5),
                          itemBuilder: (_, i) {
                            final h = items[i];
                            final isTx = h.direction == 'tx';
                            final col = isTx ? pal.orange : pal.success;
                            return Container(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 9,
                                vertical: 7,
                              ),
                              decoration: BoxDecoration(
                                color: pal.well,
                                borderRadius: BorderRadius.circular(9),
                                border: Border.all(color: pal.border),
                              ),
                              child: Row(
                                children: [
                                  Container(
                                    width: 24,
                                    height: 16,
                                    alignment: Alignment.center,
                                    decoration: BoxDecoration(
                                      color: col.withValues(alpha: 0.16),
                                      borderRadius: BorderRadius.circular(4),
                                    ),
                                    child: Text(
                                      isTx ? 'TX' : 'RX',
                                      style: TextStyle(
                                        fontFamily: 'JetBrainsMono',
                                        fontSize: 7.4,
                                        fontWeight: FontWeight.w800,
                                        color: col,
                                      ),
                                    ),
                                  ),
                                  const SizedBox(width: 8),
                                  Expanded(
                                    child: Column(
                                      crossAxisAlignment:
                                          CrossAxisAlignment.start,
                                      children: [
                                        Text(
                                          h.name,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: TextStyle(
                                            fontSize: 10.5,
                                            fontWeight: FontWeight.w600,
                                            color: pal.text,
                                          ),
                                        ),
                                        Text(
                                          '${formatBytes(h.size)} • ${shortNodeLabel(h.peer, maxChars: 8)} • ${h.at}',
                                          style: TextStyle(
                                            fontFamily: 'JetBrainsMono',
                                            fontSize: 7.8,
                                            color: pal.muted,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                  if (!isTx && !h.name.startsWith('Note:'))
                                    GestureDetector(
                                      onTap: () => vm.openSavedFile(h.name),
                                      child: Padding(
                                        padding: const EdgeInsets.only(left: 8),
                                        child: Text(
                                          'OPEN',
                                          style: TextStyle(
                                            fontFamily: 'JetBrainsMono',
                                            fontSize: 8.8,
                                            fontWeight: FontWeight.w800,
                                            color: pal.cyan,
                                          ),
                                        ),
                                      ),
                                    ),
                                ],
                              ),
                            );
                          },
                        ),
                      ),
                  ],
                ),
              ),
            );
          },
        );
      },
    );
  }

  Widget _buildControlTab(
    BuildContext context,
    SendMeViewModel vm,
    SendMePalette pal,
  ) {
    final isPaired = vm.creds != null;
    final hostCount = vm.discovered.length;

    return LayoutBuilder(
      builder: (context, constraints) {
        return SingleChildScrollView(
          padding: const EdgeInsets.only(bottom: 6),
          child: ConstrainedBox(
            constraints: BoxConstraints(
              minHeight: (constraints.maxHeight - 6).clamp(0.0, 2000.0),
            ),
            child: IntrinsicHeight(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  // 1. COMPACT SINGLE-BOX DISCOVERY & SYNC CONSOLE (zero bloat, 2-up action rows!)
                  OrbitalControlCard(
                    pal: pal,
                    padding: const EdgeInsets.all(11),
                    borderAlpha: 0.34,
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        OrbitalSectionHeader(
                          eyebrow: 'DISCOVERY & LINK',
                          title: isPaired
                              ? 'Linked: ${shortNodeLabel(vm.creds!.deviceName, maxChars: 12)}'
                              : 'Pair Windows Host',
                          pal: pal,
                          badgeText: vm.scanning
                              ? 'SCANNING'
                              : (isPaired
                                    ? (vm.phase == ConnectionPhase.connected
                                          ? 'LINKED'
                                          : 'PAIRED')
                                    : '$hostCount FOUND'),
                          badgeColor: isPaired
                              ? (vm.phase == ConnectionPhase.connected
                                    ? pal.success
                                    : pal.amber)
                              : (hostCount > 0 ? pal.success : pal.cyan),
                        ),
                        if (vm.phase == ConnectionPhase.offline ||
                            vm.localNetworkDenied) ...[
                          const SizedBox(height: 8),
                          _InlineOfflineBanner(vm: vm, pal: pal),
                        ],
                        const SizedBox(height: 9),
                        // Full-width LAN scan button (QR/Cloud scanner lives exclusively in the top header)
                        SizedBox(
                          width: double.infinity,
                          child: OrbitalActionButton(
                            label: vm.scanning ? 'SCANNING...' : 'SCAN LAN',
                            glyph: OrbitalIconKind.radar,
                            animateGlyph: vm.scanning,
                            pal: pal,
                            accent: pal.cyan,
                            height: 40,
                            onPressed: vm.scanning ? null : vm.scanNetwork,
                          ),
                        ),
                        const SizedBox(height: 8),
                        // Compact Nearby PCs strip (single-line chips when found; slim hint when empty)
                        if (vm.discovered.isEmpty && !vm.scanning)
                          Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 9,
                              vertical: 7,
                            ),
                            decoration: BoxDecoration(
                              color: pal.well,
                              borderRadius: BorderRadius.circular(9),
                              border: Border.all(color: pal.border),
                            ),
                            child: Row(
                              children: [
                                OrbitalGlyph(
                                  kind: OrbitalIconKind.radar,
                                  size: 14,
                                  color: pal.cyan,
                                ),
                                const SizedBox(width: 7),
                                Expanded(
                                  child: Text(
                                    'Tap Scan LAN while OrbitalDrop runs on Windows.',
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: TextStyle(
                                      fontSize: 9.8,
                                      color: pal.muted,
                                    ),
                                  ),
                                ),
                              ],
                            ),
                          )
                        else
                          Wrap(
                            spacing: 6,
                            runSpacing: 6,
                            children: [
                              for (final host in vm.discovered)
                                InkWell(
                                  borderRadius: BorderRadius.circular(9),
                                  onTap: () {
                                    vm.clearBanner();
                                    setState(() {
                                      _ipCtrl.text = host.ip;
                                      _selectedPort = host.port;
                                      _userEditedIp = true;
                                    });
                                  },
                                  child: Container(
                                    padding: const EdgeInsets.symmetric(
                                      horizontal: 9,
                                      vertical: 6,
                                    ),
                                    decoration: BoxDecoration(
                                      color: _ipCtrl.text == host.ip
                                          ? pal.cyan.withValues(alpha: 0.14)
                                          : pal.well,
                                      borderRadius: BorderRadius.circular(9),
                                      border: Border.all(
                                        color: _ipCtrl.text == host.ip
                                            ? pal.cyan
                                            : pal.border,
                                      ),
                                    ),
                                    child: Row(
                                      mainAxisSize: MainAxisSize.min,
                                      children: [
                                        OrbitalGlyph(
                                          kind: host.ip == '127.0.0.1'
                                              ? OrbitalIconKind.usb
                                              : OrbitalIconKind.hotspot,
                                          size: 13.5,
                                          color: host.ip == '127.0.0.1'
                                              ? pal.success
                                              : pal.cyan,
                                        ),
                                        const SizedBox(width: 6),
                                        Text(
                                          '${shortNodeLabel(host.deviceName, maxChars: 10)} • ${host.ip}',
                                          style: TextStyle(
                                            fontFamily: 'JetBrainsMono',
                                            fontSize: 9.2,
                                            fontWeight: FontWeight.w700,
                                            color: pal.text,
                                          ),
                                        ),
                                      ],
                                    ),
                                  ),
                                ),
                            ],
                          ),
                        const SizedBox(height: 9),
                        // Compact 1-row IP + 6-digit PIN inputs
                        Row(
                          crossAxisAlignment: CrossAxisAlignment.end,
                          children: [
                            Expanded(
                              flex: 16,
                              child: OrbitalInputField(
                                label: 'PC IP (OR 127.0.0.1 USB)',
                                controller: _ipCtrl,
                                pal: pal,
                                keyboardType: TextInputType.url,
                                hintText: '192.168.1.5',
                                onChanged: (_) => _userEditedIp = true,
                              ),
                            ),
                            const SizedBox(width: 7),
                            Expanded(
                              flex: 10,
                              child: OrbitalInputField(
                                label: '6-DIGIT PIN',
                                controller: _pinCtrl,
                                pal: pal,
                                keyboardType: TextInputType.number,
                                maxLength: 6,
                                hintText: '000000',
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: 9),
                        // Compact 2-up Connect & Paste row
                        Row(
                          children: [
                            Expanded(
                              flex: 14,
                              child: OrbitalPrimaryCta(
                                label: 'CONNECT & PAIR',
                                glyph: OrbitalIconKind.linkPair,
                                pal: pal,
                                height: 40,
                                onPressed: () => vm.pairWithHost(
                                  ip: _ipCtrl.text,
                                  port: _selectedPort,
                                  pin: _pinCtrl.text,
                                ),
                              ),
                            ),
                            const SizedBox(width: 7),
                            Expanded(
                              flex: 10,
                              child: OrbitalActionButton(
                                label: 'PASTE LINK',
                                glyph: OrbitalIconKind.paste,
                                pal: pal,
                                accent: pal.purple,
                                height: 40,
                                onPressed: () async {
                                  final data = await Clipboard.getData(
                                    Clipboard.kTextPlain,
                                  );
                                  final txt = data?.text ?? '';
                                  if (txt.isEmpty) {
                                    vm.showNotice(
                                      'Clipboard is empty',
                                      isError: true,
                                    );
                                    return;
                                  }
                                  await vm.pairWithUrl(txt);
                                },
                              ),
                            ),
                          ],
                        ),
                        if (isPaired) ...[
                          const SizedBox(height: 7),
                          Row(
                            children: [
                              Expanded(
                                child: OrbitalActionButton(
                                  label: 'RECONNECT',
                                  glyph: OrbitalIconKind.reconnect,
                                  pal: pal,
                                  accent: pal.cyan,
                                  height: 36,
                                  onPressed: vm.retryConnection,
                                ),
                              ),
                              const SizedBox(width: 7),
                              Expanded(
                                child: OrbitalActionButton(
                                  label: 'UNPAIR PC',
                                  glyph: OrbitalIconKind.unlink,
                                  pal: pal,
                                  accent: pal.error,
                                  height: 36,
                                  onPressed: vm.unpair,
                                ),
                              ),
                            ],
                          ),
                        ],
                      ],
                    ),
                  ),
                  const SizedBox(height: 10),
                  // 2. FLEXIBLE FULL-HEIGHT MISSION RULES CARD (fills smoothly down to dock — zero empty void online or offline!)
                  Expanded(
                    child: OrbitalControlCard(
                      pal: pal,
                      padding: const EdgeInsets.symmetric(
                        horizontal: 11,
                        vertical: 10,
                      ),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          OrbitalSectionHeader(
                            eyebrow: 'PREFERENCES',
                            title: 'Mission Rules',
                            pal: pal,
                          ),
                          const SizedBox(height: 10),
                          Expanded(
                            child: Column(
                              mainAxisAlignment: MainAxisAlignment.spaceEvenly,
                              children: [
                                _PrefToggleRow(
                                  glyph: OrbitalIconKind.autoAccept,
                                  accent: vm.autoReceive
                                      ? pal.success
                                      : pal.cyan,
                                  title: 'Quick Save (Auto-Receive)',
                                  subtitle: vm.autoReceive
                                      ? 'Auto-save incoming payloads'
                                      : 'Hold in Inbox until SAVE',
                                  value: vm.autoReceive,
                                  pal: pal,
                                  onChanged: (_) => vm.toggleAutoReceive(),
                                ),
                                Divider(height: 1, color: pal.border),
                                _PrefToggleRow(
                                  glyph: OrbitalIconKind.autoSwitch,
                                  accent: vm.autoSwitchRetrieve
                                      ? pal.cyan
                                      : pal.muted,
                                  title: 'Auto-Switch to Retrieve',
                                  subtitle: 'Open Drop Bay when PC sends',
                                  value: vm.autoSwitchRetrieve,
                                  pal: pal,
                                  onChanged: (_) =>
                                      vm.toggleAutoSwitchRetrieve(),
                                ),
                                Divider(height: 1, color: pal.border),
                                _PrefToggleRow(
                                  glyph: OrbitalIconKind.bolt,
                                  accent: vm.instantSend
                                      ? pal.success
                                      : pal.orange,
                                  title: 'Instant Launch on Pick',
                                  subtitle: vm.instantSend
                                      ? 'Fire rocket right after picking'
                                      : 'Stage files inside fairing first',
                                  value: vm.instantSend,
                                  pal: pal,
                                  onChanged: (_) => vm.toggleInstantSend(),
                                ),
                                Divider(height: 1, color: pal.border),
                                _PrefToggleRow(
                                  glyph: OrbitalIconKind.history,
                                  accent: vm.autoClearDone
                                      ? pal.cyan
                                      : pal.muted,
                                  title: 'Auto-Clear Completed',
                                  subtitle: vm.autoClearDone
                                      ? 'Clear finished rows on tab switch'
                                      : 'Keep rows until you tap Clear',
                                  value: vm.autoClearDone,
                                  pal: pal,
                                  onChanged: (_) => vm.toggleAutoClearDone(),
                                ),
                              ],
                            ),
                          ),
                          const SizedBox(height: 8),
                          OrbitalDestBox(
                            label: 'DROP BAY FOLDER',
                            pathText: 'Downloads/OrbitalDrop',
                            pal: pal,
                          ),
                        ],
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }

  /// Permanent fixed-height aerospace status/notification strip above the dock (zero overlap, zero layout jump!).
  Widget _buildTelemetryTicker(
    SendMeViewModel vm,
    SendMePalette pal,
    String? toastText,
    bool toastIsError,
  ) {
    final hasToast = toastText != null && toastText.isNotEmpty;
    final fg = hasToast
        ? (toastIsError ? pal.error : pal.cyan)
        : (vm.phase == ConnectionPhase.connected
              ? pal.success
              : (vm.phase == ConnectionPhase.offline ? pal.error : pal.muted));
    final bg = hasToast
        ? (toastIsError
              ? pal.errorContainer.withValues(alpha: 0.96)
              : const Color(0xFF0B1829))
        : const Color(0xFF070A10);
    final borderCol = hasToast
        ? fg.withValues(alpha: 0.65)
        : pal.border.withValues(alpha: 0.85);
    final idleLabel = switch (vm.phase) {
      ConnectionPhase.connected =>
        vm.creds?.isUsbBridge == true
            ? 'LINK NOMINAL • USB BRIDGE'
            : 'LINK NOMINAL • ${vm.creds?.ip ?? "LAN"}:${vm.creds?.port ?? 54321}',
      ConnectionPhase.connecting => 'SYNCING UPLINK...',
      ConnectionPhase.offline => 'UPLINK OFFLINE • AUTO-RETRY ARMED',
      ConnectionPhase.unpaired => 'NO NODE PAIRED • OPEN CONTROL TO LINK',
      ConnectionPhase.initializing => 'BOOTING TELEMETRY...',
    };

    return Container(
      height: 26,
      margin: const EdgeInsets.fromLTRB(12, 0, 12, 6),
      padding: const EdgeInsets.symmetric(horizontal: 10),
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: borderCol),
      ),
      child: Row(
        children: [
          Container(
            width: 5.5,
            height: 5.5,
            decoration: BoxDecoration(shape: BoxShape.circle, color: fg),
          ),
          const SizedBox(width: 7),
          Expanded(
            child: Text(
              hasToast ? toastText : idleLabel,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: TextStyle(
                fontFamily: 'JetBrainsMono',
                fontSize: 8.6,
                fontWeight: hasToast ? FontWeight.w600 : FontWeight.w500,
                color: fg,
              ),
            ),
          ),
          if (hasToast) ...[
            const SizedBox(width: 4),
            GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTap: vm.clearBanner,
              child: Padding(
                padding: const EdgeInsets.all(4),
                child: OrbitalGlyph(
                  kind: OrbitalIconKind.close,
                  size: 11.5,
                  color: fg,
                ),
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildBottomDock(
    SendMeViewModel vm,
    SendMePalette pal,
    int incomingCount,
  ) {
    final items = [
      (HomeTab.receive, 'RETRIEVE', OrbitalIconKind.retrieve, incomingCount),
      (
        HomeTab.send,
        'TRANSIT',
        OrbitalIconKind.transit,
        vm.selectedFiles.length,
      ),
      (HomeTab.settings, 'CONTROL', OrbitalIconKind.control, 0),
    ];

    return Container(
      margin: const EdgeInsets.fromLTRB(12, 0, 12, 10),
      padding: const EdgeInsets.all(5),
      decoration: BoxDecoration(
        color: const Color(0xFF090C12),
        borderRadius: BorderRadius.circular(16),
        border: Border.all(color: pal.border),
      ),
      child: Row(
        children: [
          for (final item in items)
            Expanded(
              child: InkWell(
                borderRadius: BorderRadius.circular(12),
                onTap: () => vm.setTab(item.$1),
                child: Container(
                  padding: const EdgeInsets.symmetric(vertical: 8),
                  decoration: BoxDecoration(
                    color: vm.currentTab == item.$1
                        ? pal.surfaceContainer
                        : Colors.transparent,
                    borderRadius: BorderRadius.circular(12),
                    border: Border.all(
                      color: vm.currentTab == item.$1
                          ? pal.cyan.withValues(alpha: 0.45)
                          : Colors.transparent,
                    ),
                  ),
                  child: Stack(
                    alignment: Alignment.center,
                    clipBehavior: Clip.none,
                    children: [
                      if (vm.currentTab == item.$1)
                        Positioned(
                          top: -8,
                          child: Container(
                            width: 30,
                            height: 2,
                            decoration: BoxDecoration(
                              color: pal.cyan,
                              borderRadius: BorderRadius.circular(2),
                            ),
                          ),
                        ),
                      Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          OrbitalGlyph(
                            kind: item.$3,
                            size: 18,
                            color: vm.currentTab == item.$1
                                ? (item.$1 == HomeTab.send
                                      ? pal.orange
                                      : pal.cyan)
                                : pal.muted,
                          ),
                          const SizedBox(height: 2),
                          Text(
                            item.$2,
                            style: TextStyle(
                              fontFamily: 'JetBrainsMono',
                              fontSize: 9.5,
                              fontWeight: vm.currentTab == item.$1
                                  ? FontWeight.w700
                                  : FontWeight.w500,
                              color: vm.currentTab == item.$1
                                  ? pal.text
                                  : pal.muted,
                            ),
                          ),
                        ],
                      ),
                      if (item.$4 > 0)
                        Positioned(
                          right: 16,
                          top: -2,
                          child: Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 5,
                              vertical: 1,
                            ),
                            decoration: BoxDecoration(
                              color: pal.cyan,
                              borderRadius: BorderRadius.circular(99),
                            ),
                            child: Text(
                              '${item.$4}',
                              style: const TextStyle(
                                fontFamily: 'JetBrainsMono',
                                fontSize: 8.5,
                                fontWeight: FontWeight.w800,
                                color: Color(0xFF07090E),
                              ),
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

class _FairingTile extends StatelessWidget {
  const _FairingTile({
    required this.glyph,
    required this.label,
    required this.accent,
    required this.pal,
    required this.onTap,
  });

  final OrbitalIconKind glyph;
  final String label;
  final Color accent;
  final SendMePalette pal;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    return InkWell(
      onTap: onTap,
      child: Container(
        height: 34,
        decoration: BoxDecoration(
          color: pal.tile,
          borderRadius: BorderRadius.circular(7),
          border: Border.all(color: pal.tileBorder),
        ),
        padding: const EdgeInsets.symmetric(horizontal: 6),
        child: Row(
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            OrbitalGlyph(kind: glyph, size: 14.5, color: accent),
            const SizedBox(width: 5),
            Flexible(
              child: Text(
                label,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontFamily: 'JetBrainsMono',
                  fontSize: 9.0,
                  fontWeight: FontWeight.w700,
                  color: pal.text,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _AppPickerSheet extends StatefulWidget {
  const _AppPickerSheet({
    required this.loadApps,
    required this.loadIcon,
    required this.pal,
  });

  final Future<List<InstalledAppInfo>> Function() loadApps;
  final Future<Uint8List?> Function(String packageName) loadIcon;
  final SendMePalette pal;

  @override
  State<_AppPickerSheet> createState() => _AppPickerSheetState();
}

class _AppPickerSheetState extends State<_AppPickerSheet> {
  List<InstalledAppInfo> _all = const [];
  final Map<String, Uint8List?> _iconCache = {};
  final Set<String> _iconInFlight = {};
  final Set<String> _picked = {};
  String _query = '';
  bool _loading = true;
  String? _error;

  void _ensureIcon(String pkg) {
    if (_iconCache.containsKey(pkg) || _iconInFlight.contains(pkg)) return;
    _iconInFlight.add(pkg);
    widget.loadIcon(pkg).then((bytes) {
      if (!mounted) return;
      _iconInFlight.remove(pkg);
      setState(() {
        _iconCache[pkg] = bytes;
      });
    });
  }

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final list = await widget.loadApps();
      if (!mounted) return;
      setState(() {
        _all = list;
        _loading = false;
      });
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _error = '$e';
        _loading = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final pal = widget.pal;
    final filtered = _query.trim().isEmpty
        ? _all
        : _all
              .where(
                (a) =>
                    a.label.toLowerCase().contains(_query.toLowerCase()) ||
                    a.packageName.toLowerCase().contains(_query.toLowerCase()),
              )
              .toList();
    return Container(
      height: MediaQuery.of(context).size.height * 0.72,
      padding: const EdgeInsets.fromLTRB(14, 12, 14, 14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Center(
            child: Container(
              width: 36,
              height: 4,
              decoration: BoxDecoration(
                color: pal.border,
                borderRadius: BorderRadius.circular(2),
              ),
            ),
          ),
          const SizedBox(height: 10),
          OrbitalSectionHeader(
            eyebrow: 'APK LAUNCHER',
            title: 'Stage Installed Apps',
            pal: pal,
            badgeText: '${_picked.length} PICKED',
            badgeColor: const Color(0xFFF472B6),
          ),
          const SizedBox(height: 8),
          TextField(
            style: TextStyle(color: pal.text, fontSize: 13),
            decoration: InputDecoration(
              prefixIcon: Padding(
                padding: const EdgeInsets.all(13),
                child: OrbitalGlyph(
                  kind: OrbitalIconKind.search,
                  size: 16,
                  color: pal.muted,
                ),
              ),
              hintText: 'Search installed apps...',
            ),
            onChanged: (v) => setState(() => _query = v),
          ),
          const SizedBox(height: 8),
          Expanded(
            child: _loading
                ? Center(child: CircularProgressIndicator(color: pal.cyan))
                : (_error != null
                      ? Center(
                          child: Text(
                            _error!,
                            style: TextStyle(color: pal.error),
                          ),
                        )
                      : ListView.separated(
                          itemCount: filtered.length,
                          separatorBuilder: (_, _) => const SizedBox(height: 5),
                          itemBuilder: (_, idx) {
                            final app = filtered[idx];
                            final checked = _picked.contains(app.packageName);
                            _ensureIcon(app.packageName);
                            final iconBytes = _iconCache[app.packageName];
                            return InkWell(
                              borderRadius: BorderRadius.circular(10),
                              onTap: () => setState(() {
                                if (checked) {
                                  _picked.remove(app.packageName);
                                } else {
                                  _picked.add(app.packageName);
                                }
                              }),
                              child: Container(
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 10,
                                  vertical: 8,
                                ),
                                decoration: BoxDecoration(
                                  color: checked
                                      ? const Color(0xFFF472B6)
                                            .withValues(alpha: 0.12)
                                      : pal.well,
                                  borderRadius: BorderRadius.circular(10),
                                  border: Border.all(
                                    color: checked
                                        ? const Color(0xFFF472B6)
                                        : pal.border,
                                  ),
                                ),
                                child: Row(
                                  children: [
                                    OrbitalGlyph(
                                      kind: checked
                                          ? OrbitalIconKind.checkBoxOn
                                          : OrbitalIconKind.checkBoxOff,
                                      size: 19,
                                      color: checked
                                          ? const Color(0xFFF472B6)
                                          : pal.muted,
                                    ),
                                    const SizedBox(width: 9),
                                    ClipRRect(
                                      borderRadius: BorderRadius.circular(8),
                                      child: Container(
                                        width: 34,
                                        height: 34,
                                        color: pal.tile,
                                        alignment: Alignment.center,
                                        child: iconBytes != null
                                            ? Image.memory(
                                                iconBytes,
                                                width: 34,
                                                height: 34,
                                                fit: BoxFit.cover,
                                                gaplessPlayback: true,
                                              )
                                            : OrbitalGlyph(
                                                kind:
                                                    OrbitalIconKind.androidNode,
                                                size: 18,
                                                color: pal.muted,
                                              ),
                                      ),
                                    ),
                                    const SizedBox(width: 10),
                                    Expanded(
                                      child: Column(
                                        crossAxisAlignment:
                                            CrossAxisAlignment.start,
                                        children: [
                                          Text(
                                            app.label,
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: TextStyle(
                                              fontSize: 12.5,
                                              fontWeight: FontWeight.w600,
                                              color: pal.text,
                                            ),
                                          ),
                                          Text(
                                            '${formatBytes(app.size)} • ${app.packageName}',
                                            maxLines: 1,
                                            overflow: TextOverflow.ellipsis,
                                            style: TextStyle(
                                              fontFamily: 'JetBrainsMono',
                                              fontSize: 9.0,
                                              color: pal.muted,
                                            ),
                                          ),
                                        ],
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                            );
                          },
                        )),
          ),
          const SizedBox(height: 10),
          OrbitalPrimaryCta(
            label: _picked.isEmpty
                ? 'SELECT APPS TO STAGE'
                : _picked.length == 1
                ? 'STAGE 1 APK'
                : 'STAGE ${_picked.length} APKS',
            glyph: OrbitalIconKind.appGrid,
            pal: pal,
            onPressed: _picked.isEmpty
                ? null
                : () {
                    final chosen = _all
                        .where((a) => _picked.contains(a.packageName))
                        .toList();
                    Navigator.of(context).pop(chosen);
                  },
          ),
        ],
      ),
    );
  }
}

class _PrefToggleRow extends StatelessWidget {
  const _PrefToggleRow({
    required this.glyph,
    required this.accent,
    required this.title,
    required this.subtitle,
    required this.value,
    required this.pal,
    required this.onChanged,
  });

  final OrbitalIconKind glyph;
  final Color accent;
  final String title;
  final String subtitle;
  final bool value;
  final SendMePalette pal;
  final ValueChanged<bool> onChanged;

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        OrbitalIconBadge(glyph: glyph, accent: accent, size: 28, iconSize: 15),
        const SizedBox(width: 10),
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                title,
                style: TextStyle(
                  fontSize: 12.0,
                  fontWeight: FontWeight.w700,
                  color: pal.text,
                ),
              ),
              Text(
                subtitle,
                style: TextStyle(
                  fontFamily: 'JetBrainsMono',
                  fontSize: 8.3,
                  color: pal.muted,
                ),
              ),
            ],
          ),
        ),
        OrbitalSquareSwitch(value: value, onChanged: onChanged, pal: pal),
      ],
    );
  }
}

class _InlineOfflineBanner extends StatelessWidget {
  const _InlineOfflineBanner({required this.vm, required this.pal});

  final SendMeViewModel vm;
  final SendMePalette pal;

  @override
  Widget build(BuildContext context) {
    final targetName = vm.creds?.deviceName ?? 'PC HOST';
    final permDenied = vm.localNetworkDenied;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 9),
      decoration: BoxDecoration(
        color: pal.errorContainer,
        borderRadius: BorderRadius.circular(11),
        border: Border.all(
          color: (permDenied ? pal.amber : pal.error).withValues(alpha: 0.45),
        ),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        children: [
          OrbitalGlyph(
            kind: permDenied
                ? OrbitalIconKind.shield
                : (vm.reconnectingNow
                      ? OrbitalIconKind.reconnect
                      : OrbitalIconKind.wifiOff),
            color: (permDenied || vm.reconnectingNow) ? pal.amber : pal.error,
            size: 17,
            animate: !permDenied,
          ),
          const SizedBox(width: 9),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(
                  permDenied
                      ? 'Local Network access needed'
                      : (vm.reconnectingNow
                            ? 'Syncing with $targetName…'
                            : 'Signal lost • $targetName'),
                  style: TextStyle(
                    fontSize: 11.2,
                    fontWeight: FontWeight.w700,
                    color: pal.onErrorContainer,
                  ),
                ),
                if (permDenied)
                  Text(
                    'Android 17+ blocks Wi-Fi LAN discovery until granted.',
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontFamily: 'JetBrainsMono',
                      fontSize: 8.4,
                      height: 1.35,
                      color: pal.onErrorContainer.withValues(alpha: 0.88),
                    ),
                  )
                else if (vm.offlineReason != null)
                  Text(
                    vm.offlineReason!,
                    maxLines: 3,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontFamily: 'JetBrainsMono',
                      fontSize: 8.4,
                      height: 1.35,
                      color: pal.onErrorContainer.withValues(alpha: 0.88),
                    ),
                  ),
              ],
            ),
          ),
          const SizedBox(width: 6),
          TextButton(
            onPressed: permDenied
                ? vm.requestLocalNetworkPermission
                : (vm.reconnectingNow ? null : vm.retryConnection),
            style: TextButton.styleFrom(
              minimumSize: const Size(48, 40),
              padding: const EdgeInsets.symmetric(horizontal: 8),
            ),
            child: vm.reconnectingNow && !permDenied
                ? SizedBox(
                    width: 14,
                    height: 14,
                    child: CircularProgressIndicator(
                      strokeWidth: 2,
                      color: pal.amber,
                    ),
                  )
                : Text(
                    permDenied ? 'ALLOW' : 'RETRY',
                    style: TextStyle(
                      fontFamily: 'JetBrainsMono',
                      fontSize: 9.5,
                      fontWeight: FontWeight.w800,
                      color: permDenied ? pal.amber : pal.orange,
                    ),
                  ),
          ),
        ],
      ),
    );
  }
}
