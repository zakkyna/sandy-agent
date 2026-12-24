/// One question that Sandy needs answered, for one piece of work or several.
library;

import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'theme.dart';

/// Identity is [id]. Two choices may carry the same label.
class Choice {
  const Choice(this.id, this.label);
  final String id;
  final String label;
}

/// A piece of work that waits for the answer.
class Member {
  const Member(this.id, this.name);
  final String id;
  final String name;
}

class QuestionView {
  const QuestionView({
    required this.id,
    required this.text,
    required this.choices,
    this.members = const [],
    this.reason = '',
  });
  final String id;
  final String text;

  /// Why Sandy cannot know this alone, in one sentence.
  final String reason;
  final List<Choice> choices;
  final List<Member> members;
}

/// [choice] for everyone, except the members in [apart]: they get a choice of
/// their own, or null to be left out for now.
typedef Answer = ({String choice, Map<String, String?> apart});

/// "A, B and C" in the person's language.
String joined(AppLocalizations t, List<String> names) => names.length < 2
    ? names.join()
    : t.listLast(
        names.sublist(0, names.length - 1).join(', '),
        names[names.length - 1],
      );

class QuestionCard extends StatefulWidget {
  const QuestionCard({
    super.key,
    required this.question,
    required this.onAnswer,
    this.sending = false,
  });
  final QuestionView question;
  final ValueChanged<Answer> onAnswer;

  /// The answer is on its way. Nothing can be pressed twice.
  final bool sending;

  @override
  State<QuestionCard> createState() => _QuestionCardState();
}

class _QuestionCardState extends State<QuestionCard> {
  String? _choice;
  final _apart = <String, String?>{};
  bool _open = false;

  @override
  void didUpdateWidget(QuestionCard old) {
    super.didUpdateWidget(old);
    final question = widget.question;
    if (question.id != old.question.id) {
      _choice = null;
      _apart.clear();
      _open = false;
      return;
    }
    // What was picked stays picked by identity. What is gone is not replaced
    // by a neighbour.
    bool offered(String? id) => question.choices.any((c) => c.id == id);
    if (!offered(_choice)) _choice = null;
    // The answer did not arrive, so the person may press again.
    if (question.members.length < 2 && old.sending && !widget.sending) {
      _choice = null;
    }
    _apart.removeWhere(
      (member, choice) =>
          !question.members.any((m) => m.id == member) ||
          (choice != null && !offered(choice)),
    );
  }

  String _label(String? id) => widget.question.choices
      .firstWhere((c) => c.id == id, orElse: () => const Choice('', ''))
      .label;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final question = widget.question;
    final members = question.members;
    final together = members.where((m) => !_apart.containsKey(m.id)).length;
    final ready = _choice != null && !widget.sending;
    // One piece of work needs no second press to confirm the first.
    final direct = members.length < 2;

