import 'dart:math' as math;

import 'package:flutter/material.dart';

/// Bespoke aerospace vector icons shared identically with the Windows `src/orbital_icons.rs` set.
/// Uniform 1.65px geometric stroke on a 24x24 viewBox with subtle duotone fills — zero stock icons.
enum OrbitalIconKind {
  retrieve,
  transit,
  control,
  file,
  media,
  folder,
  textLink,
  paste,
  appGrid,
  radar,
  cloudBeacon,
  shield,
  shieldVerified,
  usb,
  hotspot,
  bolt,
  autoAccept,
  autoSwitch,
  autoCopy,
  linkPair,
  unlink,
  reconnect,
  code,
  archive,
  apk,
  inbox,
  download,
  check,
  close,
  alert,
  arrowForward,
  search,
  wifiOff,
  cameraOff,
  spark,
  checkBoxOn,
  checkBoxOff,
  androidNode,
  circleDot,
  scanner,
  history,
}

class OrbitalGlyph extends StatefulWidget {
  const OrbitalGlyph({
    super.key,
    required this.kind,
    required this.color,
    this.size = 18,
    this.animate = false,
  });

  final OrbitalIconKind kind;
  final Color color;
  final double size;
  final bool animate;

  @override
  State<OrbitalGlyph> createState() => _OrbitalGlyphState();
}

class _OrbitalGlyphState extends State<OrbitalGlyph>
    with SingleTickerProviderStateMixin {
  AnimationController? _ctrl;

  bool get _shouldAnimate {
    if (!widget.animate) return false;
    return !MediaQuery.disableAnimationsOf(context);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _syncTicker();
  }

  @override
  void didUpdateWidget(covariant OrbitalGlyph oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.animate != widget.animate) {
      _syncTicker();
    }
  }

  void _syncTicker() {
    if (_shouldAnimate) {
      _ctrl ??= AnimationController(
        vsync: this,
        duration: const Duration(milliseconds: 2400),
      )..repeat();
    } else {
      _ctrl?.dispose();
      _ctrl = null;
    }
  }

  @override
  void dispose() {
    _ctrl?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final ctrl = _ctrl;
    if (ctrl == null) {
      return SizedBox(
        width: widget.size,
        height: widget.size,
        child: CustomPaint(
          painter: _OrbitalGlyphPainter(
            kind: widget.kind,
            color: widget.color,
            phase: 0,
            animated: false,
          ),
        ),
      );
    }
    return AnimatedBuilder(
      animation: ctrl,
      builder: (_, _) => SizedBox(
        width: widget.size,
        height: widget.size,
        child: CustomPaint(
          painter: _OrbitalGlyphPainter(
            kind: widget.kind,
            color: widget.color,
            phase: ctrl.value,
            animated: true,
          ),
        ),
      ),
    );
  }
}

class _OrbitalGlyphPainter extends CustomPainter {
  const _OrbitalGlyphPainter({
    required this.kind,
    required this.color,
    required this.phase,
    required this.animated,
  });

  final OrbitalIconKind kind;
  final Color color;
  final double phase;
  final bool animated;

