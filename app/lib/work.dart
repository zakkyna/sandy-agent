/// What happens to a request after it was sent: one line, and the steps the
/// person can take.
library;

import 'package:material_ui/material_ui.dart';

import 'theme.dart';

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
