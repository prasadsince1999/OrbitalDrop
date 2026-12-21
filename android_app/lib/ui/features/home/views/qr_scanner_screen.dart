import 'package:flutter/material.dart';
import 'package:mobile_scanner/mobile_scanner.dart';

import '../../../core/orbital_icons.dart';
import '../../../core/theme.dart';

class QrScannerScreen extends StatefulWidget {
  const QrScannerScreen({super.key});

  @override
  State<QrScannerScreen> createState() => _QrScannerScreenState();
}

class _QrScannerScreenState extends State<QrScannerScreen> {
  final MobileScannerController _controller = MobileScannerController(
    formats: const [BarcodeFormat.qrCode],
  );
  bool _handled = false;

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  void _onDetect(BarcodeCapture capture) {
    if (_handled) return;
    for (final barcode in capture.barcodes) {
      final raw = barcode.rawValue?.trim() ?? '';
      if (raw.isEmpty) continue;
      final uri = Uri.tryParse(raw);
      if (uri != null &&
          uri.host.isNotEmpty &&
          (uri.queryParameters['token']?.isNotEmpty ?? false)) {
        _handled = true;
        Navigator.of(context).pop(raw);
        return;
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final pal = SendMePalette.of(context);
    return Scaffold(
      appBar: AppBar(
        backgroundColor: pal.bg,
        title: Text(
          'Scan Galaxy QR',
          style: TextStyle(
            fontFamily: 'JetBrainsMono',
            fontSize: 14,
            color: pal.text,
            fontWeight: FontWeight.w700,
          ),
        ),
        actions: [
          IconButton(
            tooltip: 'Toggle Flashlight',
            icon: OrbitalGlyph(
              kind: OrbitalIconKind.bolt,
              color: pal.cyan,
              size: 20,
            ),
            onPressed: () => _controller.toggleTorch(),
          ),
        ],
      ),
      body: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Expanded(
              child: ClipRRect(
                borderRadius: BorderRadius.circular(24),
                child: Stack(
                  fit: StackFit.expand,
                  children: [
                    MobileScanner(
                      controller: _controller,
                      onDetect: _onDetect,
                      errorBuilder: (context, error) {
                        return Container(
                          color: pal.surfaceLow,
                          alignment: Alignment.center,
                          padding: const EdgeInsets.all(24),
                          child: Column(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              OrbitalGlyph(
                                kind: OrbitalIconKind.cameraOff,
                                size: 42,
                                color: pal.error,
                              ),
                              const SizedBox(height: 12),
                              Text(
                                'Camera unavailable (${error.errorCode.name}). Grant camera access or enter the 6-digit PIN.',
                                textAlign: TextAlign.center,
                                style: TextStyle(color: pal.text),
                              ),
                            ],
                          ),
                        );
                      },
                    ),
                    Center(
                      child: Container(
                        width: 242,
                        height: 242,
                        decoration: BoxDecoration(
                          borderRadius: BorderRadius.circular(32),
                          border: Border.all(
                            color: pal.cyan.withValues(alpha: 0.90),
                            width: 2.5,
                          ),
                          boxShadow: [
                            BoxShadow(
                              color: pal.cyan.withValues(alpha: 0.28),
                              blurRadius: 24,
                              spreadRadius: 2,
                            ),
                          ],
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(height: 14),
            Container(
              padding: const EdgeInsets.all(14),
              decoration: BoxDecoration(
                color: pal.surfaceLow,
                borderRadius: BorderRadius.circular(16),
                border: Border.all(color: pal.cyan.withValues(alpha: 0.28)),
              ),
              child: Row(
                children: [
                  OrbitalGlyph(
                    kind: OrbitalIconKind.spark,
                    color: pal.cyan,
                    size: 24,
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Text(
                      'Open Cloud / QR on Windows OrbitalDrop and align the Galaxy QR inside the reticle.',
                      style: TextStyle(
                        fontFamily: 'JetBrainsMono',
                        color: pal.muted,
                        fontSize: 10.6,
                        height: 1.4,
                      ),
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
