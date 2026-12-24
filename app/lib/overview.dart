/// What needs the person, what is ready and what still runs. One line per goal,
/// however often it changed.
library;

import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'theme.dart';

enum Standing { needsYou, ready, underWay }

class GoalView {
  const GoalView({
    required this.id,
    required this.name,
    required this.standing,
    required this.detail,
    this.unread = false,
    this.urgent = false,
  });
  final String id;
  final String name;
  final Standing standing;

  /// The state in words, in the person's language.
  final String detail;

  /// Changed since the person last opened it.
  final bool unread;
  final bool urgent;
}

/// Urgent first, then what the person has not seen. Otherwise the host's order.
List<GoalView> inOrder(Iterable<GoalView> goals) => [
  ...goals.where((g) => g.urgent),
  ...goals.where((g) => !g.urgent && g.unread),
  ...goals.where((g) => !g.urgent && !g.unread),
];

/// What happened while the person was away, as one short list: questions first,
/// then finished files, then what still runs. Nothing to tell, nothing shown.
class Recap extends StatefulWidget {
  const Recap({super.key, required this.goals, required this.onOpen});
  final List<GoalView> goals;
  final ValueChanged<GoalView> onOpen;

  @override
  State<Recap> createState() => _RecapState();
}

class _RecapState extends State<Recap> {
  static const _few = 4;
  bool _all = false;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final goals = [
      for (final standing in Standing.values)
        ...inOrder(widget.goals.where((g) => g.standing == standing)),
    ];
    if (goals.isEmpty) return const SizedBox.shrink();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Semantics(
          header: true,
          child: Text(t.whileAway, style: text.titleLarge),
        ),
        const SizedBox(height: 8),
        for (final goal in _all ? goals : goals.take(_few)) ...[
          Divider(color: c.line),
          _goal(context, goal),
        ],
        Divider(color: c.line),
        if (goals.length > _few)
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: TextButton(
              key: const Key('recap-all'),
              onPressed: () => setState(() => _all = !_all),
              child: Text(_all ? t.showLess : t.showMore(goals.length - _few)),
            ),
          ),
      ],
    );
  }

  Widget _goal(BuildContext context, GoalView goal) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final asks = goal.standing == Standing.needsYou;
    final action = switch (goal.standing) {
      Standing.needsYou => t.answerIt,
      Standing.ready => t.openFile,
      Standing.underWay => '',
    };
    return MergeSemantics(
      child: InkWell(
        key: Key('goal-${goal.id}'),
        onTap: () => widget.onOpen(goal),
        child: Container(
          constraints: const BoxConstraints(minHeight: 60),
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      goal.name,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      semanticsLabel: goal.unread
                          ? '${t.newSince}, ${goal.name}'
                          : null,
                      style: text.bodyLarge!.copyWith(
                        fontWeight: goal.unread ? FontWeight.w600 : null,
                      ),
                    ),
                    Text(
                      goal.detail,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: text.bodySmall!.copyWith(
                        color: asks ? c.attention : c.ink2,
                      ),
                    ),
                  ],
                ),
              ),
              if (action.isNotEmpty) ...[
                const SizedBox(width: 12),
                Text(
                  action,
                  style: text.labelLarge!.copyWith(
                    color: asks ? c.attention : c.accent,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

/// One change that arrived while the person is busy. It waits beside the
/// composer and never takes the focus.
class UpdateLine extends StatelessWidget {
  const UpdateLine({
    super.key,
    required this.goal,
    required this.onOpen,
    required this.onDismiss,
  });
  final GoalView goal;
  final VoidCallback onOpen;
  final VoidCallback onDismiss;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    return Semantics(
      container: true,
      liveRegion: true,
      child: Container(
        padding: const EdgeInsetsDirectional.only(start: 16, end: 4),
        decoration: BoxDecoration(
          color: goal.urgent ? c.attentionGround : c.docket,
          borderRadius: BorderRadius.circular(10),
        ),
        child: Row(
          children: [
            Expanded(
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 8),
                child: Text.rich(
                  TextSpan(
                    children: [
                      TextSpan(
                        text: goal.name,
                        style: const TextStyle(fontWeight: FontWeight.w600),
                      ),
                      TextSpan(text: '\n${goal.detail}'),
                    ],
                  ),
                  maxLines: 3,
                  overflow: TextOverflow.ellipsis,
                  style: text.bodySmall!.copyWith(
                    color: goal.urgent ? c.attention : c.ink,
                  ),
                ),
              ),
            ),
            TextButton(
              key: const Key('update-open'),
              onPressed: onOpen,
              child: Text(t.look),
            ),
            IconButton(
              key: const Key('update-dismiss'),
              tooltip: t.notNow,
              onPressed: onDismiss,
              icon: const Icon(Icons.close),
            ),
          ],
        ),
      ),
    );
  }
}
