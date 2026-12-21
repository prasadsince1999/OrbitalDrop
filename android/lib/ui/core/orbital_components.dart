import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../domain/models/sendme_models.dart';
import 'orbital_icons.dart';
import 'theme.dart';

/// Shared aerospace vector emblem matching the generated Windows & Android launcher icons.
class OrbitalLogoMark extends StatelessWidget {
  const OrbitalLogoMark({super.key, this.size = 36});

  final double size;

  @override
  Widget build(BuildContext context) {
    return SizedBox(
      width: size,
      height: size,
      child: CustomPaint(painter: _OrbitalLogoPainter()),
    );
  }
}

class _OrbitalLogoPainter extends CustomPainter {
  @override
  void paint(Canvas canvas, Size size) {
    final s = size.width;
    final rect = Rect.fromLTWH(0, 0, s, s);
    final rrect = RRect.fromRectAndRadius(rect, Radius.circular(s * 0.24));
    canvas.drawRRect(
      rrect,
      Paint()
        ..shader = const LinearGradient(
          begin: Alignment.topCenter,
          end: Alignment.bottomCenter,
          colors: [Color(0xFF151E30), Color(0xFF070A10)],
        ).createShader(rect),
    );
    canvas.drawRRect(
      rrect,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.1
        ..color = const Color(0xFF2C3A52),
    );

    canvas.save();
    canvas.translate(s * 0.5, s * 0.5);
    // Back orbital ring arc
    canvas.save();
    canvas.rotate(-28 * math.pi / 180);
    final ringRect = Rect.fromCenter(
      center: Offset(0, s * 0.03),
      width: s * 0.72,
      height: s * 0.27,
    );
    canvas.drawArc(
      ringRect,
      math.pi,
      math.pi,
      false,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = s * 0.04
        ..color = const Color(0x8038BDF8),
    );
    canvas.restore();

    // Tilted delta rocket
    canvas.save();
    canvas.rotate(40 * math.pi / 180);
    final u = s * 0.01;
    // Exhaust flame
    final flame = Path()
      ..moveTo(-9 * u, 16 * u)
      ..lineTo(9 * u, 16 * u)
      ..lineTo(0, 39 * u)
      ..close();
    canvas.drawPath(flame, Paint()..color = const Color(0xFFFF5A1F));
    final core = Path()
      ..moveTo(-4 * u, 16 * u)
      ..lineTo(4 * u, 16 * u)
      ..lineTo(0, 28 * u)
      ..close();
    canvas.drawPath(core, Paint()..color = const Color(0xFFFDE047));
    // Fins
    final lf = Path()
      ..moveTo(-10 * u, 5 * u)
      ..lineTo(-21 * u, 18 * u)
      ..lineTo(-9 * u, 16 * u)
      ..close();
    final rf = Path()
      ..moveTo(10 * u, 5 * u)
      ..lineTo(21 * u, 18 * u)
      ..lineTo(9 * u, 16 * u)
      ..close();
    final finPaint = Paint()..color = const Color(0xFF38BDF8);
    canvas.drawPath(lf, finPaint);
    canvas.drawPath(rf, finPaint);
    // Hull
    final hull = Path()
      ..moveTo(0, -32 * u)
      ..lineTo(10 * u, -9 * u)
      ..lineTo(11 * u, 15 * u)
      ..lineTo(-11 * u, 15 * u)
      ..lineTo(-10 * u, -9 * u)
      ..close();
    canvas.drawPath(hull, Paint()..color = const Color(0xFFF1F5F9));
    // Nose cone
    final nose = Path()
      ..moveTo(0, -32 * u)
      ..lineTo(8 * u, -14 * u)
      ..lineTo(-8 * u, -14 * u)
      ..close();
    canvas.drawPath(nose, Paint()..color = const Color(0xFFFF5A1F));
    // Stripe + porthole
    canvas.drawRect(
      Rect.fromLTWH(-10.5 * u, 5 * u, 21 * u, 4.5 * u),
      Paint()..color = const Color(0xFF0B0E14),
    );
    canvas.drawCircle(
      Offset(0, -4 * u),
      5 * u,
      Paint()..color = const Color(0xFF0B0E14),
    );
    canvas.drawCircle(
      Offset(0, -4 * u),
      5 * u,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.6 * u
        ..color = const Color(0xFF38BDF8),
    );
    canvas.drawCircle(
      Offset(0, -4 * u),
      2 * u,
      Paint()..color = const Color(0xFF22C55E),
    );
    canvas.restore();

    // Front orbital ring arc
    canvas.save();
    canvas.rotate(-28 * math.pi / 180);
    canvas.drawArc(
      ringRect,
      0,
      math.pi,
      false,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = s * 0.042
        ..color = const Color(0xFF38BDF8),
    );
    canvas.restore();
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _OrbitalLogoPainter oldDelegate) => false;
}

