import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../../../../domain/models/sendme_models.dart';
import '../../../core/theme.dart';

/// Full-height animated ORBITAL-9 propulsion rocket bay with stepped low-FPS telemetry motion.
class OrbitalRocketBay extends StatefulWidget {
  const OrbitalRocketBay({
    super.key,
    required this.targetName,
    required this.padLabel,
    required this.linked,
    required this.stage,
    required this.progress,
    required this.pulseToken,
    required this.stagedCount,
    this.stagedColors = const [],
    required this.pal,
    this.offline = false,
    this.reconnecting = false,
    this.onNodeTap,
  });

  final String targetName;
  final String padLabel;
  final bool linked;
  final OrbitalStage stage;
  final double progress;
  final int pulseToken;
  final int stagedCount;
  final List<Color> stagedColors;
  final SendMePalette pal;
  final bool offline;
  final bool reconnecting;
  final VoidCallback? onNodeTap;

  @override
  State<OrbitalRocketBay> createState() => _OrbitalRocketBayState();
}

class _OrbitalRocketBayState extends State<OrbitalRocketBay> {
  @override
  Widget build(BuildContext context) {
    // Locked 1:1 to SendMeViewModel's 6.8s mission timer so bay + strip never drift!
    final stage = widget.stage;
    final progress = widget.progress.clamp(0.0, 1.0);
    final pct = (progress * 100).round();
    final statusTxt = switch (stage) {
      OrbitalStage.staged =>
        progress > 0.01 ? 'T-00:01 • IGNITION' : 'T-00:00 • STAGED',
      OrbitalStage.orbit => 'T+00:02 • ASCENT',
      OrbitalStage.deploy => 'T+00:05 • DEPLOY',
      OrbitalStage.returning => 'T+00:07 • RETURN',
    };

    return Container(
      width: 134,
      decoration: BoxDecoration(
        color: widget.pal.bay,
        borderRadius: BorderRadius.circular(18),
        border: Border.all(color: widget.pal.border),
      ),
      padding: const EdgeInsets.all(8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              Text(
                '● ORBIT',
                style: TextStyle(
                  fontFamily: 'JetBrainsMono',
                  fontSize: 8.2,
                  fontWeight: FontWeight.w700,
                  color: widget.linked ? widget.pal.success : widget.pal.muted,
                ),
              ),
              Text(
                '$pct%',
                style: TextStyle(
                  fontFamily: 'JetBrainsMono',
                  fontSize: 8.2,
                  color: widget.pal.muted,
                ),
              ),
            ],
          ),
          const SizedBox(height: 1),
          Text(
            statusTxt,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontFamily: 'JetBrainsMono',
              fontSize: 7.9,
              fontWeight: FontWeight.w700,
              color: widget.pal.cyan,
            ),
          ),
          const SizedBox(height: 4),
          Expanded(
            child: GestureDetector(
              behavior: HitTestBehavior.translucent,
              onTap: widget.onNodeTap,
              child: CustomPaint(
                painter: _RocketBayPainter(
                  targetName: widget.targetName,
                  padLabel: widget.padLabel,
                  linked: widget.linked,
                  offline: widget.offline,
                  reconnecting: widget.reconnecting,
                  stage: stage,
                  progress: progress,
                  tick: (progress * 1000).round(),
                  stagedCount: widget.stagedCount,
                  stagedColors: widget.stagedColors,
                  pal: widget.pal,
                ),
                child: const SizedBox.expand(),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _RocketBayPainter extends CustomPainter {
  const _RocketBayPainter({
    required this.targetName,
    required this.padLabel,
    required this.linked,
    required this.offline,
    required this.reconnecting,
    required this.stage,
    required this.progress,
    required this.tick,
    required this.stagedCount,
    required this.stagedColors,
    required this.pal,
  });

  final String targetName;
  final String padLabel;
  final bool linked;
  final bool offline;
  final bool reconnecting;
  final OrbitalStage stage;
  final double progress;
  final int tick;
  final int stagedCount;
  final List<Color> stagedColors;
  final SendMePalette pal;

  @override
  void paint(Canvas canvas, Size size) {
    // Subtle cyan 18px telemetry grid
    final gridPaint = Paint()
      ..color = pal.cyan.withValues(alpha: 0.045)
      ..strokeWidth = 1;
    for (var x = 18.0; x < size.width; x += 18) {
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), gridPaint);
    }
    for (var y = 18.0; y < size.height; y += 18) {
      canvas.drawLine(Offset(0, y), Offset(size.width, y), gridPaint);
    }

    // Starfield dots
    canvas.drawCircle(
      Offset(size.width * 0.22, size.height * 0.16),
      1.2,
      Paint()..color = Colors.white.withValues(alpha: 0.55),
    );
    canvas.drawCircle(
      Offset(size.width * 0.78, size.height * 0.14),
      1.2,
      Paint()..color = pal.cyan.withValues(alpha: 0.65),
    );
    canvas.drawCircle(
      Offset(size.width * 0.84, size.height * 0.52),
      1.3,
      Paint()..color = Colors.white.withValues(alpha: 0.35),
    );
    canvas.drawCircle(
      Offset(size.width * 0.28, size.height * 0.62),
      1.1,
      Paint()..color = pal.orange.withValues(alpha: 0.45),
    );

    final cx = size.width * 0.58;
    const targetY = 26.0;
    final padY = size.height - 20.0;
    // Target planetary destination orb (shaded planet + ring + crisp callsign band!)
    final ringColor = reconnecting
        ? pal.amber
        : (offline ? pal.error : (linked ? pal.success : pal.muted));
    final planetCall = orbitalPlanetCallsign(targetName, isHostEarth: true);
    final nodeText = reconnecting ? 'SYNC' : (offline ? 'NO LINK' : planetCall);
    final lockPulse = stage == OrbitalStage.deploy ? 3.5 : 0.0;
    _drawPlanetOrb(
      canvas,
      Offset(cx, targetY),
      20.0 + lockPulse,
      orbitalPlanetKind(planetCall),
      ringColor,
      linked,
    );
    final nameRect = RRect.fromRectAndRadius(
      Rect.fromCenter(
        center: Offset(cx, targetY + 12.0),
        width: 49,
        height: 13.5,
      ),
      const Radius.circular(4),
    );
    canvas.drawRRect(nameRect, Paint()..color = const Color(0xE60A0F19));
    canvas.drawRRect(
      nameRect,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.85
        ..color = ringColor.withValues(alpha: 0.62),
    );
    _drawCenteredText(
      canvas,
      nodeText,
      nameRect.center,
      TextStyle(
        fontFamily: 'JetBrainsMono',
        fontSize: offline && !reconnecting ? 6.0 : 6.7,
        fontWeight: FontWeight.w700,
        color: offline && !reconnecting
            ? const Color(0xFFFECACA)
            : const Color(0xFFF4F6FA),
      ),
    );

    // Dashed vertical trajectory
    final trajPaint = Paint()
      ..color = pal.cyan.withValues(alpha: 0.62)
      ..strokeWidth = 1.5;
    for (var y = targetY + 26; y < padY - 125; y += 9) {
      canvas.drawLine(
        Offset(cx, y),
        Offset(cx, (y + 4.5).clamp(0.0, padY - 125)),
        trajPaint,
      );
    }

    // LC-39A / Mechazilla-style steel truss launch tower
    final towerTop = (padY - 175).clamp(64.0, padY - 90.0);
    const tx = 7.0;
    const tw = 15.0;
    const railCol = Color(0xFF475569);
    const railHi = Color(0xFF94A3B8);
    const trussCol = Color(0xFF334155);
    canvas.drawRect(
      Rect.fromLTRB(tx + 1.4, towerTop, tx + tw - 1.4, padY),
      Paint()..color = const Color(0xAA0C121C),
    );
    canvas.drawRect(
      Rect.fromLTRB(tx, towerTop, tx + 2.5, padY),
      Paint()..color = railCol,
    );
    canvas.drawRect(
      Rect.fromLTRB(tx + tw - 2.5, towerTop, tx + tw, padY),
      Paint()..color = railCol,
    );
    canvas.drawLine(
      Offset(tx, towerTop),
      Offset(tx, padY),
      Paint()
        ..color = railHi
        ..strokeWidth = 0.7,
    );
    final bayH = (padY - towerTop) / 6.0;
    final xBrace = Paint()
      ..color = trussCol
      ..strokeWidth = 0.85;
    final girder = Paint()
      ..color = railHi
      ..strokeWidth = 0.95;
    for (var i = 0; i < 6; i++) {
      final y0 = towerTop + i * bayH;
      final y1 = y0 + bayH;
      canvas.drawLine(Offset(tx + 1.4, y0), Offset(tx + tw - 1.4, y0), girder);
      canvas.drawLine(
        Offset(tx + 2.0, y0 + 1.0),
        Offset(tx + tw - 2.0, y1 - 1.0),
        xBrace,
      );
      canvas.drawLine(
        Offset(tx + tw - 2.0, y0 + 1.0),
        Offset(tx + 2.0, y1 - 1.0),
        xBrace,
      );
    }
    // Lightning mast spire + warning beacon
    const mastX = tx + tw * 0.5;
    canvas.drawLine(
      Offset(mastX, towerTop),
      Offset(mastX, towerTop - 13.0),
      Paint()
        ..color = railHi
        ..strokeWidth = 1.15,
    );
    canvas.drawCircle(
      Offset(mastX, towerTop - 14.0),
      1.8,
      Paint()..color = pal.orange,
    );
    // Articulated crew access / strongback truss swing arm
    final armY = towerTop + 48.0;
    const armX0 = tx + tw;
    const armX1 = armX0 + 15.0;
    canvas.drawLine(
      Offset(armX0, armY - 1.8),
      Offset(armX1, armY - 1.8),
      Paint()
        ..color = railHi
        ..strokeWidth = 1.15,
    );
    canvas.drawLine(
      Offset(armX0, armY + 2.2),
      Offset(armX1, armY + 0.8),
      Paint()
        ..color = railCol
        ..strokeWidth = 0.95,
    );
    canvas.drawLine(
      Offset(armX0 + 5.5, armY - 1.8),
      Offset(armX0 + 10.0, armY + 1.6),
      Paint()
        ..color = trussCol
        ..strokeWidth = 0.8,
    );
    canvas.drawCircle(
      Offset(armX1 + 0.5, armY - 0.5),
      1.6,
      Paint()..color = pal.cyan,
    );

    // Concrete flame-trench pad base with amber caution chevrons
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTWH(4, padY, size.width - 8, 5.5),
        const Radius.circular(2),
      ),
      Paint()..color = const Color(0xFF232C3D),
    );
    canvas.drawLine(
      Offset(5, padY + 0.5),
      Offset(size.width - 5, padY + 0.5),
      Paint()
        ..color = const Color(0xFF64748B)
        ..strokeWidth = 0.8,
    );
    for (final sx in const [6.5, 13.0, 19.5]) {
      canvas.drawRect(
        Rect.fromLTWH(sx, padY + 1.5, 3.6, 2.8),
        Paint()..color = const Color(0x8CF59E0B),
      );
    }
    _drawCenteredText(
      canvas,
      padLabel,
      Offset(size.width * 0.5, size.height - 6.5),
      TextStyle(
        fontFamily: 'JetBrainsMono',
        fontSize: 7.2,
        fontWeight: FontWeight.w600,
        color: pal.muted,
      ),
    );

    // SpaceX Falcon 9 Block 5 6.8s Choreographed Launch -> Fairing Jettison -> Payload Dissolve -> RTN
    // Stops rocket nose just ~4px below target ring rim so payloads visibly glide UP into the green ring!
    final pNorm = progress.clamp(0.0, 1.0);
    final maxLift = (padY - targetY - 196.0).clamp(52.0, 420.0);
    final startOpen = stagedCount > 0 ? 1.0 : 0.72;
    final double lift;
    final double flameAlpha;
    final double fairingOpen;
    final double fairingDrift;
    final double fairingAlpha;
    final double legDeploy;
    final double finAngle;
    final bool showPayload;
    final double payloadT;
    final double dockRipple;
    final bool retroBurn;
    if (stage == OrbitalStage.staged && pNorm <= 0.005) {
      lift = 0.0;
      flameAlpha = 0.0;
      fairingOpen = startOpen;
      fairingDrift = 0.0;
      fairingAlpha = 1.0;
      legDeploy = 1.0;
      finAngle = 0.0;
      showPayload = false;
      payloadT = 0.0;
      dockRipple = 0.0;
      retroBurn = false;
    } else if (pNorm < 0.16) {
      final t = _easeInOutCubic((pNorm / 0.16).clamp(0.0, 1.0));
      lift = 0.0;
      flameAlpha = 0.56 * t;
      fairingOpen = startOpen * (1.0 - t);
      fairingDrift = 0.0;
      fairingAlpha = 1.0;
      legDeploy = 1.0;
      finAngle = 0.0;
      showPayload = false;
      payloadT = 0.0;
      dockRipple = 0.0;
      retroBurn = false;
    } else if (pNorm < 0.50) {
      final t = ((pNorm - 0.16) / 0.34).clamp(0.0, 1.0);
      final eased = _easeInOutCubic(t);
      lift = maxLift * eased;
      final meco = t > 0.80 ? (1.0 - (t - 0.80) / 0.20) : 1.0;
      flameAlpha =
          (0.74 + 0.26 * (1.0 - (t - 0.4).abs().clamp(0.0, 0.6))) * meco;
      fairingOpen = 0.0;
      fairingDrift = 0.0;
      fairingAlpha = 1.0;
      legDeploy = (1.0 - (t / 0.20).clamp(0.0, 1.0)).clamp(0.0, 1.0);
      finAngle = 0.0;
      showPayload = false;
      payloadT = 0.0;
      dockRipple = 0.0;
      retroBurn = false;
    } else if (pNorm < 0.76) {
      final t = ((pNorm - 0.50) / 0.26).clamp(0.0, 1.0);
      lift = maxLift;
      flameAlpha = 0.14 * (1.0 - t);
      fairingOpen = _easeOutCubic((t / 0.42).clamp(0.0, 1.0));
      fairingDrift = _easeInOutCubic(t);
      fairingAlpha = math
          .pow((1.0 - ((t - 0.28) / 0.72).clamp(0.0, 1.0)), 1.25)
          .toDouble();
      legDeploy = 0.0;
      finAngle = 0.40 * t;
      showPayload = true;
      payloadT = t;
      dockRipple = t > 0.48 ? (t - 0.48) / 0.52 : 0.0;
      retroBurn = false;
    } else {
      final t = ((pNorm - 0.76) / 0.24).clamp(0.0, 1.0);
      final desc = _easeInOutCubic(t);
      final legs = ((t - 0.56) / 0.36).clamp(0.0, 1.0);
      final resetFairing = t > 0.80 ? (t - 0.80) / 0.20 : 0.0;
      lift = maxLift * (1.0 - desc);
      flameAlpha = t > 0.88 ? ((1.0 - t) / 0.12).clamp(0.0, 1.0) * 0.82 : 0.72;
      fairingOpen = 0.70 * resetFairing;
      fairingDrift = 0.0;
      fairingAlpha = resetFairing;
      legDeploy = legs;
      finAngle = (1.0 - legs) * 0.9;
      showPayload = false;
      payloadT = 1.0;
      dockRipple = (1.0 - t * 1.5).clamp(0.0, 1.0);
      retroBurn = true;
    }

    // Dual concentric green orbital absorption ripples inside target ring!
    if (dockRipple > 0.02) {
      for (final off in [0.0, 0.25]) {
        final rt = ((dockRipple - off) / (1.0 - off)).clamp(0.0, 1.0);
        if (rt <= 0.01) continue;
        final rr = 21.0 + rt * 22.0;
        final ra = ((1.0 - rt) * 0.78).clamp(0.0, 1.0);
        canvas.drawCircle(
          Offset(cx, targetY),
          rr,
          Paint()
            ..style = PaintingStyle.stroke
            ..strokeWidth = 1.6
            ..color = pal.success.withValues(alpha: ra),
        );
      }
      canvas.drawCircle(
        Offset(cx, targetY),
        19.0,
        Paint()
          ..color = pal.success.withValues(
            alpha: ((1.0 - dockRipple) * 0.22).clamp(0.0, 0.3),
          ),
      );
    }

    final baseY = padY - lift;

    // Liftoff / landing launchpad exhaust smoke plume near pad
    if (flameAlpha > 0.25 && lift < 62.0) {
      final sa = ((1.0 - lift / 62.0) * flameAlpha * 0.53).clamp(0.0, 0.56);
      final sp = Paint()..color = const Color(0xFFCBD5E1).withValues(alpha: sa);
      for (final (ox, oy, rad) in [
        (-24.0, -4.0, 9.0),
        (24.0, -4.0, 9.5),
        (-35.0, 0.0, 6.5),
        (35.0, 0.0, 6.5),
        (0.0, -2.0, 11.0),
      ]) {
        canvas.drawCircle(
          Offset(cx + ox + math.sin(pNorm * 20.0) * 2.5, padY + oy),
          rad * (0.82 + pNorm * 0.42),
          sp,
        );
      }
    }

    // Multi-layer Merlin 1D plume with pulsing Mach shock diamonds & cyan retro-burn
    final nozzleY = baseY - 12.0;
    if (flameAlpha > 0.05) {
      final flicker = 0.88 + 0.22 * math.sin(pNorm * 58.0).abs();
      final fh = (36.0 + 28.0 * flameAlpha) * flicker;
      final aOuter = (flameAlpha * 0.88).clamp(0.0, 1.0);
      final outerColor = retroBurn
          ? pal.cyan.withValues(alpha: aOuter * 0.5)
          : const Color(0xFFFF5A1F).withValues(alpha: aOuter);
      canvas.drawPath(
        Path()
          ..moveTo(cx - 10.5, nozzleY)
          ..lineTo(cx + 10.5, nozzleY)
          ..lineTo(cx + 4.0, nozzleY + fh * 0.52)
          ..lineTo(cx, nozzleY + fh)
          ..lineTo(cx - 4.0, nozzleY + fh * 0.52)
          ..close(),
        Paint()..color = outerColor,
      );
      canvas.drawPath(
        Path()
          ..moveTo(cx - 6.8, nozzleY)
          ..lineTo(cx + 6.8, nozzleY)
          ..lineTo(cx, nozzleY + fh * 0.74)
          ..close(),
        Paint()..color = const Color(0xFFFBBF24).withValues(alpha: aOuter),
      );
      canvas.drawPath(
        Path()
          ..moveTo(cx - 3.6, nozzleY)
          ..lineTo(cx + 3.6, nozzleY)
          ..lineTo(cx, nozzleY + fh * 0.45)
          ..close(),
        Paint()..color = const Color(0xFFFFFFF5).withValues(alpha: aOuter),
      );
      // 3 pulsing Mach shock diamonds down supersonic core
      for (final dFrac in [0.24, 0.44, 0.64]) {
        final dy = nozzleY + fh * dFrac;
        final dw = 2.6 * (1.1 - dFrac * 0.65);
        canvas.drawPath(
          Path()
            ..moveTo(cx, dy - dw * 1.5)
            ..lineTo(cx + dw, dy)
            ..lineTo(cx, dy + dw * 1.5)
            ..lineTo(cx - dw, dy)
            ..close(),
          Paint()
            ..color = const Color(0xFFFFFAD2)
                .withValues(alpha: (flameAlpha * 0.84).clamp(0.0, 1.0)),
        );
      }
    }

    // Retractable carbon-composite SpaceX landing legs (deploy for pad/landing, tuck in ascent)
    final legSpread = 9.5 * legDeploy;
    final legDrop = 15.0 * legDeploy;
    final legFill = Paint()..color = const Color(0xFF263144);
    final legStroke = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.6
      ..color = const Color(0xFF475569);
    for (final sign in [-1.0, 1.0]) {
      final leg = Path()
        ..moveTo(cx + sign * 11.2, baseY - 31.0)
        ..lineTo(cx + sign * (12.5 + legSpread), baseY - 16.0 + legDrop)
        ..lineTo(cx + sign * (9.0 + legSpread * 0.85), baseY - 16.0 + legDrop)
        ..lineTo(cx + sign * 7.8, baseY - 20.0)
        ..close();
      canvas.drawPath(leg, legFill);
      canvas.drawPath(leg, legStroke);
    }

    // Merlin Octaweb engine skirt + 3 nozzle bells
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTRB(cx - 11.5, baseY - 19.0, cx + 11.5, baseY - 14.5),
        const Radius.circular(1),
      ),
      Paint()..color = const Color(0xFF0F172A),
    );
    final nozzleFill = Paint()..color = const Color(0xFF334155);
    final nozzleStroke = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.5
      ..color = const Color(0xFF94A3B8);
    for (final nx in [-6.5, 0.0, 6.5]) {
      final bell = Path()
        ..moveTo(cx + nx - 2.6, baseY - 14.5)
        ..lineTo(cx + nx + 2.6, baseY - 14.5)
        ..lineTo(cx + nx + 3.4, nozzleY)
        ..lineTo(cx + nx - 3.4, nozzleY)
        ..close();
      canvas.drawPath(bell, nozzleFill);
      canvas.drawPath(bell, nozzleStroke);
    }

    // 7-band 3D cylindrical shaded booster body (ORBITAL-9, 1:1 with Windows!)
    final bodyTop = baseY - 102.0;
    final bodyBot = baseY - 19.0;
    for (final (x0, x1, col) in const [
      (-12.0, -9.2, Color(0xFF708098)),
      (-9.2, -5.8, Color(0xFFB8C6D6)),
      (-5.8, -1.6, Color(0xFFF1F5F9)),
      (-1.6, 2.2, Color(0xFFFFFFFF)),
      (2.2, 6.0, Color(0xFFD6E0EC)),
      (6.0, 9.4, Color(0xFF94A3B8)),
      (9.4, 12.0, Color(0xFF54647C)),
    ]) {
      canvas.drawRect(
        Rect.fromLTRB(cx + x0, bodyTop, cx + x1, bodyBot),
        Paint()..color = col,
      );
    }
    // Carbon cable raceway stripe & interstage trim
    canvas.drawRect(
      Rect.fromLTRB(cx - 10.6, bodyTop + 4.0, cx - 8.8, bodyBot),
      Paint()..color = const Color(0xFF182234),
    );
    canvas.drawRect(
      Rect.fromLTRB(cx - 12.0, baseY - 92.0, cx + 12.0, baseY - 88.0),
      Paint()..color = const Color(0xFF141E2E),
    );
    // Vertical rotated ORBITAL-9 booster stenciling
    canvas.save();
    canvas.translate(cx + 0.5, baseY - 54.0);
    canvas.rotate(-math.pi / 2);
    _drawCenteredText(
      canvas,
      'ORBITAL-9',
      Offset.zero,
      const TextStyle(
        fontFamily: 'JetBrainsMono',
        fontSize: 6.3,
        fontWeight: FontWeight.w700,
        color: Color(0xFF1E293B),
      ),
    );
    canvas.restore();
    // Carbon-composite interstage ring + metallic lip
    canvas.drawRect(
      Rect.fromLTRB(cx - 12.0, baseY - 113.0, cx + 12.0, baseY - 102.0),
      Paint()..color = const Color(0xFF0D1524),
    );
    canvas.drawLine(
      Offset(cx - 12.0, baseY - 102.0),
      Offset(cx + 12.0, baseY - 102.0),
      Paint()
        ..strokeWidth = 0.8
        ..color = const Color(0xFF64748B),
    );
    // Titanium waffle grid fins (extend wider during RTN aero descent)
    final finW = 4.6 + finAngle * 3.0;
    final finFill = Paint()..color = const Color(0xFF475569);
    final finStroke = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.6
      ..color = const Color(0xFF94A3B8);
    for (final sign in [-1.0, 1.0]) {
      final fr = RRect.fromRectAndRadius(
        sign < 0
            ? Rect.fromLTWH(cx - 12.0 - finW, baseY - 99.0, finW, 5.2)
            : Rect.fromLTWH(cx + 12.0, baseY - 99.0, finW, 5.2),
        const Radius.circular(1),
      );
      canvas.drawRRect(fr, finFill);
      canvas.drawRRect(fr, finStroke);
    }

    // Recessed dark graphite payload adapter cavity (no thick neon box!)
    final bayBox = Rect.fromLTRB(
      cx - 13.0,
      baseY - 148.0,
      cx + 13.0,
      baseY - 113.0,
    );
    final bayRRect = RRect.fromRectAndRadius(bayBox, const Radius.circular(4));
    canvas.drawRRect(bayRRect, Paint()..color = const Color(0xFF0A101C));
    if (fairingOpen > 0.15) {
      canvas.drawRRect(
        bayRRect,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 0.75
          ..color = const Color(0xFF64748B)
              .withValues(alpha: (fairingOpen * 0.45).clamp(0.0, 0.5)),
      );
    }

    Color crateColor(int idx) =>
        idx < stagedColors.length ? stagedColors[idx] : pal.cyan;
    if (!showPayload) {
      final visibleBlocks = stagedCount.clamp(0, 5);
      for (var i = 0; i < visibleBlocks; i++) {
        final by = bayBox.bottom - 3.5 - (i * 6.4);
        final blk = Rect.fromLTRB(cx - 8.5, by - 5.0, cx + 8.5, by);
        final rrect = RRect.fromRectAndRadius(blk, const Radius.circular(1));
        canvas.drawRRect(rrect, Paint()..color = crateColor(i));
        canvas.drawRRect(
          rrect,
          Paint()
            ..style = PaintingStyle.stroke
            ..strokeWidth = 0.6
            ..color = const Color(0xFF0A101C).withValues(alpha: 0.72),
        );
        canvas.drawLine(
          Offset(blk.left + 1.2, blk.top + 0.9),
          Offset(blk.right - 1.2, blk.top + 0.9),
          Paint()
            ..strokeWidth = 0.75
            ..color = Colors.white.withValues(alpha: 0.52),
        );
      }
      if (stagedCount > 5) {
        _drawCenteredText(
          canvas,
          '+${stagedCount - 5}',
          Offset(cx, bayBox.top + 6.0),
          TextStyle(
            fontFamily: 'JetBrainsMono',
            fontSize: 6.0,
            fontWeight: FontWeight.w700,
            color: pal.cyan,
          ),
        );
      }
    } else {
      // Stacked payloads rise slowly into green target ring & dissolve in their category colors!
      final count = math.max(stagedColors.length, stagedCount).clamp(1, 3);
      final bayCy = bayBox.center.dy;
      final dissolve = ((payloadT - 0.58) / 0.42).clamp(0.0, 1.0);
      for (var i = 0; i < count; i++) {
        final localT = ((payloadT - i * 0.12) / 0.72).clamp(0.0, 1.0);
        if (localT <= 0.01) continue;
        final py = bayCy + (targetY - bayCy) * _easeOutCubic(localT);
        final scale = 1.0 - dissolve * 0.55;
        final pa = (1.0 - dissolve).clamp(0.0, 1.0);
        if (pa < 0.04) continue;
        final c = crateColor(i);
        final pr = RRect.fromRectAndRadius(
          Rect.fromCenter(
            center: Offset(cx, py),
            width: 18.0 * scale,
            height: 7.0 * scale,
          ),
          const Radius.circular(2),
        );
        canvas.drawRRect(pr, Paint()..color = c.withValues(alpha: pa * 0.96));
        canvas.drawRRect(
          pr,
          Paint()
            ..style = PaintingStyle.stroke
            ..strokeWidth = 0.9
            ..color = Colors.white.withValues(alpha: pa * 0.5),
        );
      }
    }

    // 3D Sculpted 12-point tangent-ogive clamshell fairing halves
    // (open w/ dark acoustic interior, drift left/right & fade on jettison!)
    if (fairingAlpha > 0.03) {
      final fa = fairingAlpha.clamp(0.0, 1.0);
      Path ogivePath(double side) {
        final p = Path()..moveTo(0, 0);
        for (var k = 0; k <= 10; k++) {
          final u = k / 10.0;
          final w =
              13.8 * (1.0 - math.pow(u, 1.85).toDouble()) +
              2.4 * math.sin(u * math.pi);
          p.lineTo(side * w, -u * 58.0);
        }
        p.lineTo(0, -58.0);
        p.close();
        return p;
      }

      Path cavityPath(double side) {
        final p = Path()..moveTo(0, -2.0);
        for (var k = 0; k <= 8; k++) {
          final u = k / 8.0;
          final w =
              (10.8 * (1.0 - math.pow(u, 1.85).toDouble()) +
                      1.8 * math.sin(u * math.pi))
                  .clamp(0.0, 20.0);
          p.lineTo(side * w, -2.0 - u * 50.0);
        }
        p.lineTo(0, -52.0);
        p.close();
        return p;
      }

      final shellStroke = Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.75
        ..color = const Color(0xFF788CA8).withValues(alpha: fa);

      for (final side in [-1.0, 1.0]) {
        final slideX = side * (9.5 * fairingOpen + 54.0 * fairingDrift);
        final driftY =
            -24.0 * fairingDrift + 10.0 * fairingDrift * fairingDrift;
        final ang = side * (0.34 * fairingOpen + 0.85 * fairingDrift);
        final pivotX = cx + side * 2.0 + slideX;
        final pivotY = baseY - 113.0 + driftY;

        canvas.save();
        canvas.translate(pivotX, pivotY);
        canvas.rotate(ang);
        final outer = ogivePath(side);
        canvas.drawPath(
          outer,
          Paint()
            ..color =
                (side < 0 ? const Color(0xFFEEF3F9) : const Color(0xFFBAC8DA))
                    .withValues(alpha: fa),
        );
        canvas.drawPath(outer, shellStroke);
        // Subtle 3D longitudinal specular ridge on sunlit exterior half
        if (side < 0) {
          final ridge = Path()
            ..moveTo(-5.2, -3.0)
            ..lineTo(-4.0, -34.0)
            ..lineTo(-1.2, -54.0);
          canvas.drawPath(
            ridge,
            Paint()
              ..style = PaintingStyle.stroke
              ..strokeWidth = 2.0
              ..strokeCap = StrokeCap.round
              ..color = Colors.white.withValues(alpha: fa * 0.5),
          );
        }
        // Dark recessed acoustic interior liner visible when open
        if (fairingOpen > 0.14) {
          canvas.drawPath(
            cavityPath(side),
            Paint()
              ..color = const Color(0xFF101826)
                  .withValues(alpha: fa * fairingOpen.clamp(0.0, 1.0)),
          );
        }
        canvas.restore();
      }
    }
  }

  @override
  bool shouldRepaint(covariant _RocketBayPainter oldDelegate) =>
      oldDelegate.stage != stage ||
      oldDelegate.progress != progress ||
      oldDelegate.tick != tick ||
      oldDelegate.linked != linked ||
      oldDelegate.offline != offline ||
      oldDelegate.reconnecting != reconnecting ||
      oldDelegate.stagedCount != stagedCount ||
      !_sameColors(oldDelegate.stagedColors, stagedColors) ||
      oldDelegate.targetName != targetName ||
      oldDelegate.padLabel != padLabel;
}

