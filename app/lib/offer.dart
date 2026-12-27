/// What Sandy proposes and the person decides: one card, and a page with all of
/// a kind.
library;

import 'package:material_ui/material_ui.dart';

import 'question.dart';
import 'result.dart';
import 'theme.dart';

/// Keep the schedule and saved rules visible in the chat and its dialogs,
/// replacing computer-only controls with a note about where to change them.
class ReadOnlyOffers extends InheritedWidget {
  const ReadOnlyOffers({super.key, required this.note, required super.child});

  final String note;

  @override
  bool updateShouldNotify(ReadOnlyOffers oldWidget) => note != oldWidget.note;
}

class OfferButton {
  const OfferButton(this.id, this.label, this.onPressed);

  /// Of its key, for tests.
  final String id;
  final String label;

  /// Null while a press is on its way.
  final VoidCallback? onPressed;
}

/// A sheet with a title, what it is about, and two buttons under a line to tear.
class OfferCard extends StatefulWidget {
  const OfferCard({
    super.key,
    required this.icon,
    required this.title,
    required this.body,
    required this.first,
    required this.second,
    required this.place,
    this.error,
  });
  final IconData icon;
  final String title;
  final List<Widget> body;
  final OfferButton first, second;
  final String? error;

  /// What the buttons are for and which cards stand together. When it changes,
  /// this one may have moved, and a press does not count for a moment.
  final Object place;
  @override
  State<OfferCard> createState() => _OfferCardState();
}

class _OfferCardState extends State<OfferCard> {
  late final delay = PressDelay(onReady: () => setState(() {}));
  Key _controls = UniqueKey();
  @override
  void initState() {
    super.initState();
    delay.wait();
  }

  @override
  void didUpdateWidget(OfferCard old) {
    super.didUpdateWidget(old);
    if (old.place != widget.place) {
      // A finger may still be down when the delay ends. Only replace the
      // buttons so an editor keeps its draft and focus.
      _controls = UniqueKey();
      delay.wait();
    }
  }

  @override
  void dispose() {
    delay.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final readOnly = context
        .dependOnInheritedWidgetOfExactType<ReadOnlyOffers>();
    // A tap starts on pointer down but onPressed fires on release.
    Widget button(OfferButton one) => AbsorbPointer(
      absorbing: !delay.ready,
      child: TextButton(
        key: Key(one.id),
        style: questionButtonStyle(context),
        onPressed: one.onPressed == null
            ? null
            : () {
                if (delay.ready) one.onPressed!();
              },
        child: Text(one.label, textAlign: TextAlign.center),
      ),
    );
    final first = button(widget.first), second = button(widget.second);
    return Paper([
      Material(
        color: c.raised,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      if (MediaQuery.textScalerOf(context).scale(10) < 15)
                        Padding(
                          padding: const EdgeInsetsDirectional.only(end: 12),
                          child: Icon(widget.icon, size: 24, color: c.accent),
                        ),
                      Expanded(
                        child: Semantics(
                          header: true,
                          child: Text(widget.title, style: text.titleMedium),
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 12),
                  ...widget.body,
                ],
              ),
            ),
            CustomPaint(
              size: const Size.fromHeight(1),
              painter: TearLine(c.muted),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (readOnly != null)
                    Text(
                      readOnly.note,
                      style: text.bodyMedium!.copyWith(color: c.ink2),
                    )
                  else
                    LayoutBuilder(
                      key: _controls,
                      builder: (context, box) =>
                          box.maxWidth <
                              MediaQuery.textScalerOf(context).scale(440)
                          ? Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: [
                                first,
                                const SizedBox(height: 8),
                                second,
                              ],
                            )
                          : Row(
                              children: [
                                Expanded(child: first),
                                const SizedBox(width: 8),
                                Expanded(child: second),
                              ],
                            ),
                    ),
                  if (widget.error != null)
                    Padding(
                      padding: const EdgeInsets.only(top: 8),
                      child: Semantics(
                        liveRegion: true,
                        child: Text(
                          widget.error!,
                          style: text.bodyMedium!.copyWith(color: c.attention),
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ],
        ),
      ),
    ]);
  }
}

/// The words of a proposal, under a small heading.
class OfferWords extends StatelessWidget {
  const OfferWords({super.key, required this.heading, required this.child});
  final String heading;
  final Widget child;
  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    return Container(
      padding: const EdgeInsets.fromLTRB(12, 8, 12, 10),
      decoration: BoxDecoration(
        color: c.docket,
        borderRadius: BorderRadius.circular(8),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(
            heading,
            style: Theme.of(context).textTheme.bodySmall!
                .copyWith(color: c.ink2),
          ),
          const SizedBox(height: 2),
          child,
        ],
      ),
    );
  }
}

/// That it is on or kept, with a check before it.
class OfferDone extends StatelessWidget {
  const OfferDone(this.words, {super.key});
  final String words;
  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Icon(Icons.check, size: 20, color: c.accent),
        const SizedBox(width: 8),
        Expanded(
          child: Text(
            words,
            style: Theme.of(context).textTheme.bodyMedium!
                .copyWith(color: c.ink2),
          ),
        ),
      ],
    );
  }
}

/// All of a kind, over the talk. It follows [changes].
class OfferPage extends StatelessWidget {
  const OfferPage({
    super.key,
    required this.changes,
    required this.title,
    required this.cards,
    this.foot,
  });
  final Listenable changes;
  final String title;
  final List<Widget> Function(BuildContext context) cards;
  final Widget? foot;
  @override
  Widget build(BuildContext context) {
    final wide = MediaQuery.sizeOf(context).width >= 600;
    return Dialog(
      insetPadding: wide ? const EdgeInsets.all(24) : EdgeInsets.zero,
      shape: wide ? null : const RoundedRectangleBorder(),
      clipBehavior: Clip.antiAlias,
      child: SizedBox(
        width: 640,
        height: wide ? 640 : double.infinity,
        child: SafeArea(
          child: Column(
            children: [
              Row(
                children: [
                  IconButton(
                    onPressed: () => Navigator.pop(context),
                    icon: const Icon(Icons.arrow_back),
                    tooltip: MaterialLocalizations.of(context)
                        .backButtonTooltip,
                  ),
                  Expanded(
                    child: Text(
                      title,
                      style: Theme.of(context).textTheme.titleLarge,
                    ),
                  ),
                ],
              ),
              Expanded(
                child: AnimatedBuilder(
                  animation: changes,
                  // All of them stand there at once, so that what is written in
                  // one stays with it when another goes.
                  builder: (context, _) => SingleChildScrollView(
                    padding: const EdgeInsets.fromLTRB(24, 8, 24, 24),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        for (final (i, card) in cards(context).indexed)
                          Padding(
                            key: card.key,
                            padding: EdgeInsets.only(top: i == 0 ? 0 : 16),
                            child: card,
                          ),
                      ],
                    ),
                  ),
                ),
              ),
              ?foot,
            ],
          ),
        ),
      ),
    );
  }
}
