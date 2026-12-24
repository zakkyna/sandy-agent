/// What happens to a request after it was sent, in one line.
library;

import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'theme.dart';

/// The host's closed set. Anything this app does not know needs a look.
enum WorkState {
  pending('pending'),
  pendingInputs('pending_inputs'),
  running('running'),
  waiting('waiting'),
  needsPermission('needs_permission'),
  changed('changed'),
  paused('paused'),
  interrupted('interrupted'),
  needsReview('needs_review'),
  finished('finished'),
  stopped('stopped');

  const WorkState(this.wire);
  final String wire;

  static WorkState of(String wire) =>
      values.firstWhere((s) => s.wire == wire, orElse: () => needsReview);

  /// Sandy may do more here without the person.
  bool get active => const {
    pending,
    pendingInputs,
    running,
    changed,
    interrupted,
  }.contains(this);

  /// The next step belongs to the person.
  bool get asks => const {waiting, needsPermission, needsReview}.contains(this);
}

class WorkLine extends StatelessWidget {
  const WorkLine({
    super.key,
    required this.state,
    this.onPause,
    this.onResume,
    this.onStop,
  });
  final WorkState state;
  final VoidCallback? onPause;
  final VoidCallback? onResume;
  final VoidCallback? onStop;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final label = switch (state) {
      WorkState.pending => t.workPending,
      WorkState.pendingInputs => t.workPendingInputs,
      WorkState.running => t.workRunning,
      WorkState.waiting => t.workWaiting,
      WorkState.needsPermission => t.workNeedsPermission,
      WorkState.changed => t.workChanged,
      WorkState.paused => t.workPaused,
      WorkState.interrupted => t.workInterrupted,
      WorkState.needsReview => t.workNeedsReview,
      WorkState.finished => t.workFinished,
      WorkState.stopped => t.workStopped,
    };
    Widget action(String key, String label, VoidCallback run) => TextButton(
      key: Key(key),
      onPressed: run,
      style: TextButton.styleFrom(foregroundColor: c.ink2),
      child: Text(label),
    );
    final live = state == WorkState.running;
    final still = MediaQuery.disableAnimationsOf(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          alignment: WrapAlignment.spaceBetween,
          crossAxisAlignment: WrapCrossAlignment.center,
          spacing: 12,
          children: [
            Semantics(
              liveRegion: true,
              child: Text(
                label,
                style: text.bodyMedium!.copyWith(
                  color: state.asks ? c.attention : c.ink2,
                  fontWeight: state.asks ? FontWeight.w600 : null,
                ),
              ),
            ),
            Wrap(
              children: [
                if (state.active && onPause != null)
                  action('pause', t.pause, onPause!),
                if (state == WorkState.paused && onResume != null)
                  action('resume', t.resume, onResume!),
                if ((state.active || state == WorkState.paused || state.asks) &&
                    onStop != null)
                  action('stop', t.stopWork, onStop!),
              ],
            ),
          ],
        ),
        SizedBox(
          height: 2,
          child: live
              ? ExcludeSemantics(
                  child: LinearProgressIndicator(
                    value: still ? 1 : null,
                    minHeight: 2,
                    color: c.accent,
                    backgroundColor: c.line,
                  ),
                )
              : ColoredBox(color: c.line),
        ),
      ],
    );
  }
}