/// Full-height animated deep-space parachute & reentry capsule descent bay matching Windows.
class OrbitalParachuteBay extends StatefulWidget {
  const OrbitalParachuteBay({
    super.key,
    required this.peerLabel,
    required this.linkLabel,
    required this.armed,
    required this.receiving,
    required this.hasPayload,
    this.hasPending = false,
    required this.stage,
    required this.progress,
    required this.pulseToken,
    required this.pal,
    this.offline = false,
    this.reconnecting = false,
    this.onNodeTap,
  });

  final String peerLabel;
  final String linkLabel;
  final bool armed;
  final bool receiving;
  final bool hasPayload;
  final bool hasPending;
  final OrbitalStage stage;
  final double progress;
  final int pulseToken;
  final SendMePalette pal;
  final bool offline;
  final bool reconnecting;
  final VoidCallback? onNodeTap;

  @override
  State<OrbitalParachuteBay> createState() => _OrbitalParachuteBayState();
}

class _OrbitalParachuteBayState extends State<OrbitalParachuteBay> {
  @override
  Widget build(BuildContext context) {
    // Locked 1:1 to SendMeViewModel's 5.8s EDL timer so capsule + strip never drift!
    final active = widget.receiving;
    final progress = widget.progress.clamp(0.0, 1.0);
    final OrbitalStage displayStage = widget.stage;
    final stageTxt = switch (displayStage) {
      OrbitalStage.staged =>
        active
            ? 'SEP • RELEASE'
            : (widget.hasPending
                  ? 'DROP • READY'
                  : '${widget.linkLabel} • EDL READY'),
      OrbitalStage.orbit => 'RI • BLACKOUT',
      OrbitalStage.deploy => 'MAIN CHUTE',
      OrbitalStage.returning => active ? 'SPLASHDOWN' : 'BEACON • LOCK',
    };

    return Container(
      width: 134,
      decoration: BoxDecoration(
        color: widget.pal.bay,
        borderRadius: BorderRadius.circular(18),
        border: Border.all(color: widget.pal.border),
      ),
      padding: const EdgeInsets.all(8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              Text(
                '● DESCENT',
                style: TextStyle(
                  fontFamily: 'JetBrainsMono',
                  fontSize: 8.0,
                  fontWeight: FontWeight.w700,
                  color: widget.armed ? widget.pal.success : widget.pal.muted,
                ),
              ),
              Text(
                'RX',
                style: TextStyle(
                  fontFamily: 'JetBrainsMono',
                  fontSize: 8.0,
                  color: widget.pal.muted,
                ),
              ),
            ],
          ),
          const SizedBox(height: 1),
          Text(
            stageTxt,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: TextStyle(
              fontFamily: 'JetBrainsMono',
              fontSize: 7.6,
              fontWeight: FontWeight.w700,
              color: widget.pal.cyan,
            ),
          ),
          const SizedBox(height: 4),
          Expanded(
            child: GestureDetector(
              behavior: HitTestBehavior.translucent,
              onTap: widget.onNodeTap,
              child: CustomPaint(
                painter: _ParachuteBayPainter(
                  peerLabel: widget.peerLabel,
                  armed: widget.armed,
                  offline: widget.offline,
                  reconnecting: widget.reconnecting,
                  active: active,
                  hasPayload: widget.hasPayload,
                  hasPending: widget.hasPending,
                  progress: progress,
                  tick: (progress * 1000).round(),
                  pal: widget.pal,
                ),
                child: const SizedBox.expand(),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _ParachuteBayPainter extends CustomPainter {
  const _ParachuteBayPainter({
    required this.peerLabel,
    required this.armed,
    required this.offline,
    required this.reconnecting,
    required this.active,
    required this.hasPayload,
    required this.hasPending,
    required this.progress,
    required this.tick,
    required this.pal,
  });

  final String peerLabel;
  final bool armed;
  final bool offline;
  final bool reconnecting;
  final bool active;
  final bool hasPayload;
  final bool hasPending;
  final double progress;
  final int tick;
  final SendMePalette pal;

  @override
  void paint(Canvas canvas, Size size) {
    final gridPaint = Paint()
      ..color = pal.cyan.withValues(alpha: 0.045)
      ..strokeWidth = 1;
    for (var x = 18.0; x < size.width; x += 18) {
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), gridPaint);
    }
    for (var y = 18.0; y < size.height; y += 18) {
      canvas.drawLine(Offset(0, y), Offset(size.width, y), gridPaint);
    }

    for (final (fx, fy, col) in [
      (0.18, 0.16, Colors.white.withValues(alpha: 0.55)),
      (0.82, 0.14, pal.cyan.withValues(alpha: 0.60)),
      (0.24, 0.72, pal.cyan.withValues(alpha: 0.45)),
      (0.86, 0.64, pal.orange.withValues(alpha: 0.50)),
    ]) {
      canvas.drawCircle(
        Offset(size.width * fx, size.height * fy),
        1.15,
        Paint()..color = col,
      );
    }

    final cx = size.width * 0.52;
    final padY = size.height - 56.0;
    final pNorm = progress.clamp(0.0, 1.0);
    final touchdown = active && pNorm >= 0.90;

    // Authentic EDL altitude ticks (`RI` Reentry Interface -> `75` -> `50` -> `25` -> `LZ`)
    const ticks = ['RI', '75', '50', '25', 'LZ'];
    for (var i = 0; i < ticks.length; i++) {
      final frac = i / 4.0;
      final ty = 32.0 + (padY - 32.0) * frac;
      canvas.drawLine(
        Offset(0, ty),
        Offset(5, ty),
        Paint()
          ..color = pal.cyan.withValues(alpha: 0.40)
          ..strokeWidth = 0.9,
      );
      final lblY = i == 4 ? ty - 1.0 : ty;
      _drawLeftText(
        canvas,
        ticks[i],
        Offset(7, lblY),
        TextStyle(
          fontFamily: 'JetBrainsMono',
          fontSize: 6.3,
          fontWeight: FontWeight.w600,
          color: pal.muted,
        ),
      );
    }

    // Subtle vertical descent axis (stops cleanly above OCEAN • CLEAR pill — zero overlap!)
    final securedIdle = !active && !hasPending && hasPayload;
    final padGreen = touchdown || securedIdle;
    final axisBottom = (!padGreen && !active) ? padY - 34.0 : padY - 2.0;
    canvas.drawLine(
      Offset(cx, 12),
      Offset(cx, axisBottom),
      Paint()
        ..color = pal.cyan.withValues(alpha: 0.10)
        ..strokeWidth = 0.7,
    );

    // Ocean Splashdown Recovery Zone (clean concentric sea ripples — zero cutting bar, zero overlap!)
    final lzColor = padGreen
        ? pal.success
        : (hasPending ? pal.orange : pal.cyan);
    canvas.drawOval(
      Rect.fromCenter(center: Offset(cx, padY), width: 92, height: 22),
      Paint()
        ..color = const Color(0xFF0E7490)
            .withValues(alpha: padGreen ? 0.14 : 0.09),
    );
    for (final (wy, hw, wa) in [
      (padY - 1.5, size.width * 0.46, 0.12),
      (padY + 4.5, size.width * 0.42, 0.09),
    ]) {
      for (final side in [-1.0, 1.0]) {
        canvas.drawLine(
          Offset(cx + side * 38.0, wy),
          Offset(cx + side * hw, wy),
          Paint()
            ..color = pal.cyan.withValues(alpha: wa)
            ..strokeWidth = 0.8,
        );
      }
    }
    for (final (rx, ry, a) in [
      (42.0, 9.5, 0.17),
      (28.5, 6.2, 0.28),
      (15.5, 3.5, 0.40),
    ]) {
      canvas.drawOval(
        Rect.fromCenter(
          center: Offset(cx, padY),
          width: rx * 2,
          height: ry * 2,
        ),
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 0.95
          ..color = lzColor.withValues(alpha: a),
      );
    }
    canvas.drawCircle(
      Offset(cx, padY),
      padGreen ? 3.0 : 2.0,
      Paint()..color = lzColor.withValues(alpha: padGreen ? 0.88 : 0.68),
    );
    if (!padGreen && !active) {
      // Positioned cleanly ABOVE the outer ellipse (bottom at padY - 16.5, 7px clear!)
      final lzPill = RRect.fromRectAndRadius(
        Rect.fromCenter(
          center: Offset(cx, padY - 24.5),
          width: 76,
          height: 15.5,
        ),
        const Radius.circular(4),
      );
      canvas.drawRRect(lzPill, Paint()..color = const Color(0xFF0B0E14));
      canvas.drawRRect(
        lzPill,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 0.9
          ..color = lzColor.withValues(alpha: 0.58),
      );
      _drawCenteredText(
        canvas,
        hasPending ? 'DROP • READY' : 'OCEAN • CLEAR',
        lzPill.center,
        TextStyle(
          fontFamily: 'JetBrainsMono',
          fontSize: 6.5,
          fontWeight: FontWeight.w700,
          color: hasPending ? pal.orange : const Color(0xFFF4F6FA),
        ),
      );
    }
    if (touchdown) {
      final ringT = ((pNorm - 0.90) / 0.10).clamp(0.0, 1.0);
      canvas.drawOval(
        Rect.fromCenter(
          center: Offset(cx, padY + 1),
          width: 44 + ringT * 58,
          height: 12 + ringT * 18,
        ),
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.5
          ..color = pal.success.withValues(alpha: (1.0 - ringT * 0.55) * 0.78),
      );
    }

    // Real-time space-mission physical descent:
    //  - Sky Standby (!active && !hasPending && !hasPayload): capsule parked HIGH in sky, chute folded inside nose cone, empty pad below!
    //  - Pending Hold (!active && hasPending): hovers upper-mid sky awaiting user sync/save, orange lock pulse!
    //  - Entry (0.00..0.34): descends from sky with plasma bow shockwave, canopy still stowed
    //  - Deploy (0.34..0.48): plasma fades out, main multi-gore canopy inflates smoothly
    //  - Main Chute (0.48..0.90): gentle damped sway down to landing pad
    //  - Touchdown (0.90..1.00) & Secured (!active && !hasPending && hasPayload): seated firmly on green padY!
    final hullBotLanded = padY - 14.0;
    const hullBotEntry = 114.0;
    final hullBotPending = hullBotEntry + (hullBotLanded - hullBotEntry) * 0.16;
    final swayPhase = progress * 3.2;
    final double hullBot;
    final double canopyInflate;
    final double plasmaAlpha;
    final double sway;
    if (!active) {
      if (securedIdle) {
        hullBot = hullBotLanded;
      } else if (hasPending) {
        hullBot = hullBotPending;
      } else {
        hullBot = hullBotEntry;
      }
      canopyInflate = 0.0;
      plasmaAlpha = 0.0;
      sway = 0.0;
    } else if (pNorm < 0.34) {
      final t = pNorm / 0.34;
      final desc = _easeOutCubic(t) * 0.42;
      hullBot = hullBotEntry + (hullBotLanded - hullBotEntry) * desc;
      canopyInflate = 0.0;
      plasmaAlpha = 0.92 * (1.0 - t * 0.2);
      sway = math.sin(swayPhase * 7.0) * 1.4;
    } else if (pNorm < 0.48) {
      final t = (pNorm - 0.34) / 0.14;
      final desc = 0.42 + t * 0.14;
      hullBot = hullBotEntry + (hullBotLanded - hullBotEntry) * desc;
      canopyInflate = _easeOutCubic(t);
      plasmaAlpha = 0.70 * (1.0 - t);
      sway = math.sin(swayPhase * 3.8) * 4.5 * t;
    } else if (pNorm < 0.90) {
      final t = (pNorm - 0.48) / 0.42;
      final desc = 0.56 + _easeInOutCubic(t) * 0.44;
      final damp = math.pow(1.0 - t, 1.3).toDouble();
      hullBot = hullBotEntry + (hullBotLanded - hullBotEntry) * desc;
      canopyInflate = 1.0;
      plasmaAlpha = 0.0;
      sway = math.sin(swayPhase * 3.8) * 5.2 * damp;
    } else {
      final t = ((pNorm - 0.90) / 0.10).clamp(0.0, 1.0);
      hullBot = hullBotLanded;
      canopyInflate = 1.0 - _easeInOutCubic(t);
      plasmaAlpha = 0.0;
      sway = 0.0;
    }
    final hullTop = hullBot - 50.0;
    final noseY = hullTop - 5.0;
    final spreaderY = noseY - 11.0;
    final canopySkirt = spreaderY - 38.0 * (0.45 + 0.55 * canopyInflate);
    final canopyTop = canopySkirt - 44.0 * (0.35 + 0.65 * canopyInflate);
    final capCx = cx + sway * 0.35;

    // Orbital Release Pylons & Severable Umbilical Tethers:
    //  - Standby/Pending: hooked cleanly from pylons to capsule shoulder clamps!
    //  - Active descent (0.00..0.44): pyrotechnic snap! Cables whip outward & fall away under gravity!
    //  - Mid-chute / Landed: ZERO strings attached to the sky!
    final blackout = active && pNorm < 0.36;
    const podL = Offset(13, 18);
    final podR = Offset(size.width - 13, 18);
    final endL = Offset(capCx - 26, hullTop + 21);
    final endR = Offset(capCx + 26, hullTop + 21);

    if (!active && !securedIdle) {
      final rfAlpha = hasPending ? 0.72 : 0.52;
      final ctrlL = Offset(7, (podL.dy + endL.dy) * 0.52);
      final ctrlR = Offset(size.width - 7, (podR.dy + endR.dy) * 0.52);
      for (var s = 0; s < 8; s++) {
        final t0 = s / 8;
        final t1 = (s + 0.62) / 8;
        canvas.drawLine(
          _quad(podL, ctrlL, endL, t0),
          _quad(podL, ctrlL, endL, t1),
          Paint()
            ..color = pal.orange.withValues(alpha: rfAlpha)
            ..strokeWidth = 1.15,
        );
        canvas.drawLine(
          _quad(podR, ctrlR, endR, t0),
          _quad(podR, ctrlR, endR, t1),
          Paint()
            ..color = pal.cyan.withValues(alpha: rfAlpha)
            ..strokeWidth = 1.15,
        );
      }
      canvas.drawCircle(endL, 2.0, Paint()..color = pal.orange);
      canvas.drawCircle(endR, 2.0, Paint()..color = pal.cyan);
    } else if (active && pNorm < 0.44) {
      final sep = (pNorm / 0.44).clamp(0.0, 1.0);
      final fade = (1.0 - sep * sep).clamp(0.0, 1.0);
      final grav = sep * sep;
      for (final (pod, baseCol, sign) in [
        (podL, pal.orange, -1.0),
        (podR, pal.cyan, 1.0),
      ]) {
        final pTop = Offset(
          (pod.dx + sign * sep * 18.0).clamp(4.0, size.width - 4.0),
          pod.dy + grav * 128.0,
        );
        final pBot = Offset(
          (cx + sign * (30.0 + sep * 36.0)).clamp(2.0, size.width - 2.0),
          114.0 - 29.0 + grav * 195.0,
        );
        final pCtrl = Offset(
          (pTop.dx + pBot.dx) * 0.5 + sign * (10.0 + math.sin(sep * 7.5) * 6.0),
          (pTop.dy + pBot.dy) * 0.5 + 14.0 * sep,
        );
        final segPaint = Paint()
          ..color = baseCol.withValues(alpha: fade * 0.85)
          ..strokeWidth = 1.25
          ..strokeCap = StrokeCap.round;
        for (var s = 0; s < 6; s++) {
          final t0 = s / 6;
          final t1 = (s + 0.72) / 6;
          canvas.drawLine(
            _quad(pTop, pCtrl, pBot, t0),
            _quad(pTop, pCtrl, pBot, t1),
            segPaint,
          );
        }
        canvas.drawCircle(
          pBot,
          1.9,
          Paint()..color = baseCol.withValues(alpha: fade),
        );
      }
      if (pNorm < 0.14) {
        final spT = (pNorm / 0.14).clamp(0.0, 1.0);
        final spA = (1.0 - spT).clamp(0.0, 1.0);
        for (final (sx, col) in [(-28.0, pal.orange), (28.0, pal.cyan)]) {
          canvas.drawCircle(
            Offset(cx + sx, hullTop + 21),
            3.0 + spT * 9.0,
            Paint()
              ..style = PaintingStyle.stroke
              ..strokeWidth = 1.2
              ..color = const Color(0xFFFDE047).withValues(alpha: spA * 0.85),
          );
          canvas.drawCircle(
            Offset(cx + sx, hullTop + 21),
            2.2,
            Paint()..color = col.withValues(alpha: spA),
          );
        }
      }
    }
    canvas.drawCircle(podL, 4.0, Paint()..color = const Color(0xFF0B131E));
    canvas.drawCircle(
      podL,
      4.0,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.0
        ..color = pal.orange,
    );
    canvas.drawCircle(podL, 1.6, Paint()..color = pal.orange);
    canvas.drawCircle(podR, 4.0, Paint()..color = const Color(0xFF0B131E));
    canvas.drawCircle(
      podR,
      4.0,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.0
        ..color = pal.cyan,
    );
    canvas.drawCircle(podR, 1.6, Paint()..color = pal.cyan);

    // Transponder beacon wave radiating FROM the capsule itself during active descent
    if (active) {
      final waveT = (swayPhase * 1.1) % 1.0;
      canvas.drawCircle(
        Offset(capCx, hullTop + 25),
        38 + waveT * 16,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 0.9
          ..color = (blackout ? pal.orange : pal.cyan).withValues(
            alpha: (1.0 - waveT) * 0.36,
          ),
      );
    }

    // Compact status pill fitted cleanly inside the widened relay cables (zero overlap, sharper text!)
    final (tagTxt, tagW, tagCol) = touchdown
        ? ('SPLASH OK', 64.0, pal.success)
        : (!active
              ? (securedIdle
                    ? ('LOCKED', 54.0, pal.success)
                    : (hasPending
                          ? ('DROP RDY', 60.0, pal.orange)
                          : ('STANDBY', 56.0, pal.cyan)))
              : (pNorm < 0.34
                    ? ('BLACKOUT', 62.0, pal.orange)
                    : (pNorm < 0.48
                          ? ('DEPLOY', 54.0, pal.cyan)
                          : ('CHUTE', 50.0, pal.orange))));
    final tagAnchorY = canopyInflate > 0.05
        ? canopyTop - 11.0
        : ((!active && !securedIdle) ? noseY - 24.0 : noseY - 18.0);
    final tagRect = RRect.fromRectAndRadius(
      Rect.fromCenter(
        center: Offset(cx + sway * 0.4, tagAnchorY.clamp(10.0, padY)),
        width: tagW,
        height: 15.0,
      ),
      const Radius.circular(4),
    );
    canvas.drawRRect(tagRect, Paint()..color = const Color(0xFF0B0E14));
    canvas.drawRRect(
      tagRect,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1
        ..color = tagCol,
    );
    _drawCenteredText(
      canvas,
      tagTxt,
      tagRect.center,
      TextStyle(
        fontFamily: 'JetBrainsMono',
        fontSize: 6.9,
        fontWeight: FontWeight.w700,
        color: tagCol,
      ),
    );

    // Folded drogue/main canopy pack visual while parked in sky (clearly stowed before sync!)
    if (!active && !securedIdle) {
      final packRect = RRect.fromRectAndRadius(
        Rect.fromCenter(
          center: Offset(capCx, noseY - 3.5),
          width: 15,
          height: 6.5,
        ),
        const Radius.circular(3),
      );
      canvas.drawRRect(packRect, Paint()..color = const Color(0xFFEA580C));
      canvas.drawRRect(
        packRect,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 0.85
          ..color = const Color(0xFF94A3B8),
      );
      // Subtle vertical dashed drop guide straight down to empty landing zone
      final dropColor = (hasPending ? pal.orange : pal.cyan).withValues(
        alpha: 0.48,
      );
      for (var y = hullBot + 20; y < padY - 22; y += 9) {
        canvas.drawLine(
          Offset(capCx, y),
          Offset(capCx, (y + 4.5).clamp(0.0, padY - 22)),
          Paint()
            ..color = dropColor
            ..strokeWidth = 1.1,
        );
      }
    }

    // Multi-gore canopy & Kevlar shroud lines (only while inflating/descending/deflating)
    if (canopyInflate > 0.04) {
      final hw = 45.0 * (0.18 + 0.82 * canopyInflate);
      final ch = canopySkirt - canopyTop;
      final canopy = Path()
        ..moveTo(cx - hw + sway, canopySkirt)
        ..lineTo(cx - hw * 0.88 + sway, canopyTop + ch * 0.46)
        ..lineTo(cx - hw * 0.56 + sway, canopyTop + ch * 0.12)
        ..lineTo(cx - hw * 0.22 + sway, canopyTop)
        ..lineTo(cx + hw * 0.22 + sway, canopyTop)
        ..lineTo(cx + hw * 0.56 + sway, canopyTop + ch * 0.12)
        ..lineTo(cx + hw * 0.88 + sway, canopyTop + ch * 0.46)
        ..lineTo(cx + hw + sway, canopySkirt)
        ..close();
      canvas.drawPath(canopy, Paint()..color = const Color(0xFFEA580C));
      canvas.drawPath(
        canopy,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.1
          ..color = pal.orange,
      );
      for (final sign in [-1.0, 1.0]) {
        canvas.drawPath(
          Path()
            ..moveTo(cx + sign * hw * 0.52 + sway, canopySkirt)
            ..lineTo(cx + sign * hw * 0.40 + sway, canopyTop + ch * 0.27)
            ..lineTo(cx + sign * hw * 0.18 + sway, canopyTop + 1)
            ..lineTo(cx + sign * hw * 0.20 + sway, canopySkirt - 1)
            ..close(),
          Paint()..color = const Color(0xFFF1F5F9),
        );
      }
      canvas.drawLine(
        Offset(cx - hw + 2 + sway, canopySkirt - 2.5),
        Offset(cx + hw - 2 + sway, canopySkirt - 2.5),
        Paint()
          ..color = const Color(0xFF0F172A)
          ..strokeWidth = 1.4,
      );
      final vent = RRect.fromRectAndRadius(
        Rect.fromCenter(
          center: Offset(cx + sway, canopyTop + 2),
          width: 20 * (0.3 + 0.7 * canopyInflate),
          height: 4.5,
        ),
        const Radius.circular(2.5),
      );
      canvas.drawRRect(vent, Paint()..color = const Color(0xFF0F172A));
      canvas.drawRRect(
        vent,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 0.9
          ..color = const Color(0xFF94A3B8),
      );

      // 7 metallic-silver Kevlar shroud lines (matches ORBITAL-9 silver/slate palette)
      final fracs = [-0.92, -0.64, -0.36, 0.0, 0.36, 0.64, 0.92];
      for (var i = 0; i < fracs.length; i++) {
        final dx = hw * fracs[i];
        canvas.drawLine(
          Offset(cx + dx + sway, canopySkirt),
          Offset(capCx + dx * 0.16, spreaderY),
          Paint()
            ..color = (i == 2 || i == 4)
                ? const Color(0xFFE2E8F0)
                : const Color(0xFF94A3B8)
            ..strokeWidth = 0.95,
        );
      }

      // Spreader bar (titanium trim) + twin orange bridle straps
      final spreader = RRect.fromRectAndRadius(
        Rect.fromCenter(
          center: Offset(capCx, spreaderY),
          width: 22,
          height: 4.2,
        ),
        const Radius.circular(2),
      );
      canvas.drawRRect(spreader, Paint()..color = const Color(0xFF1E293B));
      canvas.drawRRect(
        spreader,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 0.9
          ..color = const Color(0xFF94A3B8),
      );
      final bridlePaint = Paint()
        ..color = pal.orange
        ..strokeWidth = 1.7;
      canvas.drawLine(
        Offset(capCx - 5.5, spreaderY + 2),
        Offset(capCx - 4.5, noseY),
        bridlePaint,
      );
      canvas.drawLine(
        Offset(capCx + 5.5, spreaderY + 2),
        Offset(capCx + 4.5, noseY),
        bridlePaint,
      );
    }

    // Conical-Ogive Reentry Capsule — 7-band metallic silver finish matching ORBITAL-9!
    final collar = RRect.fromRectAndRadius(
      Rect.fromCenter(center: Offset(capCx, noseY + 2), width: 16, height: 5.5),
      const Radius.circular(2),
    );
    canvas.drawRRect(collar, Paint()..color = const Color(0xFF141E2E));
    canvas.drawRRect(
      collar,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.85
        ..color = const Color(0xFF94A3B8),
    );
    canvas.drawCircle(
      Offset(capCx, noseY + 2),
      1.5,
      Paint()..color = pal.success,
    );

    const hwTop = 15.0;
    const hwMid = 28.0;
    const hwBot = 34.0;
    final yMid = hullTop + 25.0;
    for (final (f0, f1, col) in const [
      (-1.00, -0.77, Color(0xFF708098)),
      (-0.77, -0.48, Color(0xFFB8C6D6)),
      (-0.48, -0.13, Color(0xFFF1F5F9)),
      (-0.13, 0.18, Color(0xFFFFFFFF)),
      (0.18, 0.50, Color(0xFFD6E0EC)),
      (0.50, 0.78, Color(0xFF94A3B8)),
      (0.78, 1.00, Color(0xFF54647C)),
    ]) {
      final bandPaint = Paint()..color = col;
      canvas.drawPath(
        Path()
          ..moveTo(capCx + f0 * hwTop, hullTop)
          ..lineTo(capCx + f1 * hwTop, hullTop)
          ..lineTo(capCx + f1 * hwMid, yMid)
          ..lineTo(capCx + f0 * hwMid, yMid)
          ..close(),
        bandPaint,
      );
      canvas.drawPath(
        Path()
          ..moveTo(capCx + f0 * hwMid, yMid)
          ..lineTo(capCx + f1 * hwMid, yMid)
          ..lineTo(capCx + f1 * hwBot, hullBot)
          ..lineTo(capCx + f0 * hwBot, hullBot)
          ..close(),
        bandPaint,
      );
    }
    final hull = Path()
      ..moveTo(capCx - hwTop, hullTop)
      ..lineTo(capCx + hwTop, hullTop)
      ..lineTo(capCx + hwMid, yMid)
      ..lineTo(capCx + hwBot, hullBot)
      ..lineTo(capCx - hwBot, hullBot)
      ..lineTo(capCx - hwMid, yMid)
      ..close();
    canvas.drawPath(
      hull,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.95
        ..color = const Color(0xFF334155),
    );
    // Upper carbon trim line matching ORBITAL-9 interstage band
    canvas.drawLine(
      Offset(capCx - hwTop + 1, hullTop + 3.5),
      Offset(capCx + hwTop - 1, hullTop + 3.5),
      Paint()
        ..color = const Color(0xFF141E2E)
        ..strokeWidth = 2.0,
    );

    // Seam ribs + Draco RCS shoulder pods (carbon graphite with subtle titanium rim)
    for (final sign in [-1.0, 1.0]) {
      canvas.drawLine(
        Offset(capCx + sign * 10, hullTop + 1),
        Offset(capCx + sign * 19, hullBot - 1),
        Paint()
          ..color = const Color(0xFF1E293B).withValues(alpha: 0.37)
          ..strokeWidth = 0.75,
      );
      final pod = Path()
        ..moveTo(capCx + sign * 24, hullTop + 17)
        ..lineTo(capCx + sign * 32, hullTop + 22)
        ..lineTo(capCx + sign * 29, hullTop + 31)
        ..lineTo(capCx + sign * 22, hullTop + 27)
        ..close();
      canvas.drawPath(pod, Paint()..color = const Color(0xFF182234));
      canvas.drawPath(
        pod,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = 0.75
          ..color = const Color(0xFF64748B),
      );
    }

    // Central avionics viewport (dark recessed glass + gunmetal bezel)
    final vp = RRect.fromRectAndRadius(
      Rect.fromCenter(
        center: Offset(capCx, hullTop + 17),
        width: 25,
        height: 10,
      ),
      const Radius.circular(3),
    );
    canvas.drawRRect(vp, Paint()..color = const Color(0xFF0B131E));
    canvas.drawRRect(
      vp,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 0.85
        ..color = const Color(0xFF64748B),
    );
    canvas.drawCircle(
      Offset(capCx - 6, vp.center.dy),
      1.6,
      Paint()..color = pal.success,
    );
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromCenter(
          center: Offset(capCx + 3.5, vp.center.dy),
          width: 10,
          height: 2.8,
        ),
        const Radius.circular(1),
      ),
      Paint()..color = const Color(0xFF94A3B8),
    );
    _drawCenteredText(
      canvas,
      'ORBITAL-RX',
      Offset(capCx, hullBot - 10),
      const TextStyle(
        fontFamily: 'JetBrainsMono',
        fontSize: 5.5,
        fontWeight: FontWeight.w700,
        color: Color(0xFF1E293B),
      ),
    );

    // PICA-X heatshield
    final shield = Path()
      ..moveTo(capCx - 37, hullBot)
      ..lineTo(capCx + 37, hullBot)
      ..lineTo(capCx + 29, hullBot + 9)
      ..lineTo(capCx, hullBot + 14)
      ..lineTo(capCx - 29, hullBot + 9)
      ..close();
    canvas.drawPath(shield, Paint()..color = const Color(0xFF0F172A));
    canvas.drawPath(
      shield,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.3
        ..color = pal.orange,
    );

    // Fading plasma bow shockwave arc — ONLY during early reentry!
    if (plasmaAlpha > 0.06) {
      for (var seg = 0; seg < 8; seg++) {
        final x0 = capCx - 40 + seg * 10;
        final x1 = x0 + 10;
        double arcY(double x) {
          final n = (x - capCx) / 40.0;
          return hullBot + 21 - n * n * 12;
        }

        canvas.drawLine(
          Offset(x0, arcY(x0)),
          Offset(x1, arcY(x1)),
          Paint()
            ..color =
                (seg >= 3 && seg <= 4 ? const Color(0xFFFDE047) : pal.orange)
                    .withValues(alpha: plasmaAlpha)
            ..strokeWidth = 2.6,
        );
      }
    }

    // Connected Mini-Planet Orb + Cylindrical Recovery Pod cleanly BELOW ocean ripples (zero overlap!)
    final pillAccent = reconnecting
        ? pal.amber
        : (offline ? pal.error : (armed ? pal.success : pal.muted));
    final homeCall = orbitalPlanetCallsign('LUNA-1', isHostEarth: false);
    final pillText = reconnecting ? 'SYNC…' : (offline ? 'OFFLINE' : homeCall);
    _drawPlanetCylinderBadge(
      canvas,
      Offset(cx, size.height - 17.0),
      pillText,
      orbitalPlanetKind(homeCall),
      pillAccent,
      linked: armed && !offline && !reconnecting,
    );
  }

  void _drawPlanetCylinderBadge(
    Canvas canvas,
    Offset center,
    String label,
    OrbitalPlanetKind kind,
    Color accent, {
    required bool linked,
  }) {
    const podW = 86.0;
    const podH = 20.0;
    const orbR = 9.0;
    final totalLeft = center.dx - podW * 0.5;
    final orbCenter = Offset(totalLeft + orbR + 1.0, center.dy);
    final cylRect = RRect.fromRectAndRadius(
      Rect.fromLTRB(
        orbCenter.dx + 2.0,
        center.dy - podH * 0.5 + 1.0,
        totalLeft + podW,
        center.dy + podH * 0.5 - 1.0,
      ),
      const Radius.circular(9),
    );
    canvas.drawRRect(cylRect, Paint()..color = const Color(0xFF0C131F));
    canvas.drawRRect(
      cylRect,
      Paint()
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.0
        ..color = const Color(0xFF94A3B8).withValues(alpha: 0.62),
    );
    // Subtle metallic top specular ridge
    canvas.drawLine(
      Offset(cylRect.left + 10.0, cylRect.top + 2.2),
      Offset(cylRect.right - 10.0, cylRect.top + 2.2),
      Paint()
        ..color = const Color(0xFFF1F5F9).withValues(alpha: 0.28)
        ..strokeWidth = 0.7,
    );
    _drawPlanetOrb(canvas, orbCenter, orbR, kind, accent, linked);
    final txtCx = (orbCenter.dx + orbR + cylRect.right - 8.0) * 0.5;
    _drawCenteredText(
      canvas,
      label,
      Offset(txtCx, center.dy + 0.3),
      const TextStyle(
        fontFamily: 'JetBrainsMono',
        fontSize: 7.2,
        fontWeight: FontWeight.w800,
        letterSpacing: 0.35,
        color: Color(0xFFF4F6FA),
      ),
    );
    canvas.drawCircle(
      Offset(cylRect.right - 6.8, center.dy),
      2.1,
      Paint()..color = accent,
    );
  }

  Offset _quad(Offset p0, Offset p1, Offset p2, double t) {
    final u = 1.0 - t;
    return Offset(
      u * u * p0.dx + 2 * u * t * p1.dx + t * t * p2.dx,
      u * u * p0.dy + 2 * u * t * p1.dy + t * t * p2.dy,
    );
  }

  @override
  bool shouldRepaint(covariant _ParachuteBayPainter oldDelegate) =>
      oldDelegate.peerLabel != peerLabel ||
      oldDelegate.armed != armed ||
      oldDelegate.offline != offline ||
      oldDelegate.reconnecting != reconnecting ||
      oldDelegate.active != active ||
      oldDelegate.hasPayload != hasPayload ||
      oldDelegate.progress != progress ||
      oldDelegate.tick != tick;
}

void _drawCenteredText(
  Canvas canvas,
  String text,
  Offset center,
  TextStyle style,
) {
  final tp = TextPainter(
    text: TextSpan(text: text, style: style),
    textDirection: TextDirection.ltr,
  )..layout();
  tp.paint(canvas, Offset(center.dx - tp.width / 2, center.dy - tp.height / 2));
}

void _drawLeftText(
  Canvas canvas,
  String text,
  Offset leftCenter,
  TextStyle style,
) {
  final tp = TextPainter(
    text: TextSpan(text: text, style: style),
    textDirection: TextDirection.ltr,
  )..layout();
  tp.paint(canvas, Offset(leftCenter.dx, leftCenter.dy - tp.height / 2));
}

double _easeInOutCubic(double t) {
  final x = t.clamp(0.0, 1.0);
  if (x < 0.5) return 4.0 * x * x * x;
  return 1.0 - math.pow(-2.0 * x + 2.0, 3).toDouble() * 0.5;
}

double _easeOutCubic(double t) {
  final x = t.clamp(0.0, 1.0);
  return 1.0 - math.pow(1.0 - x, 3).toDouble();
}

bool _sameColors(List<Color> a, List<Color> b) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

/// Paints a shaded miniature planet/moon orb with surface features, terminator, halo, and tilted ring.
void _drawPlanetOrb(
  Canvas canvas,
  Offset center,
  double radius,
  OrbitalPlanetKind kind,
  Color ringCol,
  bool linked,
) {
  canvas.drawCircle(
    center,
    radius + 5.0,
    Paint()..color = ringCol.withValues(alpha: linked ? 0.11 : 0.06),
  );
  const ringTilt = -0.26;
  final ringRx = radius * 1.48;
  final ringRy = radius * 0.42;
  final backPath = Path();
  for (var k = 0; k <= 16; k++) {
    final a = math.pi + (k / 16.0) * math.pi;
    final lx = math.cos(a) * ringRx;
    final ly = math.sin(a) * ringRy;
    final pt = Offset(
      center.dx + lx * math.cos(ringTilt) - ly * math.sin(ringTilt),
      center.dy + lx * math.sin(ringTilt) + ly * math.cos(ringTilt),
    );
    if (k == 0) {
      backPath.moveTo(pt.dx, pt.dy);
    } else {
      backPath.lineTo(pt.dx, pt.dy);
    }
  }
  canvas.drawPath(
    backPath,
    Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.85
      ..color = ringCol.withValues(alpha: 0.42),
  );

  final (base, lit, detail, detail2) = switch (kind) {
    OrbitalPlanetKind.earth => (
      const Color(0xFF0C3E76),
      const Color(0xFF1C86C6),
      const Color(0xFF22A86C),
      const Color(0x82F1F5F9),
    ),
    OrbitalPlanetKind.moon => (
      const Color(0xFF475569),
      const Color(0xFFB0BED0),
      const Color(0xFF334155),
      const Color(0x5FE2E8F0),
    ),
    OrbitalPlanetKind.mars => (
      const Color(0xFF8A381E),
      const Color(0xFFD6683A),
      const Color(0xFF662414),
      const Color(0x78F1F5F9),
    ),
    OrbitalPlanetKind.europa => (
      const Color(0xFF305C7E),
      const Color(0xFF94D4EC),
      const Color(0xFFBA8862),
      const Color(0x78E0F5FF),
    ),
    OrbitalPlanetKind.titan => (
      const Color(0xFF8E5C1C),
      const Color(0xFFE2AE48),
      const Color(0xFF704214),
      const Color(0x6EFEF3C7),
    ),
  };
  canvas.drawCircle(center, radius, Paint()..color = base);
  canvas.drawCircle(
    Offset(center.dx - radius * 0.22, center.dy - radius * 0.20),
    radius * 0.72,
    Paint()..color = lit,
  );
  switch (kind) {
    case OrbitalPlanetKind.earth:
      canvas.drawCircle(
        Offset(center.dx - radius * 0.28, center.dy - radius * 0.14),
        radius * 0.28,
        Paint()..color = detail,
      );
      canvas.drawCircle(
        Offset(center.dx + radius * 0.18, center.dy - radius * 0.28),
        radius * 0.22,
        Paint()..color = detail,
      );
      canvas.drawLine(
        Offset(center.dx - radius * 0.52, center.dy - radius * 0.05),
        Offset(center.dx + radius * 0.36, center.dy - radius * 0.26),
        Paint()
          ..color = detail2
          ..strokeWidth = radius * 0.13
          ..strokeCap = StrokeCap.round,
      );
    case OrbitalPlanetKind.moon:
      canvas.drawCircle(
        Offset(center.dx - radius * 0.30, center.dy - radius * 0.12),
        radius * 0.18,
        Paint()..color = detail,
      );
      canvas.drawCircle(
        Offset(center.dx + radius * 0.20, center.dy - radius * 0.26),
        radius * 0.14,
        Paint()..color = detail,
      );
      canvas.drawCircle(
        Offset(center.dx + radius * 0.04, center.dy + radius * 0.26),
        radius * 0.12,
        Paint()..color = detail,
      );
    default:
      canvas.drawLine(
        Offset(center.dx - radius * 0.58, center.dy - radius * 0.16),
        Offset(center.dx + radius * 0.52, center.dy - radius * 0.08),
        Paint()
          ..color = detail
          ..strokeWidth = radius * 0.16
          ..strokeCap = StrokeCap.round,
      );
      canvas.drawLine(
        Offset(center.dx - radius * 0.42, center.dy - radius * 0.46),
        Offset(center.dx + radius * 0.30, center.dy - radius * 0.44),
        Paint()
          ..color = detail2
          ..strokeWidth = radius * 0.12
          ..strokeCap = StrokeCap.round,
      );
  }
  canvas.drawCircle(
    center,
    radius,
    Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.0
      ..color = ringCol.withValues(alpha: 0.76),
  );
  final frontPath = Path();
  for (var k = 0; k <= 16; k++) {
    final a = (k / 16.0) * math.pi;
    final lx = math.cos(a) * ringRx;
    final ly = math.sin(a) * ringRy;
    final pt = Offset(
      center.dx + lx * math.cos(ringTilt) - ly * math.sin(ringTilt),
      center.dy + lx * math.sin(ringTilt) + ly * math.cos(ringTilt),
    );
    if (k == 0) {
      frontPath.moveTo(pt.dx, pt.dy);
    } else {
      frontPath.lineTo(pt.dx, pt.dy);
    }
  }
  canvas.drawPath(
    frontPath,
    Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 0.95
      ..color = ringCol.withValues(alpha: 0.66),
  );
}
