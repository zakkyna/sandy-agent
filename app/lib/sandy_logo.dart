/// The launcher has a separate, static head. Only the visor of the complete
/// in-app portrait moves. Coordinates are on the original 1254 px artwork.
library;

import 'dart:async';
import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'draft.dart' show LogoSettings;
import 'theme.dart';

enum _Face { blink, listening, thinking, smile, scroll }

class SandyLogo extends StatefulWidget {
  const SandyLogo({
    super.key,
    required this.size,
    required this.settings,
    this.listening = false,
    this.looking = false,
    this.working,
    this.finished,
  });

  final double size;
  final LogoSettings settings;
  final bool listening;

  /// Shows the finished clip of the eyes, over and over: they blink, look
  /// aside, listen, think and smile.
  final bool looking;

  /// Only a transition for the same message merits a smile.
  final String? working, finished;

  @override
  State<SandyLogo> createState() => _SandyLogoState();
}

class _SandyLogoState extends State<SandyLogo>
    with SingleTickerProviderStateMixin {
  late final _clock = AnimationController(vsync: this)
    ..addStatusListener(_pauseAfter);
  Timer? _pause;
  bool _enabled = false;
  _Face _face = _Face.blink;
  TextPainter? _words;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final enabled =
        TickerMode.valuesOf(context).enabled &&
        !MediaQuery.disableAnimationsOf(context);
    if (enabled == _enabled) return;
    _enabled = enabled;
    _start();
  }

  @override
  void didUpdateWidget(SandyLogo oldWidget) {
    super.didUpdateWidget(oldWidget);
    final old = oldWidget.settings;
    final next = widget.settings;
    if (old.motion != next.motion ||
        old.speed != next.speed ||
        old.message != next.message ||
        oldWidget.listening != widget.listening ||
        oldWidget.working != widget.working) {
      _start(
        blinkNow: old.speed != next.speed || !old.motion,
        smile:
            oldWidget.working != null && oldWidget.working == widget.finished,
      );
    }
  }

  void _start({bool smile = false, bool blinkNow = false}) {
    _pause?.cancel();
    _clock.reset();
    _words?.dispose();
    _words = null;
    final settings = widget.settings;
    if (!_enabled || !settings.motion || widget.looking) return;
    _face = switch (widget) {
      SandyLogo(listening: true) => _Face.listening,
      SandyLogo(working: String()) => _Face.thinking,
      _ when smile => _Face.smile,
      _ when settings.message.isNotEmpty => _Face.scroll,
      _ => _Face.blink,
    };
    if (_face == _Face.scroll) {
      _words = TextPainter(
        text: TextSpan(
          text: settings.message,
          style: const TextStyle(
            fontFamily: sansFamily,
            fontWeight: FontWeight.w600,
            fontSize: 180,
            height: 1,
            color: _Visor.led,
          ),
        ),
        maxLines: 1,
        textDirection: Directionality.of(context),
      )..layout();
    }
    final millis = switch (_face) {
      _Face.blink => 240,
      _Face.listening => 1440,
      _Face.thinking => 1800,
      _Face.smile => 1200,
      _Face.scroll => 1200 + (_words!.width * 3).round(),
    };
    _clock.duration = Duration(milliseconds: (millis / settings.speed).round());
    if (_face == _Face.blink && !blinkNow) {
      _rest();
    } else {
      _clock.forward();
    }
  }

  void _pauseAfter(AnimationStatus status) {
    if (status != AnimationStatus.completed) return;
    if (_face == _Face.smile) {
      setState(_start);
    } else {
      _rest();
    }
  }

  // Avoid painting frames between blinks. A change of task cancels the pause.
  void _rest() {
    final ms = _face == _Face.blink ? 4200 : 360;
    _pause = Timer(
      Duration(milliseconds: (ms / widget.settings.speed).round()),
      () {
        _clock.forward(from: 0);
      },
    );
  }

  @override
  void dispose() {
    _pause?.cancel();
    _words?.dispose();
    _clock.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => SizedBox.square(
    dimension: widget.size,
    child: ClipRRect(
      borderRadius: BorderRadius.circular(widget.size * .22),
      child: DecoratedBox(
        decoration: const BoxDecoration(
          image: DecorationImage(
            image: AssetImage('assets/sandy.png'),
            fit: BoxFit.cover,
          ),
        ),
        child: !_enabled || !widget.settings.motion
            ? null
            : RepaintBoundary(
                child: widget.looking
                    ? const Image(
                        image: AssetImage('assets/sandy-moves.webp'),
                        fit: BoxFit.cover,
                        excludeFromSemantics: true,
                      )
                    : CustomPaint(painter: _Visor(_face, _clock, _words)),
              ),
      ),
    ),
  );
}

class _Visor extends CustomPainter {
  _Visor(this.face, this.clock, this.words) : super(repaint: clock);
  final _Face face;
  final Animation<double> clock;
  final TextPainter? words;
  static const led = Color(0xFF8BFBC8);
  static const screen = Rect.fromLTRB(244, 476, 1009, 755);

  @override
  void paint(Canvas canvas, Size size) {
    canvas.save();
    canvas.scale(size.width / 1254);
    final mask = RRect.fromRectAndRadius(screen, const Radius.circular(140));
    canvas.clipRRect(mask);
    canvas.drawColor(const Color(0xFF02522C), BlendMode.srcOver);
    final t = clock.value;
    final path = Path();
    void bar(double x, double height) {
      path.addRRect(
        RRect.fromRectAndRadius(
          Rect.fromCenter(
            center: Offset(x, screen.center.dy),
            width: 67,
            height: height,
          ),
          const Radius.circular(34),
        ),
      );
    }

    switch (face) {
      case _Face.blink:
        final height = 182 - 156 * math.pow(math.sin(math.pi * t), 2);
        bar(467, height.toDouble());
        bar(787, height.toDouble());
      case _Face.thinking:
      case _Face.listening:
        final listening = face == _Face.listening;
        final count = listening ? 5 : 3;
        for (var i = 0; i < count; i++) {
          final wave = math.sin(
            math.pi * (t * (listening ? 3 : 1) - i / count),
          );
          bar(
            screen.center.dx + (i - count ~/ 2) * (listening ? 112 : 158),
            67 + (listening ? 128 : 54) * wave * wave,
          );
        }
      case _Face.smile:
        for (final x in [467.0, 787.0]) {
          path.moveTo(x - 82, 649);
          path.quadraticBezierTo(x, 495, x + 82, 649);
        }
      case _Face.scroll:
        final line = words!;
        final start = screen.center.dx - math.min(300, line.width / 2);
        // End exactly where the next copy starts, even for one character.
        final travel = math.max(screen.width, line.width + 170);
        final offset = start - travel * t;
        final y = screen.center.dy - line.height / 2;
        line.paint(canvas, Offset(offset, y));
        line.paint(canvas, Offset(offset + travel, y));
    }
    if (face != _Face.scroll) {
      final paint = Paint()..color = led;
      if (face == _Face.smile) {
        paint
          ..style = PaintingStyle.stroke
          ..strokeWidth = 56
          ..strokeCap = StrokeCap.round;
      }
      canvas.drawPath(
        path,
        paint
          ..color = const Color(0x9900FB95)
          ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 26),
      );
      canvas.drawPath(
        path,
        paint
          ..color = led
          ..maskFilter = null,
      );
    }
    canvas.restore();
  }

  @override
  bool shouldRepaint(_Visor old) => face != old.face || words != old.words;
}