    return Align(
      alignment: AlignmentDirectional.topStart,
      heightFactor: 1,
      child: Semantics(
        container: true,
        child: Container(
          width: double.infinity,
          constraints: const BoxConstraints(maxWidth: 640),
          padding: const EdgeInsets.fromLTRB(20, 18, 20, 16),
          decoration: BoxDecoration(
            color: c.raised,
            borderRadius: BorderRadius.circular(16),
            border: Border.all(color: c.line),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Semantics(
                header: true,
                child: Text(question.text, style: text.titleLarge),
              ),
              if (question.reason.isNotEmpty)
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Text(
                    question.reason,
                    style: text.bodyMedium!.copyWith(color: c.ink2),
                  ),
                ),
              if (!direct)
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Text(
                    t.waitingForAnswer(
                      joined(t, [for (final m in members) m.name]),
                    ),
                    style: text.bodyMedium!.copyWith(color: c.ink2),
                  ),
                ),
              const SizedBox(height: 16),
              LayoutBuilder(
                builder: (context, box) => Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    for (final choice in question.choices)
                      SizedBox(
                        // On a phone every answer is one full row.
                        width: box.maxWidth < 440 ? box.maxWidth : null,
                        child: _ChoiceTile(
                          key: Key('choice-${choice.id}'),
                          label: choice.label,
                          selected: choice.id == _choice,
                          onTap: widget.sending
                              ? null
                              : () {
                                  // The first press answered it already.
                                  if (direct && _choice != null) return;
                                  setState(() => _choice = choice.id);
                                  if (direct) {
                                    widget.onAnswer((
                                      choice: choice.id,
                                      apart: const {},
                                    ));
                                  }
                                },
                        ),
                      ),
                  ],
                ),
              ),
              if (members.length > 1) ...[
                const SizedBox(height: 8),
                if (!_open)
                  TextButton(
                    key: const Key('make-apart'),
                    onPressed: widget.sending
                        ? null
                        : () => setState(() => _open = true),
                    child: Text(t.makeOneDifferent),
                  )
                else ...[
                  const SizedBox(height: 8),
                  for (final member in members) _member(context, member),
                ],
              ],
              if (!direct) ...[
                const SizedBox(height: 12),
                FilledButton(
                  key: const Key('answer'),
                  style: FilledButton.styleFrom(
                    minimumSize: const Size(0, 48),
                    padding: const EdgeInsets.symmetric(
                      horizontal: 24,
                      vertical: 12,
                    ),
                  ),
                  onPressed: ready && together > 0
                      ? () => widget.onAnswer((
                          choice: _choice!,
                          apart: Map.unmodifiable(_apart),
                        ))
                      : null,
                  child: Text(
                    _choice == null
                        ? t.pickAnswer
                        : together > 1
                        ? t.useAnswerFor(together)
                        : t.useAnswer,
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }

  /// One piece of work and what it follows.
  Widget _member(BuildContext context, Member member) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final apart = _apart.containsKey(member.id);
    final own = _apart[member.id];
    // What this one will get, not only whether it differs.
    final follows = !apart
        ? (_choice == null ? t.followsAnswer : _label(_choice))
        : own == null
        ? t.leftOut
        : _label(own);

    MenuItemButton option(String key, String label, VoidCallback run) =>
        MenuItemButton(
          key: Key('$key-${member.id}'),
          onPressed: () => setState(run),
          child: Text(label, style: text.bodyMedium),
        );
    return Container(
      constraints: const BoxConstraints(minHeight: 48),
      decoration: BoxDecoration(
        border: Border(top: BorderSide(color: c.line)),
      ),
      child: Row(
        children: [
          Expanded(child: Text(member.name, style: text.bodyMedium)),
          const SizedBox(width: 8),
          Flexible(
            child: Align(
              alignment: AlignmentDirectional.centerEnd,
              child: MenuAnchor(
                menuChildren: [
                  option(
                    'follow',
                    t.followsAnswer,
                    () => _apart.remove(member.id),
                  ),
                  for (final choice in widget.question.choices)
                    if (choice.id != _choice)
                      option(
                        'own-${choice.id}',
                        choice.label,
                        () => _apart[member.id] = choice.id,
                      ),
                  option('skip', t.leftOut, () => _apart[member.id] = null),
                ],
                builder: (context, menu, _) => TextButton(
                  key: Key('member-${member.id}'),
                  onPressed: widget.sending
                      ? null
                      : () => menu.isOpen ? menu.close() : menu.open(),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Flexible(
                        child: Text(
                          follows,
                          semanticsLabel: '${member.name}, $follows',
                          style: text.bodyMedium!.copyWith(
                            color: apart ? c.accent : c.ink2,
                            fontWeight: apart ? FontWeight.w600 : null,
                          ),
                        ),
                      ),
                      const SizedBox(width: 4),
                      Icon(Icons.expand_more, size: 18, color: c.ink2),
                    ],
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _ChoiceTile extends StatelessWidget {
  const _ChoiceTile({
    super.key,
    required this.label,
    required this.selected,
    required this.onTap,
  });
  final String label;
  final bool selected;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final shape = RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(10),
      side: BorderSide(
        color: selected ? c.accent : c.muted.withValues(alpha: .5),
        width: selected ? 2 : 1,
      ),
    );
    return Semantics(
      inMutuallyExclusiveGroup: true,
      checked: selected,
      child: Material(
        color: selected ? c.docket : c.surface,
        shape: shape,
        child: InkWell(
          customBorder: shape,
          onTap: onTap,
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 56, minWidth: 128),
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                mainAxisAlignment: MainAxisAlignment.center,
                children: [
                  if (selected) ...[
                    Icon(Icons.check, size: 20, color: c.accent),
                    const SizedBox(width: 8),
                  ],
                  Flexible(
                    child: Text(
                      label,
                      style: Theme.of(context).textTheme.titleMedium,
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
