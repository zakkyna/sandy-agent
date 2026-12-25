/// The empty screen: a few things to try, each one press away.
library;

import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'theme.dart';

/// Fills what is left below the composer. Its colour reaches [overlap] above
/// its own top, so the composer lies across the edge of the counter.
class Counter extends StatelessWidget {
  const Counter({
    super.key,
    required this.inset,
    required this.insetEnd,
    required this.overlap,
    required this.writing,
    required this.onExample,
  });
  final double inset;
  final double insetEnd;
  final double overlap;

  /// Once something is written, the examples step aside.
  final bool writing;

  /// The words of an example, and whether it needs a file.
  final void Function(String request, bool files) onExample;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    // Three different abilities, each with what comes out of it.
    final examples = [
      (_Sketch.letter, t.exampleWrite, t.exampleWriteGives, false),
      (_Sketch.sheet, t.exampleSheet, t.exampleSheetGives, true),
      (_Sketch.photos, t.examplePhotos, t.examplePhotosGives, true),
    ];
    return Stack(
      clipBehavior: Clip.none,
      children: [
        Positioned(
          left: 0,
          right: 0,
          top: -overlap,
          bottom: 0,
          child: ColoredBox(color: c.counter),
        ),
        Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            // Said on the first screen, also while something is being written.
            // Once files follow the composer, the band starts further down.
            if (overlap > 0)
              Padding(
                padding: EdgeInsets.fromLTRB(inset, 12, insetEnd, 0),
                child: Text(
                  t.earlyNote,
                  style: text.bodySmall!.copyWith(color: c.onCounter2),
                ),
              ),
            IgnorePointer(
              ignoring: writing,
              child: ExcludeFocus(
                excluding: writing,
                child: ExcludeSemantics(
                  excluding: writing,
                  child: AnimatedOpacity(
                    opacity: writing ? 0 : 1,
                    duration: MediaQuery.disableAnimationsOf(context)
                        ? Duration.zero
                        : motionDuration,
                    curve: motionCurve,
                    child: Padding(
                      padding: EdgeInsets.fromLTRB(inset, 16, insetEnd, 28),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          Text(
                            t.examplesLabel,
                            style: text.bodyLarge!.copyWith(color: c.onCounter),
                          ),
                          for (final (i, (sketch, request, gives, files))
                              in examples.indexed)
                            Padding(
                              padding: const EdgeInsets.only(top: 12),
                              child: _Example(
                                key: Key('example-$i'),
                                sketch: sketch,
                                request: request,
                                gives: gives,
                                onTap: () => onExample(request, files),
                              ),
                            ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
      ],
    );
  }
}

/// A request to try. The whole card is the button.
class _Example extends StatelessWidget {
  const _Example({
    super.key,
    required this.sketch,
    required this.request,
    required this.gives,
    required this.onTap,
  });
  final _Sketch sketch;
  final String request, gives;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final words = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          request,
          style: text.bodyLarge!.copyWith(fontWeight: FontWeight.w600),
        ),
        const SizedBox(height: 2),
        Text(gives, style: text.bodySmall!.copyWith(color: c.muted)),
      ],
    );
    final press = Container(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
      decoration: BoxDecoration(
        color: c.docket,
        borderRadius: BorderRadius.circular(8),
      ),
      child: Text(t.tryIt, style: text.labelLarge!.copyWith(color: c.accent)),
    );
    // Large text on a small screen needs the whole width for the words.
    final roomy =
        MediaQuery.sizeOf(context).width >=
        MediaQuery.textScalerOf(context).scale(320);
    final face = roomy
        ? Row(
            children: [
              CustomPaint(size: const Size(40, 50), painter: sketch),
              const SizedBox(width: 16),
              Expanded(child: words),
              const SizedBox(width: 12),
              press,
            ],
          )
        : Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [words, const SizedBox(height: 8), press],
          );
    const padding = EdgeInsets.fromLTRB(16, 12, 12, 12);
    final shape = RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(14),
    );
    // A button, so the card says so and takes keyboard focus.
    return TextButton(
      style:
          TextButton.styleFrom(
            backgroundColor: c.raised,
            padding: padding,
            alignment: AlignmentDirectional.centerStart,
            shape: shape,
          ).copyWith(
            // The ring lies on the counter, so it takes the counter's ink.
            side: WidgetStateProperty.resolveWith(
              (states) => states.contains(WidgetState.focused)
                  ? BorderSide(
                      color: c.onCounter,
                      width: 2,
                      strokeAlign: BorderSide.strokeAlignOutside,
                    )
                  : BorderSide.none,
            ),
          ),
      onPressed: onTap,
      child: face,
    );
  }
}

/// A small sheet that hints at what comes back. It shows no words or figures,
/// so nobody takes it for a document of their own.
class _Sketch extends CustomPainter {
  const _Sketch(this._draw);
  final void Function(_Sheet sheet) _draw;

  static const letter = _Sketch(_letter);
  static const sheet = _Sketch(_table);
  static const photos = _Sketch(_photos);

  static void _letter(_Sheet s) {
    s.bar(.14, .20, .34, strong: true);
    for (final y in [.40, .50, .60, .70]) {
      s.bar(.14, y, .72);
    }
    s.bar(.14, .84, .30);
  }

  static void _table(_Sheet s) {
    s.bar(.14, .20, .52, strong: true);
    for (final y in [.38, .52, .66]) {
      s.bar(.14, y, .36);
      s.bar(.68, y, .18);
    }
    s.mark(.58, .84, .30);
    s.bar(.14, .84, .24, strong: true);
    s.bar(.62, .84, .24, strong: true);
  }

  static void _photos(_Sheet s) {
    for (final (x, y) in [(.12, .14), (.54, .14), (.12, .52), (.54, .52)]) {
      s.mark(x, y + .16, .34, height: .30);
    }
  }

  @override
  void paint(Canvas canvas, Size size) {
    final page = RRect.fromRectAndRadius(
      Offset.zero & size,
      const Radius.circular(3),
    );
    canvas
      ..drawRRect(
        page.shift(const Offset(0, 1.5)),
        Paint()
          ..color = const Color(0x33000000)
          ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 2),
      )
      ..drawRRect(page, Paint()..color = const Color(0xFFFFFFFF))
      ..drawRRect(
        page,
        Paint()
          ..style = PaintingStyle.stroke
          ..color = const Color(0xFFD5DCD7),
      );
    _draw(_Sheet(canvas, size));
  }

  @override
  bool shouldRepaint(_Sketch old) => old._draw != _draw;
}

/// Draws on a sheet in parts of its width and height.
class _Sheet {
  const _Sheet(this._canvas, this._size);
  final Canvas _canvas;
  final Size _size;

  void bar(double x, double y, double width, {bool strong = false}) =>
      _canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromLTWH(
            x * _size.width,
            y * _size.height - (strong ? 1.75 : 1.25),
            width * _size.width,
            strong ? 3.5 : 2.5,
          ),
          const Radius.circular(1),
        ),
        Paint()
          ..color = strong ? const Color(0xFF14241F) : const Color(0xFFA9B6AF),
      );

  void mark(double x, double y, double width, {double height = .16}) =>
      _canvas.drawRect(
        Rect.fromLTWH(
          x * _size.width,
          (y - height / 2) * _size.height,
          width * _size.width,
          height * _size.height,
        ),
        Paint()..color = const Color(0xFFFFE08A),
      );
}