/// Compact, strictly vertically centered status badge (`3 READY`, `RX LIVE`, `● PC`).
class OrbitalStatusPill extends StatelessWidget {
  const OrbitalStatusPill({
    super.key,
    required this.label,
    required this.color,
    this.showDot = false,
    this.backgroundAlpha = 0.16,
  });

  final String label;
  final Color color;
  final bool showDot;
  final double backgroundAlpha;

  @override
  Widget build(BuildContext context) {
    return UnconstrainedBox(
      constrainedAxis: Axis.vertical,
      child: Container(
        height: 21,
        padding: const EdgeInsets.symmetric(horizontal: 8),
        decoration: BoxDecoration(
          color: color.withValues(alpha: backgroundAlpha),
          borderRadius: BorderRadius.circular(5),
          border: Border.all(color: color.withValues(alpha: 0.50)),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.center,
          children: [
            if (showDot) ...[
              Container(
                width: 5.5,
                height: 5.5,
                decoration: BoxDecoration(shape: BoxShape.circle, color: color),
              ),
              const SizedBox(width: 4),
            ],
            Text(
              label,
              maxLines: 1,
              style: TextStyle(
                fontFamily: 'JetBrainsMono',
                fontSize: 8.2,
                fontWeight: FontWeight.w800,
                height: 1.0,
                color: color,
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Exact reference header: eyebrow + bold title + optional Clear + right-aligned slim pill.
class OrbitalSectionHeader extends StatelessWidget {
  const OrbitalSectionHeader({
    super.key,
    required this.eyebrow,
    required this.title,
    required this.pal,
    this.badgeText,
    this.badgeColor,
    this.actionLabel,
    this.actionColor,
    this.onAction,
    this.trailingIcon,
    this.onTrailingIcon,
  });

  final String eyebrow;
  final String title;
  final SendMePalette pal;
  final String? badgeText;
  final Color? badgeColor;
  final String? actionLabel;
  final Color? actionColor;
  final VoidCallback? onAction;
  final OrbitalIconKind? trailingIcon;
  final VoidCallback? onTrailingIcon;

  @override
  Widget build(BuildContext context) {
    return Row(
      crossAxisAlignment: CrossAxisAlignment.center,
      children: [
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              Text(
                eyebrow,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontFamily: 'JetBrainsMono',
                  fontSize: 8.4,
                  fontWeight: FontWeight.w700,
                  letterSpacing: 0.6,
                  color: pal.cyan,
                ),
              ),
              const SizedBox(height: 1),
              Text(
                title,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 13.0,
                  fontWeight: FontWeight.w700,
                  color: pal.text,
                ),
              ),
            ],
          ),
        ),
        if (trailingIcon != null && onTrailingIcon != null) ...[
          Material(
            color: pal.tile,
            borderRadius: BorderRadius.circular(6),
            child: InkWell(
              borderRadius: BorderRadius.circular(6),
              onTap: onTrailingIcon,
              child: Container(
                width: 21,
                height: 21,
                alignment: Alignment.center,
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(color: pal.border),
                ),
                child: OrbitalGlyph(
                  kind: trailingIcon!,
                  color: pal.muted,
                  size: 12.5,
                ),
              ),
            ),
          ),
          const SizedBox(width: 4),
        ],
        if (actionLabel != null && onAction != null) ...[
          Material(
            color: pal.tile,
            borderRadius: BorderRadius.circular(6),
            child: InkWell(
              borderRadius: BorderRadius.circular(6),
              onTap: onAction,
              child: Container(
                height: 21,
                alignment: Alignment.center,
                padding: const EdgeInsets.symmetric(horizontal: 6.5),
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(
                    color: (actionColor ?? pal.orange).withValues(alpha: 0.72),
                  ),
                ),
                child: Text(
                  actionLabel!,
                  maxLines: 1,
                  style: TextStyle(
                    fontFamily: 'JetBrainsMono',
                    fontSize: 7.8,
                    fontWeight: FontWeight.w800,
                    height: 1.0,
                    color: actionColor ?? pal.orange,
                  ),
                ),
              ),
            ),
          ),
          const SizedBox(width: 4),
        ],
        if (badgeText != null)
          OrbitalStatusPill(
            label: badgeText!,
            color: badgeColor ?? const Color(0xFFFF9266),
          ),
      ],
    );
  }
}

/// 3-cell aerospace telemetry summary strip (`TOTAL MASS`, `LINK RATE`, `ETA`).
class OrbitalTelemetryStrip extends StatelessWidget {
  const OrbitalTelemetryStrip({
    super.key,
    required this.cells,
    required this.pal,
  });

  final List<(String label, String value, Color valueColor)> cells;
  final SendMePalette pal;

  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        for (var i = 0; i < cells.length; i++) ...[
          if (i > 0) const SizedBox(width: 5),
          Expanded(
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 6),
              decoration: BoxDecoration(
                color: pal.well,
                borderRadius: BorderRadius.circular(9),
                border: Border.all(color: pal.border),
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    cells[i].$1,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontFamily: 'JetBrainsMono',
                      fontSize: 6.8,
                      letterSpacing: 0.3,
                      color: pal.muted,
                    ),
                  ),
                  const SizedBox(height: 2),
                  Text(
                    cells[i].$2,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontFamily: 'JetBrainsMono',
                      fontSize: 8.8,
                      fontWeight: FontWeight.w800,
                      color: cells[i].$3,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ],
      ],
    );
  }
}

