import 'package:flutter/material.dart';

/// Design tokens matching the OrbitalDrop dark aerospace UI screens.
@immutable
class SendMePalette extends ThemeExtension<SendMePalette> {
  const SendMePalette({
    required this.bg,
    required this.surfaceLowest,
    required this.surfaceLow,
    required this.surfaceContainer,
    required this.primary,
    required this.onPrimary,
    required this.primaryContainer,
    required this.primaryTint,
    required this.secondaryContainer,
    required this.onSecondaryContainer,
    required this.success,
    required this.successContainer,
    required this.onSuccessContainer,
    required this.text,
    required this.muted,
    required this.border,
    required this.error,
    required this.errorContainer,
    required this.onErrorContainer,
    this.orange = const Color(0xFFFF5A1F),
    this.cyan = const Color(0xFF38BDF8),
    this.amber = const Color(0xFFF59E0B),
    this.purple = const Color(0xFFC084FC),
    this.bay = const Color(0xFF06090F),
    this.well = const Color(0xFF070B12),
    this.tile = const Color(0xFF121722),
    this.tileBorder = const Color(0xFF222B3B),
  });

  final Color bg;
  final Color surfaceLowest;
  final Color surfaceLow;
  final Color surfaceContainer;
  final Color primary;
  final Color onPrimary;
  final Color primaryContainer;
  final Color primaryTint;
  final Color secondaryContainer;
  final Color onSecondaryContainer;
  final Color success;
  final Color successContainer;
  final Color onSuccessContainer;
  final Color text;
  final Color muted;
  final Color border;
  final Color error;
  final Color errorContainer;
  final Color onErrorContainer;
  final Color orange;
  final Color cyan;
  final Color amber;
  final Color purple;
  final Color bay;
  final Color well;
  final Color tile;
  final Color tileBorder;

  static const orbital = SendMePalette(
    bg: Color(0xFF0B0E14),
    surfaceLowest: Color(0xFF070A0F),
    surfaceLow: Color(0xFF0D131F),
    surfaceContainer: Color(0xFF111A2B),
    primary: Color(0xFFFF5A1F),
    onPrimary: Color(0xFFFFFFFF),
    primaryContainer: Color(0xFF2A1812),
    primaryTint: Color(0x2638BDF8),
    secondaryContainer: Color(0xFF111A2B),
    onSecondaryContainer: Color(0xFF38BDF8),
    success: Color(0xFF22C55E),
    successContainer: Color(0x2622C55E),
    onSuccessContainer: Color(0xFF4ADE80),
    text: Color(0xFFF4F6FA),
    muted: Color(0xFF8A96AA),
    border: Color(0xFF1E2532),
    error: Color(0xFFF87171),
    errorContainer: Color(0xFF2D1418),
    onErrorContainer: Color(0xFFFECACA),
  );

  static const light = orbital;
  static const dark = orbital;

  static SendMePalette of(BuildContext context) =>
      Theme.of(context).extension<SendMePalette>() ?? orbital;

  @override
  SendMePalette copyWith({
    Color? bg,
    Color? surfaceLowest,
    Color? surfaceLow,
    Color? surfaceContainer,
    Color? primary,
    Color? onPrimary,
    Color? primaryContainer,
    Color? primaryTint,
    Color? secondaryContainer,
    Color? onSecondaryContainer,
    Color? success,
    Color? successContainer,
    Color? onSuccessContainer,
    Color? text,
    Color? muted,
    Color? border,
    Color? error,
    Color? errorContainer,
    Color? onErrorContainer,
  }) {
    return SendMePalette(
      bg: bg ?? this.bg,
      surfaceLowest: surfaceLowest ?? this.surfaceLowest,
      surfaceLow: surfaceLow ?? this.surfaceLow,
      surfaceContainer: surfaceContainer ?? this.surfaceContainer,
      primary: primary ?? this.primary,
      onPrimary: onPrimary ?? this.onPrimary,
      primaryContainer: primaryContainer ?? this.primaryContainer,
      primaryTint: primaryTint ?? this.primaryTint,
      secondaryContainer: secondaryContainer ?? this.secondaryContainer,
      onSecondaryContainer: onSecondaryContainer ?? this.onSecondaryContainer,
      success: success ?? this.success,
      successContainer: successContainer ?? this.successContainer,
      onSuccessContainer: onSuccessContainer ?? this.onSuccessContainer,
      text: text ?? this.text,
      muted: muted ?? this.muted,
      border: border ?? this.border,
      error: error ?? this.error,
      errorContainer: errorContainer ?? this.errorContainer,
      onErrorContainer: onErrorContainer ?? this.onErrorContainer,
    );
  }

