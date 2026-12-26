/// What stands in the chat while Sandy works on a message: every finished step
/// with its time, the present one, and the answer while it is written.
library;

import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'chat.dart' show doingWords;
import 'client.dart';
import 'l10n/app_localizations.dart';
import 'markdown.dart';
import 'theme.dart';
import 'work.dart';

class Progress extends StatelessWidget {
  const Progress(this.work, {super.key, this.idle = false, this.wordsKey});
  final WorkItem work;

  /// Nothing goes on: only what was done until now stands.
  final bool idle;

  /// Put on the answer, once its first words are there.
  final Key? wordsKey;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final writing = work.writing;
    Widget row(Widget mark, Widget words, [Duration? took]) => Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // As high as a line of the words beside it.
          SizedBox(
            width: 20,
            height: MediaQuery.textScalerOf(context).scale(21),
            child: Center(child: mark),
          ),
          const SizedBox(width: 10),
          Expanded(child: words),
          if (took != null) ...[
            const SizedBox(width: 12),
            Text(
              // What took no time to speak of still took some.
              lasted(
                t,
                Duration(
                  seconds: math.max(1, (took.inMilliseconds / 1000).round()),
                ),
              ),
              style: text.bodySmall!.copyWith(color: c.muted, height: 21 / 13),
            ),
          ],
        ],
      ),
    );

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final step in work.steps)
          row(
            Icon(
              step.failed ? Icons.close : Icons.check,
              size: 20,
              color: step.failed ? c.muted : c.accent,
            ),
            Text(
              step.failed
                  ? t.stepFailed(doingWords(t, step.what))
                  : doingWords(t, step.what),
              style: text.bodyLarge!.copyWith(color: c.ink2),
            ),
            step.took,
          ),
        if (!idle)
          row(
            Container(
              width: 9,
              height: 9,
              decoration: BoxDecoration(
                color: c.accent,
                shape: BoxShape.circle,
              ),
            ),
            Semantics(
              liveRegion: true,
              child: Text(
                writing != null && work.doing == null
                    ? t.doingAnswer
                    : doingWords(t, work.doing),
                style: text.bodyLarge!.copyWith(fontWeight: FontWeight.w600),
              ),
            ),
          ),
        if (writing != null)
          Padding(
            // As the finished answer stands, so that nothing moves then.
            padding: const EdgeInsets.only(top: 16),
            child: AnswerText.unfinished(writing, caret: !idle, key: wordsKey),
          ),
      ],
    );
  }
}

/// Stands above the box while Sandy works, wherever the person reads. Only it
/// is built again as the seconds go by.
class WorkingLine extends StatelessWidget {
  const WorkingLine(this.began, {super.key, required this.onStop});

  /// Null from a program that does not say.
  final DateTime? began;
  final VoidCallback onStop;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final style = Theme.of(context).textTheme.labelLarge!
        .copyWith(color: c.ink2);
    return Padding(
      padding: const EdgeInsets.only(bottom: 8),
      child: Wrap(
        alignment: WrapAlignment.spaceBetween,
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 12,
        children: [
          if (began case final began?)
            Elapsed(
              began,
              (time) => Text(
                time.inSeconds < 1 ? t.working : t.workingFor(lasted(t, time)),
                style: style,
              ),
            )
          else
            Text(t.working, style: style),
          TextButton.icon(
            key: const Key('stop'),
            style: TextButton.styleFrom(
              foregroundColor: c.ink2,
              padding: const EdgeInsetsDirectional.only(start: 8, end: 2),
            ),
            icon: const Icon(Icons.stop_rounded, size: 20),
            label: Text(t.stopWork),
            onPressed: onStop,
          ),
        ],
      ),
    );
  }
}
