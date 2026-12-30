/// Tokens from the decided design direction.
library;

import 'package:material_ui/material_ui.dart';

const motionDuration = Duration(milliseconds: 160);
const motionCurve = Cubic(0.22, 1, 0.36, 1);

const sansFamily = 'Atkinson';
const monoFamily = 'AtkinsonMono';

class SandyColors extends ThemeExtension<SandyColors> {
  const SandyColors({
    required this.ground,
    required this.surface,
    required this.raised,
    required this.line,
    required this.ink,
    required this.ink2,
    required this.muted,
    required this.accent,
    required this.onAccent,
    required this.docket,
    required this.counter,
    required this.onCounter,
    required this.onCounter2,
    required this.attention,
    required this.attentionGround,
    required this.error,
  });

  final Color ground;
  final Color surface;
  final Color raised;
  final Color line;
  final Color ink;
  final Color ink2;
  final Color muted;
  final Color accent;
  final Color onAccent;
  final Color docket;

  /// The coloured band on the empty screen and its two text roles.
  final Color counter;
  final Color onCounter;
  final Color onCounter2;
  final Color attention;
  final Color attentionGround;
  final Color error;

  static const light = SandyColors(
    ground: Color(0xFFEFF2EE),
    surface: Color(0xFFFBFCFA),
    raised: Color(0xFFFFFFFF),
    line: Color.fromRGBO(20, 36, 31, .10),
    ink: Color(0xFF14241F),
    ink2: Color(0xFF4A5B54),
    muted: Color(0xFF5C6B64),
    accent: Color(0xFF0E5A4A),
    onAccent: Color(0xFFFFFFFF),
    docket: Color(0xFFE3ECE4),
    counter: Color(0xFF0E5A4A),
    onCounter: Color(0xFFFFFFFF),
    onCounter2: Color(0xFFC9DED5),
    attention: Color(0xFF8A5200),
    attentionGround: Color(0xFFF8ECD6),
    error: Color(0xFF9C2F27),
  );

  static const dark = SandyColors(
    ground: Color(0xFF101714),
    surface: Color(0xFF17201C),
    raised: Color(0xFF1F2A25),
    line: Color.fromRGBO(233, 242, 236, .10),
    ink: Color(0xFFE9F2EC),
    ink2: Color(0xFFB3C2BA),
    muted: Color(0xFF8D9C94),
    accent: Color(0xFF7FCBB2),
    onAccent: Color(0xFF0B2019),
    docket: Color(0xFF22332B),
    counter: Color(0xFF12392F),
    onCounter: Color(0xFFE9F2EC),
    onCounter2: Color(0xFFA9C4B8),
    attention: Color(0xFFE8B565),
    // The direction names no dark attention ground; this keeps the same hue.
    attentionGround: Color(0xFF33291A),
    error: Color(0xFFF09A8F),
  );

  static SandyColors of(BuildContext context) =>
      Theme.of(context).extension<SandyColors>()!;

  @override
  SandyColors copyWith() => this;

  @override
  SandyColors lerp(SandyColors? other, double t) =>
      t < .5 ? this : other ?? this;
}

/// How far the letter size of the device is followed. Beyond it the screens
/// of a phone lose more than the words gain.
const largestText = 1.5;

ThemeData sandyTheme(Brightness brightness) {
  final c = brightness == Brightness.light
      ? SandyColors.light
      : SandyColors.dark;

  TextStyle style(double size, [FontWeight weight = FontWeight.w400]) =>
      TextStyle(
        fontFamily: sansFamily,
        fontSize: size,
        fontWeight: weight,
        height: 1.4,
        letterSpacing: 0,
        color: c.ink,
        fontFeatures: const [FontFeature.tabularFigures()],
      );

  // Keyboard focus is a solid ring on every button.
  WidgetStateProperty<BorderSide?> ring(Color color) =>
      WidgetStateProperty.resolveWith(
        (states) => states.contains(WidgetState.focused)
            ? BorderSide(color: color, width: 2)
            : null,
      );
  const shape = WidgetStatePropertyAll<OutlinedBorder>(
    RoundedRectangleBorder(borderRadius: BorderRadius.all(Radius.circular(10))),
  );

  return ThemeData(
    brightness: brightness,
    // The same comfortable targets with a mouse as with a finger.
    visualDensity: VisualDensity.standard,
    fontFamily: sansFamily,
    scaffoldBackgroundColor: c.ground,
    extensions: [c],
    colorScheme:
        ColorScheme.fromSeed(
          seedColor: c.accent,
          brightness: brightness,
        ).copyWith(
          primary: c.accent,
          onPrimary: c.onAccent,
          surface: c.surface,
          onSurface: c.ink,
          onSurfaceVariant: c.ink2,
          outline: c.line,
          error: c.error,
        ),
    textTheme: TextTheme(
      bodySmall: style(13),
      bodyMedium: style(15),
      bodyLarge: style(15),
      titleMedium: style(17, FontWeight.w600),
      titleLarge: style(22, FontWeight.w600),
      headlineSmall: style(28, FontWeight.w600),
      headlineMedium: style(34, FontWeight.w600).copyWith(height: 1.15),
      // Tight only at this size.
      displaySmall: style(
        48,
        FontWeight.w600,
      ).copyWith(height: 1.1, letterSpacing: -.96),
      labelLarge: style(15, FontWeight.w500),
    ),
    textSelectionTheme: TextSelectionThemeData(
      cursorColor: c.accent,
      selectionColor: c.accent.withValues(alpha: .24),
      selectionHandleColor: c.accent,
    ),
    iconButtonTheme: IconButtonThemeData(
      style: ButtonStyle(
        foregroundColor: WidgetStatePropertyAll(c.ink2),
        iconSize: const WidgetStatePropertyAll(20),
        shape: shape,
        side: ring(c.accent),
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: ButtonStyle(shape: shape, side: ring(c.accent)),
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: ButtonStyle(
        shape: shape,
        side: ring(c.ink),
        textStyle: WidgetStatePropertyAll(style(15, FontWeight.w600)),
      ),
    ),
    dialogTheme: DialogThemeData(
      backgroundColor: c.raised,
      shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(16)),
      titleTextStyle: style(22, FontWeight.w600).copyWith(color: c.ink),
    ),
    dividerTheme: DividerThemeData(color: c.line, space: 1, thickness: 1),
  );
}