/// File-type visual identity helper shared by both `TRANSIT` and `RETRIEVE`.
(OrbitalIconKind icon, Color accent) orbitalFileVisual(
  String fileName,
  SendMePalette pal,
) {
  final lower = fileName.toLowerCase();
  if (lower.endsWith('.png') ||
      lower.endsWith('.jpg') ||
      lower.endsWith('.jpeg') ||
      lower.endsWith('.webp') ||
      lower.endsWith('.gif') ||
      lower.endsWith('.bmp') ||
      lower.endsWith('.svg') ||
      lower.endsWith('.heic') ||
      lower.endsWith('.avif') ||
      lower.endsWith('.mp4') ||
      lower.endsWith('.mov') ||
      lower.endsWith('.mkv') ||
      lower.endsWith('.webm') ||
      lower.endsWith('.avi')) {
    return (OrbitalIconKind.media, pal.cyan); // Images & Videos -> Blue
  }
  if (lower.endsWith('.json') ||
      lower.endsWith('.dart') ||
      lower.endsWith('.rs') ||
      lower.endsWith('.py') ||
      lower.endsWith('.js') ||
      lower.endsWith('.ts') ||
      lower.endsWith('.html') ||
      lower.endsWith('.md') ||
      lower.endsWith('.xml') ||
      lower.endsWith('.log') ||
      lower.endsWith('.txt') ||
      lower.startsWith('note:') ||
      lower.startsWith('http')) {
    return (OrbitalIconKind.code, pal.success); // Code / Text / Notes -> Green
  }
  if (lower.endsWith('.zip') ||
      lower.endsWith('.7z') ||
      lower.endsWith('.tar') ||
      lower.endsWith('.gz') ||
      lower.endsWith('.rar')) {
    return (OrbitalIconKind.archive, pal.amber); // Archives -> Amber
  }
  if (lower.endsWith('.mp3') ||
      lower.endsWith('.wav') ||
      lower.endsWith('.flac') ||
      lower.endsWith('.m4a') ||
      lower.endsWith('.ogg') ||
      lower.endsWith('.aac')) {
    return (OrbitalIconKind.file, pal.purple); // Audio -> Purple
  }
  if (lower.endsWith('.apk') ||
      lower.endsWith('.xapk') ||
      lower.endsWith('.aab')) {
    return (OrbitalIconKind.apk, const Color(0xFFF472B6)); // APKs -> Pink
  }
  return (OrbitalIconKind.file, const Color(0xFFEF4444)); // PDFs & files -> Red
}

/// Unified payload row matching the Orbital Inbox card design (icon box, meta, progress, action chip).
class OrbitalPayloadRow extends StatelessWidget {
  const OrbitalPayloadRow({
    super.key,
    required this.fileName,
    required this.subtitle,
    required this.pal,
    this.progress,
    this.isError = false,
    this.completed = false,
    this.actionLabel,
    this.onAction,
    this.onRemove,
  });

  final String fileName;
  final String subtitle;
  final SendMePalette pal;
  final double? progress;
  final bool isError;
  final bool completed;
  final String? actionLabel;
  final VoidCallback? onAction;
  final VoidCallback? onRemove;