  @override
  SendMePalette lerp(ThemeExtension<SendMePalette>? other, double t) {
    if (other is! SendMePalette) return this;
    return SendMePalette(
      bg: Color.lerp(bg, other.bg, t)!,
      surfaceLowest: Color.lerp(surfaceLowest, other.surfaceLowest, t)!,
      surfaceLow: Color.lerp(surfaceLow, other.surfaceLow, t)!,
      surfaceContainer: Color.lerp(
        surfaceContainer,
        other.surfaceContainer,
        t,
      )!,
      primary: Color.lerp(primary, other.primary, t)!,
      onPrimary: Color.lerp(onPrimary, other.onPrimary, t)!,
      primaryContainer: Color.lerp(
        primaryContainer,
        other.primaryContainer,
        t,
      )!,
      primaryTint: Color.lerp(primaryTint, other.primaryTint, t)!,
      secondaryContainer: Color.lerp(
        secondaryContainer,
        other.secondaryContainer,
        t,
      )!,
      onSecondaryContainer: Color.lerp(
        onSecondaryContainer,
        other.onSecondaryContainer,
        t,
      )!,
      success: Color.lerp(success, other.success, t)!,
      successContainer: Color.lerp(
        successContainer,
        other.successContainer,
        t,
      )!,
      onSuccessContainer: Color.lerp(
        onSuccessContainer,
        other.onSuccessContainer,
        t,
      )!,
      text: Color.lerp(text, other.text, t)!,
      muted: Color.lerp(muted, other.muted, t)!,
      border: Color.lerp(border, other.border, t)!,
      error: Color.lerp(error, other.error, t)!,
      errorContainer: Color.lerp(errorContainer, other.errorContainer, t)!,
      onErrorContainer: Color.lerp(
        onErrorContainer,
        other.onErrorContainer,
        t,
      )!,
    );
  }
}

ThemeData buildSendMeTheme({bool dark = true}) {
  final pal = SendMePalette.orbital;
  final scheme = ColorScheme.dark(
    primary: pal.orange,
    onPrimary: Colors.white,
    primaryContainer: pal.primaryContainer,
    onPrimaryContainer: pal.text,
    secondary: pal.cyan,
    onSecondary: const Color(0xFF05070B),
    secondaryContainer: pal.secondaryContainer,
    onSecondaryContainer: pal.cyan,
    surface: pal.bg,
    onSurface: pal.text,
    onSurfaceVariant: pal.muted,
    outline: pal.border,
    error: pal.error,
    errorContainer: pal.errorContainer,
    onErrorContainer: pal.onErrorContainer,
  );

  return ThemeData(
    useMaterial3: true,
    brightness: Brightness.dark,
    fontFamily: 'SpaceGrotesk',
    colorScheme: scheme,
    scaffoldBackgroundColor: const Color(0xFF05070B),
    extensions: const [SendMePalette.orbital],
    appBarTheme: AppBarTheme(
      backgroundColor: pal.surfaceLowest,
      foregroundColor: pal.text,
      elevation: 0,
      scrolledUnderElevation: 0,
      surfaceTintColor: Colors.transparent,
    ),
    cardTheme: CardThemeData(
      color: pal.surfaceLow,
      elevation: 0,
      margin: EdgeInsets.zero,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(18),
        side: BorderSide(color: pal.border),
      ),
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: pal.well,
      contentPadding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
      border: OutlineInputBorder(
        borderRadius: BorderRadius.circular(12),
        borderSide: BorderSide(color: pal.border),
      ),
      enabledBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(12),
        borderSide: BorderSide(color: pal.border),
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(12),
        borderSide: BorderSide(color: pal.cyan, width: 1.4),
      ),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(
        backgroundColor: pal.orange,
        foregroundColor: Colors.white,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(14)),
      ),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        foregroundColor: pal.text,
        side: BorderSide(color: pal.tileBorder),
        backgroundColor: pal.tile,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
      ),
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: const Color(0xFF090C12),
      indicatorColor: pal.surfaceContainer,
      labelTextStyle: WidgetStateProperty.resolveWith((states) {
        final selected = states.contains(WidgetState.selected);
        return TextStyle(
          fontSize: 10.5,
          fontFamily: 'JetBrainsMono',
          fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
          color: selected ? pal.text : pal.muted,
        );
      }),
    ),
    snackBarTheme: SnackBarThemeData(
      backgroundColor: pal.surfaceContainer,
      contentTextStyle: TextStyle(color: pal.text),
      behavior: SnackBarBehavior.floating,
    ),
    dividerTheme: DividerThemeData(color: pal.border, thickness: 1, space: 1),
    scrollbarTheme: const ScrollbarThemeData(
      thickness: WidgetStatePropertyAll(0),
      thumbVisibility: WidgetStatePropertyAll(false),
      trackVisibility: WidgetStatePropertyAll(false),
      trackColor: WidgetStatePropertyAll(Colors.transparent),
      trackBorderColor: WidgetStatePropertyAll(Colors.transparent),
      thumbColor: WidgetStatePropertyAll(Colors.transparent),
    ),
    switchTheme: SwitchThemeData(
      thumbColor: WidgetStateProperty.resolveWith((states) {
        if (states.contains(WidgetState.selected)) return pal.success;
        return pal.muted;
      }),
      trackColor: WidgetStateProperty.resolveWith((states) {
        if (states.contains(WidgetState.selected)) {
          return pal.success.withValues(alpha: 0.22);
        }
        return pal.well;
      }),
      trackOutlineColor: WidgetStateProperty.resolveWith((states) {
        if (states.contains(WidgetState.selected)) return pal.success;
        return pal.tileBorder;
      }),
      trackOutlineWidth: WidgetStateProperty.all(1.1),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(
        foregroundColor: pal.cyan,
        minimumSize: const Size(44, 44),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8)),
      ),
    ),
    bottomSheetTheme: BottomSheetThemeData(
      backgroundColor: pal.surfaceLow,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: const BorderRadius.vertical(top: Radius.circular(20)),
        side: BorderSide(color: pal.cyan.withValues(alpha: 0.24)),
      ),
    ),
    dialogTheme: DialogThemeData(
      backgroundColor: pal.surfaceLow,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(18),
        side: BorderSide(color: pal.cyan.withValues(alpha: 0.28)),
      ),
    ),
  );
}
