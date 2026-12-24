/// The empty screen: a counter with sheets that show what each request makes.
library;

import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'theme.dart';

const _sheetWidth = 224.0;
const _paperInk = Color(0xFF14241F);
const _paperMuted = Color(0xFF66756E);

/// Fills what is left below the composer. Its colour reaches [overlap] above
/// its own top, so the composer lies across the edge of the counter.
class Counter extends StatelessWidget {
  const Counter({
    super.key,
    required this.inset,
    required this.overlap,
    required this.writing,
    required this.onExample,
  });

  final double inset;
  final double overlap;

  /// Once something is written, the examples give way to the next step.
  final bool writing;
  final ValueChanged<String> onExample;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final duration = MediaQuery.disableAnimationsOf(context)
        ? Duration.zero
        : motionDuration;

    final examples = [
      (t.exampleList, _PriceSheet(title: t.sampleMenu)),
      (t.exampleChange, _PriceSheet(title: t.sampleMenu, changed: true)),
      (t.exampleReminder, _NoteSheet(text: t.sampleNote)),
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
        IgnorePointer(
          ignoring: writing,
          child: ExcludeFocus(
            excluding: writing,
            child: ExcludeSemantics(
              excluding: writing,
              child: AnimatedOpacity(
                opacity: writing ? 0 : 1,
                duration: duration,
                curve: motionCurve,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Padding(
                      padding: EdgeInsets.fromLTRB(inset, 28, inset, 16),
                      child: Text(
                        t.examplesLabel,
                        style: text.bodyMedium!.copyWith(color: c.onCounter2),
                      ),
                    ),
                    SingleChildScrollView(
                      scrollDirection: Axis.horizontal,
                      clipBehavior: Clip.none,
                      padding: EdgeInsets.symmetric(horizontal: inset),
                      child: IntrinsicHeight(
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            for (final (i, (request, sheet))
                                in examples.indexed) ...[
                              if (i > 0) const SizedBox(width: 24),
                              _Example(
                                key: Key('example-$i'),
                                request: request,
                                sheet: sheet,
                                duration: duration,
                                onTap: () => onExample(request),
                              ),
                            ],
                          ],
                        ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
        // Both states count towards the height, so large text can be scrolled.
        Padding(
          padding: EdgeInsets.fromLTRB(inset, 28, inset, 28),
          child: IgnorePointer(
            child: ExcludeSemantics(
              excluding: !writing,
              child: AnimatedOpacity(
                opacity: writing ? 1 : 0,
                duration: duration,
                curve: motionCurve,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      t.afterSend,
                      style: text.bodyMedium!.copyWith(color: c.onCounter2),
                    ),
                    const SizedBox(height: 4),
                    for (final (i, step) in [
                      t.stepWork,
                      t.stepCheck,
                      t.stepOpen,
                    ].indexed)
                      Padding(
                        padding: const EdgeInsets.only(top: 12),
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.baseline,
                          textBaseline: TextBaseline.alphabetic,
                          children: [
                            SizedBox(
                              width: MediaQuery.textScalerOf(context).scale(28),
                              child: Text(
                                '${i + 1}',
                                style: text.titleLarge!.copyWith(
                                  color: c.onCounter2,
                                ),
                              ),
                            ),
                            Expanded(
                              child: Text(
                                step,
                                style: text.titleMedium!.copyWith(
                                  color: c.onCounter,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                  ],
                ),
              ),
            ),
          ),
        ),
      ],
    );
  }
}

/// One request above the sheet it leads to. The whole object is the button.
class _Example extends StatefulWidget {
  const _Example({
    super.key,
    required this.request,
    required this.sheet,
    required this.duration,
    required this.onTap,
  });
  final String request;
  final Widget sheet;
  final Duration duration;
  final VoidCallback onTap;

  @override
  State<_Example> createState() => _ExampleState();
}

class _ExampleState extends State<_Example> {
  bool _raised = false;

  void _raise(bool raised) {
    if (raised != _raised) setState(() => _raised = raised);
  }

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    return SizedBox(
      width: _sheetWidth,
      child: Semantics(
        button: true,
        child: InkWell(
          onTap: widget.onTap,
          onHover: _raise,
          onFocusChange: _raise,
          overlayColor: const WidgetStatePropertyAll(Colors.transparent),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Expanded(
                child: Text(
                  widget.request,
                  style: Theme.of(context).textTheme.labelLarge!.copyWith(
                    color: c.onCounter,
                    fontWeight: FontWeight.w600,
                    decoration: _raised ? TextDecoration.underline : null,
                    decorationColor: c.onCounter,
                  ),
                ),
              ),
              const SizedBox(height: 12),
              // The sheet runs off the bottom of the window when space is short.
              SizedBox(
                height: 132,
                child: OverflowBox(
                  alignment: Alignment.topCenter,
                  maxHeight: 292,
                  child: AnimatedSlide(
                    offset: Offset(0, _raised ? -.02 : 0),
                    duration: widget.duration,
                    curve: motionCurve,
                    child: _Paper(child: widget.sheet),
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

/// A picture of a page. Paper stays white in the dark theme, and its text keeps
/// one size because the button above already says what it is.
class _Paper extends StatelessWidget {
  const _Paper({required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: MediaQuery.withNoTextScaling(
      child: Container(
        width: _sheetWidth,
        height: 292,
        padding: const EdgeInsets.fromLTRB(20, 20, 20, 0),
        decoration: const BoxDecoration(
          color: Color(0xFFFFFFFF),
          borderRadius: BorderRadius.all(Radius.circular(2)),
          boxShadow: [
            BoxShadow(
              color: Color(0x33000000),
              blurRadius: 16,
              offset: Offset(0, 6),
            ),
            BoxShadow(
              color: Color(0x26000000),
              blurRadius: 2,
              offset: Offset(0, 1),
            ),
          ],
        ),
        child: DefaultTextStyle(
          style: const TextStyle(
            fontFamily: sansFamily,
            fontSize: 12,
            height: 1.4,
            color: _paperInk,
          ),
          // A page ends where the paper ends, whatever the font does.
          child: ClipRect(
            child: OverflowBox(
              alignment: Alignment.topLeft,
              maxHeight: double.infinity,
              child: child,
            ),
          ),
        ),
      ),
    ),
  );
}

class _PriceSheet extends StatelessWidget {
  const _PriceSheet({required this.title, this.changed = false});
  final String title;
  final bool changed;

  static const _money = TextStyle(
    fontSize: 12,
    fontFeatures: [FontFeature.tabularFigures()],
  );

  Widget _row(String name, String amount, [String? before]) => Container(
    padding: const EdgeInsets.symmetric(vertical: 7),
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.baseline,
      textBaseline: TextBaseline.alphabetic,
      children: [
        Expanded(child: Text(name)),
        if (before != null) ...[
          Text(
            before,
            style: _money.copyWith(
              fontSize: 11,
              color: _paperMuted,
              decoration: TextDecoration.lineThrough,
            ),
          ),
          const SizedBox(width: 6),
        ],
        Container(
          padding: before == null
              ? EdgeInsets.zero
              : const EdgeInsets.symmetric(horizontal: 4, vertical: 1),
          color: before == null ? null : const Color(0xFFFFE08A),
          child: Text(
            amount,
            style: before == null
                ? _money
                : _money.copyWith(fontWeight: FontWeight.w600),
          ),
        ),
      ],
    ),
  );

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      Text(
        title,
        style: const TextStyle(fontSize: 20, fontWeight: FontWeight.w600),
      ),
      const SizedBox(height: 8),
      const Divider(color: Color(0xFFD5DCD7)),
      _row('Banana bread', 'Rp45.000'),
      _row(
        'Brownies',
        changed ? 'Rp33.000' : 'Rp30.000',
        changed ? '30.000' : null,
      ),
      _row('Cinnamon roll', 'Rp18.000'),
      _row('Lemon tart', 'Rp28.000'),
      _row('Cheese stick', 'Rp12.000'),
    ],
  );
}

class _NoteSheet extends StatelessWidget {
  const _NoteSheet({required this.text});
  final String text;

  @override
  Widget build(BuildContext context) => Text(
    text,
    style: const TextStyle(
      fontSize: 17,
      height: 1.45,
      fontWeight: FontWeight.w500,
    ),
  );
}
