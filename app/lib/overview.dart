/// Where everything stands: what needs the person, what is ready and what is
/// still going. One line per goal, however often it changed.
library;

import 'package:material_ui/material_ui.dart';

import 'composer.dart' show isDesktop;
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

class StandingView extends StatefulWidget {
  const StandingView({super.key, required this.goals, required this.onOpen});
  final List<GoalView> goals;
  final ValueChanged<GoalView> onOpen;

  @override
  State<StandingView> createState() => _StandingViewState();
}

class _StandingViewState extends State<StandingView> {
  static const _few = 3;
  final _all = <Standing>{};

  /// The group that is open where only one fits.
  Standing? _picked;

  @override
  Widget build(BuildContext context) {
    final groups = [
      for (final standing in Standing.values)
        (standing, inOrder(widget.goals.where((g) => g.standing == standing))),
    ];
    return LayoutBuilder(
      builder: (context, box) {
        final beside =
            box.maxWidth >= MediaQuery.textScalerOf(context).scale(560);
        if (beside) {
          return Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              for (final (i, (standing, goals)) in groups.indexed) ...[
                if (i > 0) const SizedBox(width: 24),
                Expanded(child: _group(context, standing, goals, true)),
              ],
            ],
          );
        }
        // Three words of this size no longer fit in one row.
        if (box.maxWidth < MediaQuery.textScalerOf(context).scale(300)) {
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              for (final (standing, goals) in groups)
                if (goals.isNotEmpty || standing == Standing.needsYou)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 16),
                    child: _group(context, standing, goals, true),
                  ),
            ],
          );
        }
        final open =
            _picked ??
            groups
                .firstWhere((g) => g.$2.isNotEmpty, orElse: () => groups.first)
                .$1;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                for (final (standing, goals) in groups)
                  Expanded(child: _tab(context, standing, goals, open)),
              ],
            ),
            _group(
              context,
              open,
              groups.firstWhere((g) => g.$1 == open).$2,
              false,
            ),
          ],
        );
      },
    );
  }

  String _label(AppLocalizations t, Standing standing) => switch (standing) {
    Standing.needsYou => t.needsYou,
    Standing.ready => t.ready,
    Standing.underWay => t.underWay,
  };

  Color _color(SandyColors c, Standing standing, List<GoalView> goals) =>
      goals.isEmpty
      ? c.muted
      : standing == Standing.needsYou
      ? c.attention
      : c.ink;

  Widget _tab(
    BuildContext context,
    Standing standing,
    List<GoalView> goals,
    Standing open,
  ) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final color = _color(c, standing, goals);
    return Semantics(
      button: true,
      selected: standing == open,
      label: '${_label(t, standing)}, ${goals.length}',
      excludeSemantics: true,
      onTap: () => setState(() => _picked = standing),
      child: InkWell(
        key: Key('tab-${standing.name}'),
        onTap: () => setState(() => _picked = standing),
        child: Container(
          padding: const EdgeInsets.fromLTRB(0, 4, 8, 6),
          decoration: BoxDecoration(
            border: Border(
              bottom: BorderSide(
                color: standing == open ? color : c.line,
                width: 2,
              ),
            ),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                '${goals.length}',
                style: text.headlineMedium!.copyWith(color: color),
              ),
              Text(
                _label(t, standing),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: text.bodySmall!.copyWith(
                  color: color,
                  fontWeight: standing == open ? FontWeight.w600 : null,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _group(
    BuildContext context,
    Standing standing,
    List<GoalView> goals,
    bool headed,
  ) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final label = _label(t, standing);
    final calls = standing == Standing.needsYou && goals.isNotEmpty;
    final color = _color(c, standing, goals);
    final open = _all.contains(standing);
    final shown = open ? goals : goals.take(_few);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (headed)
          Semantics(
            header: true,
            label: '$label, ${goals.length}',
            excludeSemantics: true,
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.baseline,
              textBaseline: TextBaseline.alphabetic,
              children: [
                Text(
                  '${goals.length}',
                  style: text.headlineMedium!.copyWith(color: color),
                ),
                const SizedBox(width: 8),
                Flexible(
                  child: Text(
                    label,
                    style: text.labelLarge!.copyWith(color: color),
                  ),
                ),
              ],
            ),
          ),
        if (headed) ...[
          const SizedBox(height: 4),
          Divider(
            color: calls ? c.attention : c.line,
            thickness: calls ? 2 : 1,
          ),
        ],
        if (goals.isEmpty)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 12),
            child: Text(
              standing == Standing.needsYou ? t.nothingWaiting : t.nothingHere,
              style: text.bodySmall!.copyWith(color: c.muted),
            ),
          ),
        for (final goal in shown) _goal(context, goal),
        if (goals.length > _few)
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: TextButton(
              key: Key('all-${standing.name}'),
              onPressed: () => setState(
                () => open ? _all.remove(standing) : _all.add(standing),
              ),
              style: TextButton.styleFrom(
                foregroundColor: c.ink2,
                minimumSize: const Size(48, 48),
                padding: const EdgeInsetsDirectional.only(end: 12),
                alignment: AlignmentDirectional.centerStart,
              ),
              child: Text(open ? t.showLess : t.showMore(goals.length - _few)),
            ),
          ),
      ],
    );
  }

  Widget _goal(BuildContext context, GoalView goal) {
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    return InkWell(
      key: Key('goal-${goal.id}'),
      onTap: () => widget.onOpen(goal),
      child: Container(
        constraints: BoxConstraints(
          minHeight: isDesktop(Theme.of(context).platform) ? 44 : 56,
        ),
        padding: const EdgeInsets.symmetric(vertical: 8),
        decoration: BoxDecoration(
          border: Border(bottom: BorderSide(color: c.line)),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            Text(
              goal.name,
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              semanticsLabel: goal.unread
                  ? '${AppLocalizations.of(context).newSince}, ${goal.name}'
                  : null,
              style: text.bodyMedium!.copyWith(
                fontWeight: goal.unread ? FontWeight.w600 : FontWeight.w400,
              ),
            ),
            Text(
              goal.detail,
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              style: text.bodySmall!.copyWith(
                color: goal.urgent ? c.attention : c.ink2,
              ),
            ),
          ],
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