  @override
  Widget build(BuildContext context) {
    final (ic, accent) = orbitalFileVisual(fileName, pal);
    final borderColor = isError
        ? pal.error.withValues(alpha: 0.7)
        : (completed ? pal.success.withValues(alpha: 0.45) : pal.border);

    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 7),
      decoration: BoxDecoration(
        color: pal.well,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: borderColor),
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Row(
            children: [
              Container(
                width: 28,
                height: 28,
                decoration: BoxDecoration(
                  color: (isError ? pal.error : accent).withValues(alpha: 0.14),
                  borderRadius: BorderRadius.circular(7),
                ),
                child: isError
                    ? OrbitalGlyph(
                        kind: OrbitalIconKind.alert,
                        size: 15,
                        color: pal.error,
                      )
                    : (completed
                          ? OrbitalGlyph(
                              kind: OrbitalIconKind.check,
                              size: 15,
                              color: pal.success,
                            )
                          : OrbitalGlyph(kind: ic, size: 15.5, color: accent)),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      fileName,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontSize: 10.6,
                        fontWeight: FontWeight.w600,
                        color: pal.text,
                      ),
                    ),
                    Text(
                      subtitle,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(
                        fontFamily: 'JetBrainsMono',
                        fontSize: 7.8,
                        color: isError ? pal.error : pal.muted,
                      ),
                    ),
                  ],
                ),
              ),
              if (actionLabel != null && onAction != null) ...[
                const SizedBox(width: 6),
                InkWell(
                  borderRadius: BorderRadius.circular(6),
                  onTap: onAction,
                  child: Container(
                    height: 24,
                    padding: const EdgeInsets.symmetric(horizontal: 8),
                    alignment: Alignment.center,
                    decoration: BoxDecoration(
                      color: pal.tile,
                      borderRadius: BorderRadius.circular(6),
                      border: Border.all(
                        color: isError ? pal.orange : const Color(0xFF2B364B),
                      ),
                    ),
                    child: Text(
                      actionLabel!,
                      style: TextStyle(
                        fontFamily: 'JetBrainsMono',
                        fontSize: 7.8,
                        fontWeight: FontWeight.w800,
                        color: isError ? pal.orange : pal.text,
                      ),
                    ),
                  ),
                ),
              ],
              if (onRemove != null) ...[
                const SizedBox(width: 2),
                GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: onRemove,
                  child: SizedBox(
                    width: 28,
                    height: 28,
                    child: Center(
                      child: OrbitalGlyph(
                        kind: OrbitalIconKind.close,
                        size: 14,
                        color: pal.muted,
                      ),
                    ),
                  ),
                ),
              ],
            ],
          ),
          if (progress != null && !completed && !isError) ...[
            const SizedBox(height: 5),
            ClipRRect(
              borderRadius: BorderRadius.circular(4),
              child: LinearProgressIndicator(
                value: progress!.clamp(0.0, 1.0),
                minHeight: 3.5,
                color: pal.orange,
                backgroundColor: pal.tile,
              ),
            ),
          ],
        ],
      ),
    );
  }
}

/// Destination well card (`DROP BAY DESTINATION`).
class OrbitalDestBox extends StatelessWidget {
  const OrbitalDestBox({
    super.key,
    required this.label,
    required this.pathText,
    required this.pal,
    this.actionLabel,
    this.onAction,
  });

