/// What happens to a request after it was sent: one line, and the steps the
/// person can take.
library;

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'theme.dart';

/// The app's clock. A test puts its own in its place.
DateTime Function() workClock = DateTime.now;

/// One thing the person can do here: its key, its word and what it does.
typedef WorkStep = (String, String, VoidCallback);

class WorkLine extends StatelessWidget {
  const WorkLine(
    this.label, {
    super.key,
    this.live = false,
    this.attention = false,
    this.steps = const [],
    this.quiet = false,
  });
  final String label;

  /// Sandy is at work on it now.
  final bool live;

  /// A screen reader is not told of it: what it says was announced already.
  final bool quiet;

  /// It stands still until something happens.
  final bool attention;
  final List<WorkStep> steps;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final tone = attention ? c.attention : c.ink2;
    final words = Semantics(
      liveRegion: !quiet,
      child: Text(
        label,
        style: text.bodyMedium!.copyWith(
          color: tone,
          fontWeight: attention || live ? FontWeight.w600 : null,
        ),
      ),
    );
    final buttons = Wrap(
      spacing: 4,
      children: [
        for (final (key, word, run) in steps)
          TextButton(
            key: Key(key),
            onPressed: run,
            style: TextButton.styleFrom(foregroundColor: tone),
            child: Text(word),
          ),
      ],
    );
    final row = Wrap(
      alignment: WrapAlignment.spaceBetween,
      crossAxisAlignment: WrapCrossAlignment.center,
      spacing: 12,
      children: [words, buttons],
    );
    if (attention) {
      return Container(
        padding: const EdgeInsetsDirectional.fromSTEB(16, 12, 8, 8),
        decoration: BoxDecoration(
          color: c.attentionGround,
          borderRadius: BorderRadius.circular(12),
        ),
        child: row,
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 40),
          child: row,
        ),
        // Only while work goes on: a line that stays looks like a bar that is
        // stuck.
        if (live)
          SizedBox(
            height: 2,
            child: ExcludeSemantics(
              child: LinearProgressIndicator(
                value: MediaQuery.disableAnimationsOf(context) ? 1 : null,
                minHeight: 2,
                color: c.accent,
                backgroundColor: c.line,
              ),
            ),
          ),
      ],
    );
  }
}

/// How long something lasted, in seconds and from a minute on in minutes.
String lasted(AppLocalizations t, Duration time) =>
    time.inSeconds < 60 ? t.seconds(time.inSeconds) : t.minutes(time.inMinutes);

/// Built again every second, with the time that has gone by since [since].
/// Nothing around it is.
class Elapsed extends StatefulWidget {
  const Elapsed(this.since, this.builder, {super.key});
  final DateTime since;
  final Widget Function(Duration time) builder;

  @override
  State<Elapsed> createState() => _ElapsedState();
}

class _ElapsedState extends State<Elapsed> {
  late final Timer _timer;

  @override
  void initState() {
    super.initState();
    _timer = Timer.periodic(const Duration(seconds: 1), (_) => setState(() {}));
  }

  @override
  void dispose() {
    _timer.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final time = workClock().difference(widget.since);
    return widget.builder(time.isNegative ? Duration.zero : time);
  }
}

/// Where the next word will stand.
class TextCaret extends StatelessWidget {
  const TextCaret({super.key});

  @override
  Widget build(BuildContext context) => Container(
    width: 2,
    // Among words it grows with them by itself.
    height: 18,
    color: SandyColors.of(context).accent,
  );
}
