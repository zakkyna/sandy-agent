/// What stands in the chat between a message and its answer: every finished step
/// with its time and, while Sandy works, the present one.
library;

import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'chat.dart' show doingWords;
import 'client.dart';
import 'l10n/app_localizations.dart';
import 'theme.dart';
import 'work.dart';

class Progress extends StatelessWidget {
  const Progress(
    this.steps, {
    super.key,
    this.work,
    this.idle = false,
    required this.all,
    required this.onAll,
    this.about,
  });
  final List<DoneStep> steps;

  /// Said to a screen reader with the present step, where several go on.
  final String? about;
  final WorkItem? work;

  /// Nothing goes on: only what was done until now stands.
  final bool idle;

  /// Whether the older steps are shown too, and how that is asked for.
  final bool all;
  final VoidCallback onAll;

  /// So many finished steps are shown. The older ones are one line above them,
  /// so that the present one stays in view. It goes by the lines a window has
  /// for the talk, without its header and an empty box: what is written there
  /// and a keyboard that comes do not change it.
  static int _shown(BuildContext context) {
    final window = MediaQuery.sizeOf(context);
    final scale = MediaQuery.textScalerOf(context);
    var lines = (window.height - 145) / scale.scale(21) - 6;
    // Most steps take two lines there.
    if (window.width < scale.scale(320)) lines *= .6;
    return lines >= 12
        ? 4
        : lines >= 9
        ? 2
        : 1;
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final work = this.work;
    final older =
        steps.where((step) => step.what != null).length - _shown(context);
    Widget row(Widget mark, Widget words, [Widget? time]) => Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // As high as a line of the words beside it.
          SizedBox(
            width: MediaQuery.textScalerOf(context).scale(20),
            height: MediaQuery.textScalerOf(context).scale(21),
            child: Center(child: mark),
          ),
          const SizedBox(width: 10),
          Expanded(child: words),
          if (time != null) ...[const SizedBox(width: 12), time],
        ],
      ),
    );
    Widget time(Duration took) => Text(
      // What took no time to speak of still took some.
      lasted(
        t,
        Duration(seconds: math.max(1, (took.inMilliseconds / 1000).round())),
      ),
      style: text.bodySmall!.copyWith(color: c.muted, height: 21 / 13),
    );

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (older > 0)
          Semantics(
            button: true,
            expanded: all,
            child: InkWell(
              key: const Key('older-steps'),
              onTap: onAll,
              child: row(
                Icon(
                  all ? Icons.expand_less : Icons.expand_more,
                  size: 20,
                  color: c.ink2,
                ),
                Text(
                  t.olderSteps(older),
                  style: text.bodyLarge!.copyWith(color: c.ink2),
                ),
              ),
            ),
          ),
        for (final step in steps.skip(all ? 0 : math.max(0, older)))
          row(
            Icon(
              step.failed
                  ? Icons.close
                  // The answer that was being written when it was stopped.
                  : step.what == null && work?.state == 'stopped'
                  ? Icons.stop_rounded
                  : Icons.check,
              size: 20,
              color: step.failed ? c.muted : c.accent,
            ),
            Text(
              step.what == null
                  ? t.doingAnswer
                  : step.failed
                  ? t.stepFailed(doingWords(t, step.what))
                  : doingWords(t, step.what),
              style: text.bodyLarge!.copyWith(color: c.ink2),
            ),
            step.took == null ? null : time(step.took!),
          ),
        if (work?.state == 'running' && !idle)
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
                presentWords(t, work!, steps.isNotEmpty),
                semanticsLabel: about == null
                    ? null
                    : '$about: ${presentWords(t, work, steps.isNotEmpty)}',
                style: text.bodyLarge!.copyWith(fontWeight: FontWeight.w600),
              ),
            ),
          ),
      ],
    );
  }
}

/// What Sandy does on a running job just now. [before]: it has finished a step.
String presentWords(AppLocalizations t, WorkItem work, bool before) =>
    work.writing != null && work.doing == null
    ? t.doingAnswer
    : work.doing == null && before
    ? t.doingStillThinking
    : doingWords(t, work.doing);

/// Stands above the box while Sandy works, wherever the person reads. Only it
/// is built again as the seconds go by.
class WorkingLine extends StatelessWidget {
  const WorkingLine(this.began, {super.key, required this.onStop, this.about});

  /// The task it stops, where several go on.
  final String? about;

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
            label: Text(
              t.stopWork,
              semanticsLabel: about == null ? null : t.stopTask(about!),
            ),
            onPressed: onStop,
          ),
        ],
      ),
    );
  }
}

/// Stands in the same place when files are ready that were not seen yet.
class ReadyLine extends StatelessWidget {
  const ReadyLine(this.files, {super.key, required this.onShow});
  final List<MadeFile> files;
  final VoidCallback onShow;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    return Row(
      children: [
        Expanded(
          child: Semantics(
            liveRegion: true,
            child: Text(
              files.length == 1
                  ? t.fileReady(files.single.name)
                  : t.filesReady(files.length),
              // A name can be long, and the button stays beside it.
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              style: Theme.of(context).textTheme.labelLarge!
                  .copyWith(color: c.accent),
            ),
          ),
        ),
        const SizedBox(width: 12),
        TextButton(
          key: const Key('show-files'),
          onPressed: onShow,
          child: Text(t.showQuestion),
        ),
      ],
    );
  }
}