  final String label;
  final String pathText;
  final SendMePalette pal;
  final String? actionLabel;
  final VoidCallback? onAction;

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 7),
      decoration: BoxDecoration(
        color: pal.well,
        borderRadius: BorderRadius.circular(9),
        border: Border.all(color: pal.border),
      ),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(
                  label,
                  maxLines: 1,
                  style: TextStyle(
                    fontFamily: 'JetBrainsMono',
                    fontSize: 6.9,
                    letterSpacing: 0.4,
                    color: pal.muted,
                  ),
                ),
                const SizedBox(height: 1),
                Text(
                  pathText,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    fontFamily: 'JetBrainsMono',
                    fontSize: 8.8,
                    fontWeight: FontWeight.w600,
                    color: pal.text,
                  ),
                ),
              ],
            ),
          ),
          if (actionLabel != null && onAction != null)
            GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTap: onAction,
              child: Container(
                constraints: const BoxConstraints(minHeight: 34, minWidth: 44),
                alignment: Alignment.centerRight,
                padding: const EdgeInsets.only(left: 6),
                child: Text(
                  actionLabel!,
                  style: TextStyle(
                    fontSize: 9.4,
                    fontWeight: FontWeight.w700,
                    color: pal.cyan,
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// Reusable synced 4-stage aerospace mission sequencer with bus lines, LEDs & scan bar.
class OrbitalStageStrip extends StatefulWidget {
  const OrbitalStageStrip({
    super.key,
    required this.stage,
    required this.labels,
    required this.pal,
    this.progress = 0.0,
    this.active = false,
  });

  final OrbitalStage stage;
  final List<String> labels;
  final SendMePalette pal;
  final double progress;
  final bool active;

  @override
  State<OrbitalStageStrip> createState() => _OrbitalStageStripState();
}

class _OrbitalStageStripState extends State<OrbitalStageStrip>
    with SingleTickerProviderStateMixin {
  AnimationController? _pulse;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _syncTicker();
  }

  @override
  void didUpdateWidget(covariant OrbitalStageStrip oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.active != widget.active || oldWidget.stage != widget.stage) {
      _syncTicker();
    }
  }

  void _syncTicker() {
    final allow = !MediaQuery.disableAnimationsOf(context);
    if (allow && (widget.active || widget.stage != OrbitalStage.staged)) {
      _pulse ??= AnimationController(
        vsync: this,
        duration: const Duration(milliseconds: 1100),
      )..repeat(reverse: true);
    } else {
      _pulse?.dispose();
      _pulse = null;
    }
  }

  @override
  void dispose() {
    _pulse?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    const stages = [
      OrbitalStage.staged,
      OrbitalStage.orbit,
      OrbitalStage.deploy,
      OrbitalStage.returning,
    ];
    final activeIdx = stages.indexOf(widget.stage);
    final segProgress = switch (widget.stage) {
      OrbitalStage.staged => widget.active ? (widget.progress / 0.16) : 0.0,
      OrbitalStage.orbit => ((widget.progress - 0.16) / 0.34),
      OrbitalStage.deploy => ((widget.progress - 0.50) / 0.26),
      OrbitalStage.returning => ((widget.progress - 0.76) / 0.24),
    }.clamp(0.0, 1.0);
    final pal = widget.pal;
    Color accentFor(int i) => switch (i) {
      0 => pal.cyan,
      1 => pal.orange,
      2 => pal.cyan,
      _ => pal.success,
    };

    Widget buildRow(double blink) {
      return Row(
        children: [
          for (var i = 0; i < 4; i++) ...[
            if (i > 0)
              Container(
                width: 6,
                height: 1.5,
                color: i <= activeIdx
                    ? pal.success.withValues(alpha: 0.72)
                    : pal.border,
              ),
            Expanded(
              child: _SequencerSegment(
                label: widget.labels[i],
                isActive: i == activeIdx,
                isDone: i < activeIdx && (widget.active || activeIdx > 0),
                accent: accentFor(i),
                doneColor: pal.success,
                mutedColor: pal.muted,
                borderColor: pal.border,
                fillFraction: i == activeIdx
                    ? (widget.active ? segProgress : 1.0)
                    : 0.0,
                blink: widget.active && i == activeIdx ? blink : 0.85,
              ),
            ),
          ],
        ],
      );
    }

    final pulse = _pulse;
    if (pulse == null) return buildRow(0.85);
    return AnimatedBuilder(
      animation: pulse,
      builder: (_, _) => buildRow(0.35 + 0.65 * pulse.value),
    );
  }
}

class _SequencerSegment extends StatelessWidget {
  const _SequencerSegment({
    required this.label,
    required this.isActive,
    required this.isDone,
    required this.accent,
    required this.doneColor,
    required this.mutedColor,
    required this.borderColor,
    required this.fillFraction,
    required this.blink,
  });

  final String label;
  final bool isActive;
  final bool isDone;
  final Color accent;
  final Color doneColor;
  final Color mutedColor;
  final Color borderColor;
  final double fillFraction;
  final double blink;

  @override
  Widget build(BuildContext context) {
    final bg = isActive
        ? accent.withValues(alpha: 0.14 + 0.08 * blink)
        : (isDone
              ? doneColor.withValues(alpha: 0.08)
              : const Color(0xFF0E131D));
    final border = isActive
        ? accent.withValues(alpha: 0.55 + 0.40 * blink)
        : (isDone ? doneColor.withValues(alpha: 0.42) : borderColor);
    final textCol = isActive
        ? accent
        : (isDone ? doneColor.withValues(alpha: 0.88) : mutedColor);
    return Container(
      height: 24,
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(3),
        border: Border.all(color: border, width: isActive ? 1.1 : 0.85),
      ),
      child: Stack(
        alignment: Alignment.center,
        children: [
          if (isActive && fillFraction > 0.0)
            Align(
              alignment: Alignment.bottomLeft,
              child: FractionallySizedBox(
                widthFactor: fillFraction,
                child: Container(
                  height: 2.2,
                  color: accent.withValues(alpha: 0.90),
                ),
              ),
            ),
          if (isDone)
            Align(
              alignment: Alignment.bottomCenter,
              child: Container(
                height: 1.6,
                color: doneColor.withValues(alpha: 0.72),
              ),
            ),
          Row(
            mainAxisAlignment: MainAxisAlignment.center,
            mainAxisSize: MainAxisSize.min,
            children: [
              if (isActive) ...[
                Container(
                  width: 4.5,
                  height: 4.5,
                  decoration: BoxDecoration(
                    color: accent.withValues(alpha: blink),
                    borderRadius: BorderRadius.circular(1),
                  ),
                ),
                const SizedBox(width: 3.5),
              ] else if (isDone) ...[
                Container(
                  width: 4.0,
                  height: 4.0,
                  decoration: BoxDecoration(
                    color: doneColor,
                    borderRadius: BorderRadius.circular(1),
                  ),
                ),
                const SizedBox(width: 3.0),
              ],
              Flexible(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.clip,
                  style: TextStyle(
                    fontFamily: 'JetBrainsMono',
                    fontSize: 7.4,
                    letterSpacing: 0.35,
                    fontWeight: isActive ? FontWeight.w800 : FontWeight.w600,
                    color: textCol,
                  ),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

/// Crisp square aerospace rocker toggle switch (replaces rounded Material Switch).
class OrbitalSquareSwitch extends StatelessWidget {
  const OrbitalSquareSwitch({
    super.key,
    required this.value,
    required this.onChanged,
    required this.pal,
  });

  final bool value;
  final ValueChanged<bool> onChanged;
  final SendMePalette pal;

  @override
  Widget build(BuildContext context) {
    final accent = value ? pal.success : pal.muted;
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: () => onChanged(!value),
      child: Semantics(
        toggled: value,
        button: true,
        child: Container(
          width: 44,
          height: 24,
          padding: const EdgeInsets.all(2.5),
          decoration: BoxDecoration(
            color: value ? pal.success.withValues(alpha: 0.16) : pal.well,
            borderRadius: BorderRadius.circular(3),
            border: Border.all(
              color: value ? pal.success : pal.tileBorder,
              width: 1.15,
            ),
          ),
          child: Stack(
            alignment: Alignment.center,
            children: [
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  Padding(
                    padding: const EdgeInsets.only(left: 4),
                    child: Container(
                      width: 1.6,
                      height: 6.5,
                      color: value
                          ? pal.success.withValues(alpha: 0.85)
                          : Colors.transparent,
                    ),
                  ),
                  Padding(
                    padding: const EdgeInsets.only(right: 3.5),
                    child: Container(
                      width: 5.5,
                      height: 5.5,
                      decoration: BoxDecoration(
                        borderRadius: BorderRadius.circular(1),
                        border: Border.all(
                          color: value
                              ? Colors.transparent
                              : pal.muted.withValues(alpha: 0.65),
                          width: 1.0,
                        ),
                      ),
                    ),
                  ),
                ],
              ),
              AnimatedAlign(
                duration: const Duration(milliseconds: 140),
                curve: Curves.easeOutCubic,
                alignment: value ? Alignment.centerRight : Alignment.centerLeft,
                child: Container(
                  width: 17,
                  height: 17,
                  decoration: BoxDecoration(
                    color: value
                        ? pal.success.withValues(alpha: 0.24)
                        : pal.tile,
                    borderRadius: BorderRadius.circular(2),
                    border: Border.all(color: accent, width: 1.1),
                  ),
                  child: Center(
                    child: Container(
                      width: 2.2,
                      height: 8.5,
                      decoration: BoxDecoration(
                        color: accent,
                        borderRadius: BorderRadius.circular(0.8),
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Chamfered aerospace telemetry node badge with corner L-brackets & pulsing LED.
class OrbitalNodeBadge extends StatelessWidget {
  const OrbitalNodeBadge({
    super.key,
    required this.label,
    required this.accent,
    required this.bgColor,
    required this.textColor,
    this.tag,
    this.height = 38,
    this.onTap,
  });

  final String label;
  final String? tag;
  final Color accent;
  final Color bgColor;
  final Color textColor;
  final double height;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final badge = CustomPaint(
      painter: _ChamferedBadgePainter(
        accent: accent,
        bgColor: bgColor,
        cut: 6.5,
      ),
      child: Container(
        height: height,
        padding: const EdgeInsets.symmetric(horizontal: 11),
        alignment: Alignment.center,
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Column(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Container(
                  width: 5.5,
                  height: 5.5,
                  decoration: BoxDecoration(
                    color: accent,
                    borderRadius: BorderRadius.circular(1),
                    boxShadow: [
                      BoxShadow(
                        color: accent.withValues(alpha: 0.65),
                        blurRadius: 6,
                      ),
                    ],
                  ),
                ),
              ],
            ),
            const SizedBox(width: 6),
            Container(
              width: 1,
              height: height * 0.42,
              color: accent.withValues(alpha: 0.28),
            ),
            const SizedBox(width: 7),
            Column(
              mainAxisAlignment: MainAxisAlignment.center,
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisSize: MainAxisSize.min,
              children: [
                if (tag != null)
                  Text(
                    tag!,
                    style: TextStyle(
                      fontFamily: 'JetBrainsMono',
                      fontSize: 6.0,
                      height: 1.0,
                      letterSpacing: 0.7,
                      fontWeight: FontWeight.w700,
                      color: accent.withValues(alpha: 0.85),
                    ),
                  ),
                Text(
                  label,
                  maxLines: 1,
                  style: TextStyle(
                    fontFamily: 'JetBrainsMono',
                    fontSize: 9.2,
                    height: 1.15,
                    letterSpacing: 0.6,
                    fontWeight: FontWeight.w800,
                    color: textColor,
                  ),
                ),
              ],
            ),
          ],
        ),
      ),
    );
    if (onTap == null) return badge;
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: onTap,
      child: badge,
    );
  }
}

class _ChamferedBadgePainter extends CustomPainter {
  const _ChamferedBadgePainter({
    required this.accent,
    required this.bgColor,
    required this.cut,
  });

  final Color accent;
  final Color bgColor;
  final double cut;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final h = size.height;
    final path = Path()
      ..moveTo(cut, 0)
      ..lineTo(w, 0)
      ..lineTo(w, h - cut)
      ..lineTo(w - cut, h)
      ..lineTo(0, h)
      ..lineTo(0, cut)
      ..close();
    canvas.drawPath(path, Paint()..color = bgColor);
    canvas.drawPath(
      path,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.0
        ..color = accent.withValues(alpha: 0.45),
    );
    // Subtle corner L-bracket accents (top-right & bottom-left)
    final brk = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.6
      ..color = accent;
    canvas.drawPath(
      Path()
        ..moveTo(w - 6.5, 0.5)
        ..lineTo(w - 0.5, 0.5)
        ..lineTo(w - 0.5, 6.5),
      brk,
    );
    canvas.drawPath(
      Path()
        ..moveTo(0.5, h - 6.5)
        ..lineTo(0.5, h - 0.5)
        ..lineTo(6.5, h - 0.5),
      brk,
    );
    // Tiny top bevel highlight slash
    canvas.drawLine(
      Offset(1.0, cut + 0.5),
      Offset(cut + 0.5, 1.0),
      Paint()
        ..strokeWidth = 1.5
        ..color = accent.withValues(alpha: 0.85),
    );
  }

  @override
  bool shouldRepaint(covariant _ChamferedBadgePainter oldDelegate) =>
      oldDelegate.accent != accent ||
      oldDelegate.bgColor != bgColor ||
      oldDelegate.cut != cut;
}

/// Full-width primary action CTA: blazing aerospace orange when active, calm slate when inactive/idle.
class OrbitalPrimaryCta extends StatelessWidget {
  const OrbitalPrimaryCta({
    super.key,
    required this.label,
    this.glyph,
    required this.pal,
    required this.onPressed,
    this.busy = false,
    this.animateGlyph = false,
    this.calmIdle = false,
    this.height = 42,
  });

  final String label;
  final OrbitalIconKind? glyph;
  final SendMePalette pal;
  final VoidCallback? onPressed;
  final bool busy;
  final bool animateGlyph;
  final bool calmIdle;
  final double height;

  @override
  Widget build(BuildContext context) {
    final isDisabled = onPressed == null || busy;
    final isVibrant = !isDisabled && !calmIdle;
    final bgColor = isVibrant ? pal.orange : pal.well;
    final fgColor = isVibrant ? Colors.white : pal.muted;
    final borderSide = isVibrant
        ? BorderSide.none
        : BorderSide(color: pal.border);

    return Container(
      height: height,
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(11),
        boxShadow: isVibrant
            ? [
                BoxShadow(
                  color: pal.orange.withValues(alpha: 0.28),
                  blurRadius: 12,
                  offset: const Offset(0, 3),
                ),
              ]
            : null,
      ),
      child: FilledButton.icon(
        onPressed: busy ? null : onPressed,
        style: FilledButton.styleFrom(
          backgroundColor: bgColor,
          foregroundColor: fgColor,
          disabledBackgroundColor: pal.well,
          disabledForegroundColor: pal.muted,
          side: borderSide,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(11),
          ),
          padding: const EdgeInsets.symmetric(horizontal: 10),
        ),
        icon: busy
            ? const SizedBox(
                width: 14,
                height: 14,
                child: CircularProgressIndicator(
                  strokeWidth: 2,
                  color: Colors.white,
                ),
              )
            : OrbitalGlyph(
                kind: glyph ?? OrbitalIconKind.arrowForward,
                size: 16,
                color: fgColor,
                animate: animateGlyph && isVibrant,
              ),
        label: Text(
          label,
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: TextStyle(
            fontFamily: 'JetBrainsMono',
            fontSize: 10.2,
            fontWeight: FontWeight.w800,
            color: fgColor,
          ),
        ),
      ),
    );
  }
}

/// Non-layout-shifting floating toast overlay rendered in a Stack.
class OrbitalFloatingToast extends StatelessWidget {
  const OrbitalFloatingToast({
    super.key,
    required this.text,
    required this.isError,
    required this.pal,
    required this.onDismiss,
  });

  final String text;
  final bool isError;
  final SendMePalette pal;
  final VoidCallback onDismiss;

  @override
  Widget build(BuildContext context) {
    final fg = isError ? pal.error : pal.cyan;
    return Material(
      color: Colors.transparent,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 7),
        decoration: BoxDecoration(
          color: (isError ? pal.errorContainer : const Color(0xFF0B1626))
              .withValues(alpha: 0.96),
          borderRadius: BorderRadius.circular(10),
          border: Border.all(color: fg.withValues(alpha: 0.65)),
          boxShadow: [
            BoxShadow(
              color: Colors.black.withValues(alpha: 0.45),
              blurRadius: 12,
              offset: const Offset(0, 4),
            ),
          ],
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Flexible(
              child: Text(
                text,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontFamily: 'JetBrainsMono',
                  fontSize: 9.5,
                  color: fg,
                ),
              ),
            ),
            const SizedBox(width: 6),
            GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTap: onDismiss,
              child: Padding(
                padding: const EdgeInsets.all(4),
                child: OrbitalGlyph(
                  kind: OrbitalIconKind.close,
                  size: 14,
                  color: fg,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Cohesive aerospace card container matching `RETRIEVE` and `TRANSIT` panel chrome.
class OrbitalControlCard extends StatelessWidget {
  const OrbitalControlCard({
    super.key,
    required this.child,
    required this.pal,
    this.padding = const EdgeInsets.all(12),
    this.borderAlpha = 0.28,
    this.accent,
  });

  final Widget child;
  final SendMePalette pal;
  final EdgeInsetsGeometry padding;
  final double borderAlpha;
  final Color? accent;

  @override
  Widget build(BuildContext context) {
    final c = accent ?? pal.cyan;
    return Container(
      padding: padding,
      decoration: BoxDecoration(
        color: pal.surfaceLow,
        borderRadius: BorderRadius.circular(18),
        border: Border.all(color: c.withValues(alpha: borderAlpha)),
      ),
      child: child,
    );
  }
}

/// Compact square aerospace icon badge shared across Control rows & empty states.
class OrbitalIconBadge extends StatelessWidget {
  const OrbitalIconBadge({
    super.key,
    this.glyph,
    required this.accent,
    this.size = 30,
    this.iconSize = 16,
    this.circular = false,
    this.animate = false,
  });

  final OrbitalIconKind? glyph;
  final Color accent;
  final double size;
  final double iconSize;
  final bool circular;
  final bool animate;

  @override
  Widget build(BuildContext context) {
    return Container(
      width: size,
      height: size,
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: accent.withValues(alpha: 0.14),
        shape: circular ? BoxShape.circle : BoxShape.rectangle,
        borderRadius: circular ? null : BorderRadius.circular(4),
        border: Border.all(color: accent.withValues(alpha: 0.34)),
      ),
      child: OrbitalGlyph(
        kind: glyph ?? OrbitalIconKind.circleDot,
        size: iconSize,
        color: accent,
        animate: animate,
      ),
    );
  }
}

/// Cohesive aerospace secondary button (`>=38dp` compact or `46dp` standard, tinted border).
class OrbitalActionButton extends StatelessWidget {
  const OrbitalActionButton({
    super.key,
    required this.label,
    required this.pal,
    required this.onPressed,
    this.glyph,
    this.accent,
    this.animateGlyph = false,
    this.height = 42,
  });

  final String label;
  final SendMePalette pal;
  final VoidCallback? onPressed;
  final OrbitalIconKind? glyph;
  final Color? accent;
  final bool animateGlyph;
  final double height;

  @override
  Widget build(BuildContext context) {
    final c = accent ?? pal.cyan;
    final fg = accent ?? pal.text;
    return SizedBox(
      height: height,
      child: Material(
        color: pal.tile,
        borderRadius: BorderRadius.circular(10),
        child: InkWell(
          onTap: onPressed,
          borderRadius: BorderRadius.circular(10),
          child: Container(
            padding: const EdgeInsets.symmetric(horizontal: 10),
            decoration: BoxDecoration(
              borderRadius: BorderRadius.circular(10),
              border: Border.all(color: c.withValues(alpha: 0.42)),
            ),
            child: Row(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                if (glyph != null) ...[
                  OrbitalGlyph(
                    kind: glyph!,
                    size: 15.5,
                    color: c,
                    animate: animateGlyph,
                  ),
                  const SizedBox(width: 6),
                ],
                Flexible(
                  child: Text(
                    label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(
                      fontFamily: 'JetBrainsMono',
                      fontSize: 9.6,
                      fontWeight: FontWeight.w700,
                      color: onPressed == null ? pal.muted : fg,
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// External-label recessed `#070B12` aerospace input well (zero floating-label border breaks).
class OrbitalInputField extends StatelessWidget {
  const OrbitalInputField({
    super.key,
    required this.label,
    required this.controller,
    required this.pal,
    this.hintText,
    this.keyboardType,
    this.maxLength,
    this.onChanged,
  });

  final String label;
  final TextEditingController controller;
  final SendMePalette pal;
  final String? hintText;
  final TextInputType? keyboardType;
  final int? maxLength;
  final ValueChanged<String>? onChanged;

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text(
          label,
          style: TextStyle(
            fontFamily: 'JetBrainsMono',
            fontSize: 8.2,
            fontWeight: FontWeight.w700,
            letterSpacing: 0.6,
            color: pal.muted,
          ),
        ),
        const SizedBox(height: 5),
        TextField(
          controller: controller,
          keyboardType: keyboardType,
          maxLength: maxLength,
          onChanged: onChanged,
          style: TextStyle(
            color: pal.text,
            fontFamily: 'JetBrainsMono',
            fontSize: 12.8,
          ),
          decoration: InputDecoration(
            hintText: hintText,
            hintStyle: TextStyle(
              color: pal.muted.withValues(alpha: 0.85),
              fontFamily: 'JetBrainsMono',
              fontSize: 11.4,
            ),
            counterText: '',
            filled: true,
            fillColor: pal.well,
            contentPadding: const EdgeInsets.symmetric(
              horizontal: 12,
              vertical: 12,
            ),
            border: OutlineInputBorder(
              borderRadius: BorderRadius.circular(10),
              borderSide: BorderSide(color: pal.border),
            ),
            enabledBorder: OutlineInputBorder(
              borderRadius: BorderRadius.circular(10),
              borderSide: BorderSide(color: pal.border),
            ),
            focusedBorder: OutlineInputBorder(
              borderRadius: BorderRadius.circular(10),
              borderSide: BorderSide(color: pal.cyan, width: 1.3),
            ),
          ),
        ),
      ],
    );
  }
}
