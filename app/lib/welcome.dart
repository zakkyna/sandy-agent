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
  final ValueChanged<String> onExample;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    // What works today, then kinds of work to come, so nobody takes Sandy for
    // a tool of one trade.
    final examples = [
      (_Sketch.menu, t.exampleMenu, true),
      (_Sketch.list, t.exampleExpenses, false),
      (_Sketch.pair, t.exampleCompare, false),
      (_Sketch.note, t.exampleInvite, false),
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
                          for (final (i, (sketch, request, works))
                              in examples.indexed)
                            Padding(
                              padding: const EdgeInsets.only(top: 12),
                              child: _Example(
                                key: Key('example-$i'),
                                sketch: sketch,
                                request: request,
                                onTap: works ? () => onExample(request) : null,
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

/// A request to try. The whole card is the button. One that cannot be done yet
/// says so and is not a button.
class _Example extends StatelessWidget {
  const _Example({
    super.key,
    required this.sketch,
    required this.request,
    required this.onTap,
  });
  final _Sketch sketch;
  final String request;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final words = Text(
      request,
      style: text.bodyLarge!.copyWith(fontWeight: FontWeight.w600),
    );
    final press = Container(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
      decoration: BoxDecoration(
        color: c.docket,
        borderRadius: BorderRadius.circular(8),
      ),
      child: Text(
        onTap == null ? t.soon : t.tryIt,
        style: text.labelLarge!.copyWith(
          color: onTap == null ? c.muted : c.accent,
        ),
      ),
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
    if (onTap == null) {
      return MergeSemantics(
        child: Material(
          color: c.raised,
          shape: shape,
          child: Padding(padding: padding, child: face),
        ),
      );
    }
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

  static const menu = _Sketch(_menu);
  static const list = _Sketch(_list);
  static const pair = _Sketch(_pair);
  static const note = _Sketch(_note);

  static void _menu(_Sheet s) {
    s.bar(.30, .18, .40, strong: true);
    for (final y in [.38, .52, .66, .80]) {
      s.bar(.14, y, .42);
      s.bar(.70, y, .16, strong: true);
    }
  }

  static void _list(_Sheet s) {
    s.bar(.14, .20, .52, strong: true);
    for (final y in [.38, .52, .66]) {
      s.bar(.14, y, .36);
      s.bar(.68, y, .18);
    }
    s.mark(.58, .84, .30);
    s.bar(.14, .84, .24, strong: true);
    s.bar(.62, .84, .24, strong: true);
  }

  static void _pair(_Sheet s) {
    s.mark(.55, .50, .36, height: .68);
    for (final x in [.13, .60]) {
      s.bar(x, .24, .16, strong: true);
      for (final y in [.44, .58, .72]) {
        s.bar(x, y, .27);
      }
    }
  }

  static void _note(_Sheet s) {
    s.bar(.14, .20, .44, strong: true);
    for (final (y, width) in [(.40, .72), (.54, .66), (.68, .72), (.82, .38)]) {
      s.bar(.14, y, width);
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