  @override
  void paint(Canvas canvas, Size size) {
    final s = size.width / 24.0;
    final sw = (1.65 * s).clamp(1.15, 2.4);
    final st = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = sw
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final thin = Paint()
      ..color = color.withValues(alpha: 0.56)
      ..style = PaintingStyle.stroke
      ..strokeWidth = (sw * 0.82).clamp(0.95, 2.0)
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    final soft = Paint()
      ..color = color.withValues(alpha: 0.18)
      ..style = PaintingStyle.fill;
    final fill = Paint()
      ..color = color
      ..style = PaintingStyle.fill;

    Offset p(double x, double y) => Offset(x * s, y * s);
    Path poly(List<(double, double)> pts, {bool close = true}) {
      final path = Path()..moveTo(pts.first.$1 * s, pts.first.$2 * s);
      for (final (x, y) in pts.skip(1)) {
        path.lineTo(x * s, y * s);
      }
      if (close) path.close();
      return path;
    }

    switch (kind) {
      case OrbitalIconKind.retrieve:
      case OrbitalIconKind.download:
        canvas.drawLine(p(12, 3.5), p(12, 14.5), st);
        canvas.drawPath(
          poly([(7.5, 10.5), (12, 15), (16.5, 10.5)], close: false),
          st,
        );
        final bay = poly([(4, 16.5), (6, 20.5), (18, 20.5), (20, 16.5)]);
        canvas.drawPath(bay, soft);
        canvas.drawPath(
          poly([
            (4, 15.5),
            (4, 19),
            (6, 20.5),
            (18, 20.5),
            (20, 19),
            (20, 15.5),
          ], close: false),
          st,
        );
      case OrbitalIconKind.transit:
        final dy = animated ? -1.1 * math.sin(phase * 2 * math.pi) : 0.0;
        final hull = poly([
          (12, 3 + dy),
          (15.8, 9.5 + dy),
          (15.8, 16 + dy),
          (8.2, 16 + dy),
          (8.2, 9.5 + dy),
        ]);
        canvas.drawPath(hull, soft);
        canvas.drawPath(hull, st);
        canvas.drawPath(
          poly([
            (8.2, 12.5 + dy),
            (4.5, 16.5 + dy),
            (8.2, 16 + dy),
          ], close: false),
          st,
        );
        canvas.drawPath(
          poly([
            (15.8, 12.5 + dy),
            (19.5, 16.5 + dy),
            (15.8, 16 + dy),
          ], close: false),
          st,
        );
        canvas.drawCircle(p(12, 10 + dy), 1.6 * s, fill);
        final flame = animated
            ? 2.6 + 1.4 * math.sin(phase * 8 * math.pi).abs()
            : 3.4;
        canvas.drawPath(
          poly([
            (9.8, 18.2 + dy),
            (12, 18.2 + dy + flame),
            (14.2, 18.2 + dy),
          ], close: false),
          st,
        );
      case OrbitalIconKind.control:
        for (final (y, kx) in [(6.5, 9.0), (12.0, 15.5), (17.5, 10.5)]) {
          canvas.drawLine(p(3.5, y), p(20.5, y), thin);
          final r = RRect.fromRectAndRadius(
            Rect.fromCenter(center: p(kx, y), width: 4.4 * s, height: 4.4 * s),
            Radius.circular(1.0 * s),
          );
          canvas.drawRRect(r, soft);
          canvas.drawRRect(r, st);
        }
      case OrbitalIconKind.file:
        final doc = poly([
          (6, 3.5),
          (14.5, 3.5),
          (18.5, 7.5),
          (18.5, 20.5),
          (6, 20.5),
        ]);
        canvas.drawPath(doc, soft);
        canvas.drawPath(doc, st);
        canvas.drawPath(
          poly([(14.2, 3.5), (14.2, 7.8), (18.5, 7.8)], close: false),
          st,
        );
        canvas.drawLine(p(9, 12.2), p(15.5, 12.2), thin);
        canvas.drawLine(p(9, 15.6), p(14, 15.6), thin);
      case OrbitalIconKind.media:
        final frame = RRect.fromRectAndRadius(
          Rect.fromLTRB(3.5 * s, 5 * s, 20.5 * s, 19 * s),
          Radius.circular(2.4 * s),
        );
        canvas.drawRRect(frame, soft);
        canvas.drawRRect(frame, st);
        canvas.drawPath(
          poly([
            (5.5, 17.5),
            (9.8, 12.2),
            (13, 15.5),
            (15.8, 11.4),
            (19, 17.5),
          ], close: false),
          st,
        );
        canvas.drawCircle(p(8.2, 9), 1.5 * s, fill);
      case OrbitalIconKind.folder:
        final pod = poly([
          (3.5, 6),
          (10, 6),
          (12, 8.5),
          (20.5, 8.5),
          (20.5, 18.8),
          (3.5, 18.8),
        ]);
        canvas.drawPath(pod, soft);
        canvas.drawPath(pod, st);
        canvas.drawLine(p(4.5, 11.8), p(19.5, 11.8), thin);
      case OrbitalIconKind.textLink:
      case OrbitalIconKind.linkPair:
        canvas.drawPath(
          poly([
            (9.8, 14.8),
            (6.5, 18.1),
            (4.5, 16.1),
            (7.8, 12.8),
          ], close: false),
          st,
        );
        canvas.drawPath(
          poly([
            (14.2, 9.2),
            (17.5, 5.9),
            (19.5, 7.9),
            (16.2, 11.2),
          ], close: false),
          st,
        );
        canvas.drawLine(p(8.6, 15.4), p(15.4, 8.6), st);
      case OrbitalIconKind.unlink:
        canvas.drawPath(
          poly([
            (9.4, 14.8),
            (6.5, 17.8),
            (4.5, 15.8),
            (7.4, 12.8),
          ], close: false),
          st,
        );
        canvas.drawPath(
          poly([
            (14.6, 9.2),
            (17.5, 6.2),
            (19.5, 8.2),
            (16.6, 11.2),
          ], close: false),
          st,
        );
        canvas.drawLine(p(5.5, 5.5), p(18.5, 18.5), st);
      case OrbitalIconKind.paste:
        final tray = RRect.fromRectAndRadius(
          Rect.fromLTRB(5.5 * s, 6 * s, 18.5 * s, 20.5 * s),
          Radius.circular(2.2 * s),
        );
        canvas.drawRRect(tray, soft);
        canvas.drawRRect(tray, st);
        canvas.drawRRect(
          RRect.fromRectAndRadius(
            Rect.fromLTRB(8.5 * s, 3.8 * s, 15.5 * s, 7.5 * s),
            Radius.circular(1.2 * s),
          ),
          fill,
        );
        canvas.drawLine(p(8.6, 12.5), p(15.4, 12.5), thin);
        canvas.drawLine(p(8.6, 16), p(13.4, 16), thin);
      case OrbitalIconKind.appGrid:
        for (final (x, y) in [
          (5.0, 5.0),
          (13.4, 5.0),
          (5.0, 13.4),
          (13.4, 13.4),
        ]) {
          final r = RRect.fromRectAndRadius(
            Rect.fromLTWH(x * s, y * s, 5.6 * s, 5.6 * s),
            Radius.circular(1.4 * s),
          );
          canvas.drawRRect(r, soft);
          canvas.drawRRect(r, st);
        }
      case OrbitalIconKind.radar:
        canvas.drawCircle(p(12, 12), 8.6 * s, thin);
        canvas.drawCircle(p(12, 12), 4.8 * s, st);
        final ang = animated ? phase * 2 * math.pi : -math.pi * 0.25;
        canvas.drawLine(
          p(12, 12),
          p(12 + math.cos(ang) * 8.2, 12 + math.sin(ang) * 8.2),
          st,
        );
        if (animated) {
          canvas.drawArc(
            Rect.fromCircle(center: p(12, 12), radius: 6.8 * s),
            ang - 0.65,
            0.65,
            false,
            Paint()
              ..color = color.withValues(alpha: 0.30)
              ..style = PaintingStyle.stroke
              ..strokeWidth = (sw * 1.1).clamp(1.1, 2.2),
          );
        }
        final bp = animated
            ? 0.55 + 0.45 * math.cos(phase * 2 * math.pi).abs()
            : 1.0;
        canvas.drawCircle(
          p(16.8, 7.5),
          (1.2 + 0.5 * bp) * s,
          Paint()..color = color.withValues(alpha: bp),
        );
      case OrbitalIconKind.cloudBeacon:
        final breathe = animated
            ? 1.0 + 0.08 * math.sin(phase * 2 * math.pi)
            : 1.0;
        canvas.drawCircle(p(12, 12), 5.2 * s * breathe, st);
        canvas.drawCircle(p(12, 12), 1.9 * s * (0.94 + 0.1 * breathe), fill);
        final orbA = animated
            ? phase * 2 * math.pi - math.pi * 0.5
            : -math.pi * 0.5;
        canvas.drawCircle(
          p(12 + math.cos(orbA) * 7.2, 12 + math.sin(orbA) * 7.2),
          1.3 * s,
          fill,
        );
        final pad = animated ? 8.2 + 0.65 * math.sin(phase * 2 * math.pi) : 8.6;
        for (final (sx, sy) in [
          (-1.0, -1.0),
          (1.0, -1.0),
          (-1.0, 1.0),
          (1.0, 1.0),
        ]) {
          final bx = 12 + sx * pad;
          final by = 12 + sy * pad;
          canvas.drawPath(
            poly([
              (bx, by - sy * 3.2),
              (bx, by),
              (bx - sx * 3.2, by),
            ], close: false),
            st,
          );
        }
      case OrbitalIconKind.shield:
      case OrbitalIconKind.shieldVerified:
        final sh = poly([
          (12, 3.2),
          (19, 6),
          (18.2, 13.5),
          (12, 20.5),
          (5.8, 13.5),
          (5, 6),
        ]);
        canvas.drawPath(sh, soft);
        canvas.drawPath(sh, st);
        if (kind == OrbitalIconKind.shieldVerified) {
          canvas.drawPath(
            poly([(8.8, 12.2), (11.2, 14.8), (15.8, 9.6)], close: false),
            st,
          );
        } else {
          canvas.drawLine(p(12, 8.2), p(12, 13.2), st);
          canvas.drawCircle(p(12, 16), 1.1 * s, fill);
        }
      case OrbitalIconKind.usb:
        canvas.drawLine(p(12, 4), p(12, 19.5), st);
        canvas.drawPath(
          poly([(9.6, 6.6), (12, 3.6), (14.4, 6.6)], close: false),
          st,
        );
        canvas.drawCircle(p(12, 19.2), 2.1 * s, fill);
        canvas.drawPath(
          poly([(12, 14.8), (7.5, 11.6), (7.5, 9)], close: false),
          thin,
        );
        canvas.drawCircle(p(7.5, 8.6), 1.5 * s, fill);
        canvas.drawPath(
          poly([(12, 13.4), (16.5, 10.6), (16.5, 8.2)], close: false),
          thin,
        );
        canvas.drawRect(
          Rect.fromCenter(
            center: p(16.5, 7.8),
            width: 2.8 * s,
            height: 2.8 * s,
          ),
          fill,
        );
      case OrbitalIconKind.hotspot:
        canvas.drawCircle(p(12, 12.6), 1.9 * s, fill);
        canvas.drawLine(p(12, 14.5), p(12, 20), st);
        canvas.drawLine(p(9, 20), p(15, 20), thin);
        final a1 = animated
            ? 0.42 + 0.58 * math.max(0.0, math.sin(phase * 4 * math.pi))
            : 1.0;
        final a2 = animated
            ? 0.25 + 0.75 * math.max(0.0, math.sin(phase * 4 * math.pi - 1.1))
            : 0.56;
        canvas.drawArc(
          Rect.fromCircle(center: p(12, 12.6), radius: 5.2 * s),
          -math.pi * 0.85,
          math.pi * 0.70,
          false,
          Paint()
            ..color = color.withValues(alpha: a1)
            ..style = PaintingStyle.stroke
            ..strokeWidth = sw
            ..strokeCap = StrokeCap.round,
        );
        canvas.drawArc(
          Rect.fromCircle(center: p(12, 12.6), radius: 8.6 * s),
          -math.pi * 0.82,
          math.pi * 0.64,
          false,
          Paint()
            ..color = color.withValues(alpha: a2)
            ..style = PaintingStyle.stroke
            ..strokeWidth = (sw * 0.84).clamp(0.95, 2.0)
            ..strokeCap = StrokeCap.round,
        );
      case OrbitalIconKind.bolt:
        final bolt = poly([
          (13.5, 3.2),
          (6.5, 13),
          (11.8, 13),
          (10.5, 20.8),
          (17.5, 11),
          (12.2, 11),
        ]);
        canvas.drawPath(bolt, soft);
        canvas.drawPath(bolt, st);
      case OrbitalIconKind.autoAccept:
        canvas.drawLine(p(12, 4), p(12, 14.2), st);
        canvas.drawPath(
          poly([(8, 10.6), (12, 14.6), (16, 10.6)], close: false),
          st,
        );
        canvas.drawLine(p(5.5, 18.8), p(18.5, 18.8), st);
      case OrbitalIconKind.autoSwitch:
        canvas.drawLine(p(5, 8.8), p(19, 8.8), st);
        canvas.drawPath(
          poly([(15.5, 5.8), (19, 8.8), (15.5, 11.8)], close: false),
          st,
        );
        canvas.drawLine(p(19, 15.2), p(5, 15.2), st);
        canvas.drawPath(
          poly([(8.5, 12.2), (5, 15.2), (8.5, 18.2)], close: false),
          st,
        );
      case OrbitalIconKind.autoCopy:
        canvas.drawRRect(
          RRect.fromRectAndRadius(
            Rect.fromLTRB(8.2 * s, 4.2 * s, 19 * s, 15.4 * s),
            Radius.circular(1.6 * s),
          ),
          thin,
        );
        final f = RRect.fromRectAndRadius(
          Rect.fromLTRB(5 * s, 8.6 * s, 15.8 * s, 19.8 * s),
          Radius.circular(1.6 * s),
        );
        canvas.drawRRect(f, soft);
        canvas.drawRRect(f, st);
      case OrbitalIconKind.reconnect:
        if (animated) {
          canvas.save();
          canvas.translate(12 * s, 12 * s);
          canvas.rotate(phase * 2 * math.pi);
          canvas.translate(-12 * s, -12 * s);
        }
        canvas.drawArc(
          Rect.fromCircle(center: p(12, 12), radius: 7.4 * s),
          -math.pi * 0.8,
          math.pi * 0.85,
          false,
          st,
        );
        canvas.drawPath(
          poly([(16.8, 7.0), (19.6, 10.0), (15.6, 11.2)], close: false),
          st,
        );
        canvas.drawArc(
          Rect.fromCircle(center: p(12, 12), radius: 7.4 * s),
          math.pi * 0.2,
          math.pi * 0.85,
          false,
          thin,
        );
        canvas.drawPath(
          poly([(7.2, 17.0), (4.4, 14.0), (8.4, 12.8)], close: false),
          thin,
        );
        if (animated) canvas.restore();
      case OrbitalIconKind.code:
        canvas.drawPath(
          poly([(9, 7.5), (4.5, 12), (9, 16.5)], close: false),
          st,
        );
        canvas.drawPath(
          poly([(15, 7.5), (19.5, 12), (15, 16.5)], close: false),
          st,
        );
        canvas.drawLine(p(13.4, 6), p(10.6, 18), thin);
      case OrbitalIconKind.archive:
        final box = RRect.fromRectAndRadius(
          Rect.fromLTRB(4 * s, 5.5 * s, 20 * s, 19 * s),
          Radius.circular(2.0 * s),
        );
        canvas.drawRRect(box, soft);
        canvas.drawRRect(box, st);
        canvas.drawLine(p(4, 10), p(20, 10), thin);
        canvas.drawLine(p(10, 14), p(14, 14), st);
      case OrbitalIconKind.apk:
        final pod = poly([
          (12, 3.5),
          (19, 7.5),
          (19, 16.5),
          (12, 20.5),
          (5, 16.5),
          (5, 7.5),
        ]);
        canvas.drawPath(pod, soft);
        canvas.drawPath(pod, st);
        canvas.drawLine(p(12, 7.8), p(12, 14.8), st);
        canvas.drawPath(
          poly([(8.8, 12.2), (12, 15.2), (15.2, 12.2)], close: false),
          st,
        );
      case OrbitalIconKind.inbox:
        final tray = poly([
          (4, 12.5),
          (7, 5.5),
          (17, 5.5),
          (20, 12.5),
          (20, 19),
          (4, 19),
        ]);
        canvas.drawPath(tray, soft);
        canvas.drawPath(tray, st);
        canvas.drawPath(
          poly([
            (4, 12.5),
            (8.8, 12.5),
            (10.2, 15),
            (13.8, 15),
            (15.2, 12.5),
            (20, 12.5),
          ], close: false),
          st,
        );
        if (animated) {
          final pr = (3.4 + phase * 6.4) * s;
          canvas.drawCircle(
            p(12, 8.6),
            pr,
            Paint()
              ..color = color.withValues(alpha: (1.0 - phase) * 0.55)
              ..style = PaintingStyle.stroke
              ..strokeWidth = (0.9 * s).clamp(0.7, 1.5),
          );
        }
      case OrbitalIconKind.check:
        canvas.drawPath(
          poly([(5.5, 12.4), (10.0, 17.0), (18.8, 7.6)], close: false),
          st,
        );
      case OrbitalIconKind.close:
        canvas.drawLine(p(7.0, 7.0), p(17.0, 17.0), st);
        canvas.drawLine(p(17.0, 7.0), p(7.0, 17.0), st);
      case OrbitalIconKind.alert:
        final d = poly([(12, 3.4), (20.2, 12), (12, 20.6), (3.8, 12)]);
        canvas.drawPath(d, soft);
        canvas.drawPath(d, st);
        canvas.drawLine(p(12, 8.2), p(12, 13.0), st);
        canvas.drawCircle(p(12, 15.8), 1.15 * s, fill);
      case OrbitalIconKind.arrowForward:
        canvas.drawLine(p(5.0, 12.0), p(18.6, 12.0), st);
        canvas.drawPath(
          poly([(13.2, 6.8), (18.8, 12.0), (13.2, 17.2)], close: false),
          st,
        );
      case OrbitalIconKind.search:
        canvas.drawCircle(p(10.6, 10.6), 5.6 * s, st);
        canvas.drawLine(p(14.8, 14.8), p(19.6, 19.6), st);
      case OrbitalIconKind.wifiOff:
        final blink = animated
            ? 0.65 + 0.35 * math.sin(phase * 2 * math.pi).abs()
            : 1.0;
        canvas.drawCircle(
          p(12, 15.8),
          1.7 * s,
          Paint()..color = color.withValues(alpha: blink),
        );
        canvas.drawArc(
          Rect.fromCircle(center: p(12, 15.8), radius: 5.2 * s),
          -math.pi * 0.85,
          math.pi * 0.70,
          false,
          thin,
        );
        canvas.drawArc(
          Rect.fromCircle(center: p(12, 15.8), radius: 9.0 * s),
          -math.pi * 0.82,
          math.pi * 0.64,
          false,
          thin,
        );
        canvas.drawLine(p(4.8, 4.8), p(19.2, 19.2), st);
      case OrbitalIconKind.cameraOff:
        final cam = RRect.fromRectAndRadius(
          Rect.fromLTRB(3.5 * s, 7.0 * s, 16.5 * s, 17.5 * s),
          Radius.circular(2.0 * s),
        );
        canvas.drawRRect(cam, soft);
        canvas.drawRRect(cam, st);
        canvas.drawPath(
          poly([(16.5, 10.0), (20.8, 7.5), (20.8, 16.8), (16.5, 14.2)]),
          st,
        );
        canvas.drawLine(p(4.0, 4.2), p(20.0, 20.0), st);
      case OrbitalIconKind.spark:
        final star = poly([
          (12, 3),
          (14.4, 9.6),
          (21, 12),
          (14.4, 14.4),
          (12, 21),
          (9.6, 14.4),
          (3, 12),
          (9.6, 9.6),
        ]);
        canvas.drawPath(star, soft);
        canvas.drawPath(star, st);
      case OrbitalIconKind.checkBoxOn:
        final bx = RRect.fromRectAndRadius(
          Rect.fromLTRB(4.5 * s, 4.5 * s, 19.5 * s, 19.5 * s),
          Radius.circular(2.0 * s),
        );
        canvas.drawRRect(bx, soft);
        canvas.drawRRect(bx, st);
        canvas.drawPath(
          poly([(8.0, 12.2), (10.8, 15.0), (16.2, 9.2)], close: false),
          st,
        );
      case OrbitalIconKind.checkBoxOff:
        final bx = RRect.fromRectAndRadius(
          Rect.fromLTRB(4.5 * s, 4.5 * s, 19.5 * s, 19.5 * s),
          Radius.circular(2.0 * s),
        );
        canvas.drawRRect(bx, st);
      case OrbitalIconKind.androidNode:
        final dome = Path()
          ..addArc(
            Rect.fromCenter(center: p(12, 13), width: 13 * s, height: 11 * s),
            math.pi,
            math.pi,
          )
          ..close();
        canvas.drawPath(dome, soft);
        canvas.drawPath(dome, st);
        canvas.drawLine(p(8.2, 8.6), p(6.2, 5.2), st);
        canvas.drawLine(p(15.8, 8.6), p(17.8, 5.2), st);
        canvas.drawRect(
          Rect.fromLTRB(5.5 * s, 13 * s, 18.5 * s, 19.5 * s),
          soft,
        );
        canvas.drawRect(Rect.fromLTRB(5.5 * s, 13 * s, 18.5 * s, 19.5 * s), st);
        canvas.drawCircle(p(9.6, 11.1), 1.0 * s, fill);
        canvas.drawCircle(p(14.4, 11.1), 1.0 * s, fill);
      case OrbitalIconKind.circleDot:
        canvas.drawCircle(p(12, 12), 7.6 * s, st);
        canvas.drawCircle(p(12, 12), 2.4 * s, fill);
      case OrbitalIconKind.scanner:
        // Bespoke camera viewfinder reticle + sweeping laser scan bar (clearly SCAN, distinct from Windows QR!)
        for (final (sx, sy) in [
          (-1.0, -1.0),
          (1.0, -1.0),
          (-1.0, 1.0),
          (1.0, 1.0),
        ]) {
          final bx = 12 + sx * 8.2;
          final by = 12 + sy * 8.2;
          canvas.drawPath(
            poly([
              (bx, by - sy * 4.2),
              (bx, by),
              (bx - sx * 4.2, by),
            ], close: false),
            st,
          );
        }
        final scanY = animated
            ? 7.2 + (math.sin(phase * 2 * math.pi) * 0.5 + 0.5) * 9.6
            : 12.0;
        canvas.drawLine(
          p(5.8, scanY),
          p(18.2, scanY),
          Paint()
            ..color = color
            ..strokeWidth = (sw * 1.15).clamp(1.2, 2.5)
            ..strokeCap = StrokeCap.round,
        );
        if (animated) {
          canvas.drawRect(
            Rect.fromLTRB(6.0 * s, (scanY - 2.0) * s, 18.0 * s, scanY * s),
            Paint()..color = color.withValues(alpha: 0.22),
          );
        }
      case OrbitalIconKind.history:
        // Reverse-arrow telemetry clock glyph matching Windows src/orbital_icons.rs
        canvas.drawArc(
          Rect.fromCircle(center: p(12.5, 12.0), radius: 7.5 * s),
          -math.pi * 0.72,
          math.pi * 1.68,
          false,
          st,
        );
        canvas.drawPath(
          poly([(4.2, 7.8), (5.8, 11.4), (9.3, 10.2)], close: false),
          st,
        );
        canvas.drawLine(p(12.5, 8.2), p(12.5, 12.2), thin);
        canvas.drawLine(p(12.5, 12.2), p(15.8, 14.0), thin);
    }
  }

  @override
  bool shouldRepaint(covariant _OrbitalGlyphPainter oldDelegate) =>
      oldDelegate.kind != kind ||
      oldDelegate.color != color ||
      oldDelegate.phase != phase ||
      oldDelegate.animated != animated;
}
