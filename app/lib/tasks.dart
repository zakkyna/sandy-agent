/// What Sandy has been asked to do side by side, as one list: beside the chat
/// where there is room, else one line above the box that opens it as a sheet.
/// One request with nothing beside it is no list.
library;

import 'package:material_ui/material_ui.dart';

import 'chat.dart';
import 'client.dart';
import 'l10n/app_localizations.dart';
import 'progress.dart';
import 'theme.dart';
import 'work.dart';

/// So many requests are worked on at once. The program says which wait for one
/// another, not this number, so it only chooses the words of one that waits.
const _places = 3;

/// So many of those that ended stay listed.
const _endedShown = 3;

/// The width of the list beside the chat.
const taskListWidth = 288.0;

/// In the order in which they are listed.
enum TaskKind { question, stuck, working, waiting, ended }

TaskKind taskKind(ChatEntry turn) {
  final work = turn.work;
  if (work == null) {
    return turn.reply == null ? TaskKind.waiting : TaskKind.ended;
  }
  return switch (work.state) {
    'finished' || 'stopped' => TaskKind.ended,
    'needs_permission' => TaskKind.question,
    'running' || 'interrupted' => TaskKind.working,
    // The program never resumes or repeats a guest message.
    'paused' || 'needs_review' when work.guest => TaskKind.ended,
    'paused' ||
    'needs_review' => work.goOnAt == null ? TaskKind.stuck : TaskKind.waiting,
    _ => TaskKind.waiting,
  };
}

bool taskOver(ChatEntry turn) => taskKind(turn) == TaskKind.ended;

/// Those that need the person come first, then those worked on, those that
/// wait, and the last few that ended.
List<ChatEntry> listedTasks(Chat chat) {
  final its = [
    for (final turn in chat.turns)
      if (chat.together.contains(turn.messageId)) turn,
  ];
  return [
    for (final kind in TaskKind.values)
      if (kind != TaskKind.ended)
        ...its.where((turn) => taskKind(turn) == kind),
    ...its.reversed.where(taskOver).take(_endedShown),
  ];
}

/// The person's own words, or the name of what they gave without any.
String taskName(ChatEntry turn) {
  final content = said(turn);
  final words = content
      .spelled((ref) => ref.label)
      .text
      .replaceAll(RegExp(r'\s+'), ' ')
      .trim();
  return words.isNotEmpty
      ? words
      : [...content.files, ...content.refs].map((r) => r.label).join(', ');
}

/// A name short enough to stand inside a sentence.
String _short(String name) {
  if (name.characters.length <= 40) return name;
  final start = name.characters.take(40).toString();
  final space = start.lastIndexOf(' ');
  return '${space > 20 ? start.substring(0, space) : start}…';
}

/// Where a task stands, in plain words.
String taskStatus(BuildContext context, Chat chat, ChatEntry turn) {
  final t = AppLocalizations.of(context);
  final work = turn.work;
  if (work == null) {
    return turn.reply == null ? t.workPending : t.workFinished;
  }
  switch (work.state) {
    case 'finished':
      return t.workFinished;
    case 'stopped':
      return t.workStopped;
    case 'needs_permission':
      return t.waitingAnswer;
    case 'running':
      return t.taskWorking;
    case 'interrupted':
      return t.workInterrupted;
    case 'pending_inputs':
      return t.workPendingInputs;
    case 'pending':
      final first = chat.turns
          .where((one) => one.work?.workId == work.waitsFor)
          .firstOrNull;
      if (work.waitsFor != null && first != null) {
        return t.taskWaitsFor(_short(taskName(first)));
      }
      final busy = chat.turns
          .where((one) => one.work?.state == 'running')
          .length;
      return busy < _places ? t.workPending : t.taskNoPlace;
  }
  if (work.goOnAt case final at? when !work.guest) {
    return t.taskTriesAt(whenWords(context, at));
  }
  return work.state == 'paused' && !work.guest ? t.taskPaused : t.taskFailed;
}

/// The list itself, in the column and in the sheet.
class TaskList extends StatelessWidget {
  const TaskList(
    this.chat, {
    super.key,
    required this.onShow,
    required this.onStop,
    this.idle = false,
    this.inSheet = false,
  });
  final Chat chat;

  /// The handle of the sheet stands above the title already.
  final bool inSheet;

  /// Goes to the message of a task.
  final ValueChanged<String> onShow;
  final ValueChanged<WorkItem> onStop;

  /// There is no helper, so nothing goes on and nothing can be stopped.
  final bool idle;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final text = Theme.of(context).textTheme;
    return ListView(
      key: const Key('task-list'),
      shrinkWrap: true,
      padding: const EdgeInsets.fromLTRB(8, 0, 8, 16),
      children: [
        Padding(
          padding: EdgeInsets.fromLTRB(8, inSheet ? 0 : 16, 8, 8),
          child: Semantics(
            header: true,
            child: Text(t.tasksTitle, style: text.titleMedium),
          ),
        ),
        for (final turn in listedTasks(chat))
          _TaskRow(
            key: ValueKey(turn.messageId),
            chat: chat,
            turn: turn,
            idle: idle,
            onShow: () => onShow(turn.messageId),
            onStop: onStop,
          ),
      ],
    );
  }
}

class _TaskRow extends StatelessWidget {
  const _TaskRow({
    super.key,
    required this.chat,
    required this.turn,
    required this.idle,
    required this.onShow,
    required this.onStop,
  });
  final Chat chat;
  final ChatEntry turn;
  final bool idle;
  final VoidCallback onShow;
  final ValueChanged<WorkItem> onStop;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final work = turn.work;
    final kind = taskKind(turn);
    final needs = kind == TaskKind.question || kind == TaskKind.stuck;
    final working = work?.state == 'running' && !idle;
    final name = taskName(turn);
    final quiet = text.bodySmall!.copyWith(color: c.ink2);
    final scale = MediaQuery.textScalerOf(context);
    final line = scale.scale(21);
    final (icon, size, color) = switch (kind) {
      TaskKind.question => (Icons.help_outline, 20.0, c.attention),
      TaskKind.stuck => (Icons.error_outline, 20.0, c.attention),
      TaskKind.working => (Icons.circle, 10.0, c.accent),
      TaskKind.waiting => (Icons.hourglass_empty, 18.0, c.muted),
      TaskKind.ended => switch (work?.state) {
        'stopped' => (Icons.stop_rounded, 20.0, c.muted),
        'finished' || null => (Icons.check, 20.0, c.accent),
        _ => (Icons.close, 20.0, c.muted),
      },
    };
    return Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Material(
        color: needs ? c.attentionGround : Colors.transparent,
        borderRadius: BorderRadius.circular(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            MergeSemantics(
              child: Semantics(
                button: true,
                child: InkWell(
                  key: Key('task-${turn.messageId}'),
                  borderRadius: BorderRadius.circular(12),
                  onTap: onShow,
                  child: Padding(
                    padding: const EdgeInsets.fromLTRB(8, 8, 8, 4),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        SizedBox(
                          width: scale.scale(20),
                          height: line,
                          child: Center(
                            child: Icon(icon, size: size, color: color),
                          ),
                        ),
                        const SizedBox(width: 8),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              Text(
                                name,
                                maxLines: 2,
                                overflow: TextOverflow.ellipsis,
                                style: text.labelLarge,
                              ),
                              const SizedBox(height: 4),
                              Text(
                                taskStatus(context, chat, turn),
                                style: quiet.copyWith(
                                  color: needs ? c.attention : c.ink2,
                                  fontWeight: needs || working
                                      ? FontWeight.w600
                                      : null,
                                ),
                              ),
                              if (working) ...[
                                Text(
                                  presentWords(
                                    t,
                                    work!,
                                    chat.steps[turn.messageId]?.isNotEmpty ??
                                        false,
                                  ),
                                  maxLines: 2,
                                  overflow: TextOverflow.ellipsis,
                                  style: quiet,
                                ),
                              ],
                            ],
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
            if (work != null && kind != TaskKind.ended && !idle)
              // How long, and the way to stop it, share the last line.
              Padding(
                padding: EdgeInsetsDirectional.only(
                  start: 16 + scale.scale(20),
                ),
                child: Row(
                  children: [
                    Expanded(
                      child: switch (work.began) {
                        final began? when working => Elapsed(
                          began,
                          (time) => Text(
                            lasted(t, time),
                            style: quiet.copyWith(color: c.muted),
                          ),
                        ),
                        _ => const SizedBox(),
                      },
                    ),
                    TextButton.icon(
                      key: Key('task-stop-${work.workId}'),
                      style: TextButton.styleFrom(
                        foregroundColor: needs ? c.attention : c.ink2,
                        minimumSize: const Size(48, 48),
                      ),
                      icon: const Icon(Icons.stop_rounded, size: 20),
                      label: Text(t.stopWork, semanticsLabel: t.stopTask(name)),
                      onPressed: () => onStop(work),
                    ),
                  ],
                ),
              ),
          ],
        ),
      ),
    );
  }
}

/// Stands above the box where the list has no room beside the chat.
class TasksLine extends StatelessWidget {
  const TasksLine(this.chat, {super.key, required this.onOpen, this.onAnswer});
  final Chat chat;
  final VoidCallback onOpen;

  /// Goes to the question that is out of sight.
  final VoidCallback? onAnswer;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final open = listedTasks(chat).where((turn) => !taskOver(turn));
    final needs = open
        .where((turn) => taskKind(turn).index <= TaskKind.stuck.index)
        .length;
    final working = open.where((turn) => turn.work?.state == 'running').length;
    final tone = needs > 0 ? c.attention : c.ink2;
    final words = needs > 0
        ? t.tasksNeed(open.length, needs)
        : working == open.length
        ? t.tasksWorking(open.length)
        : t.tasksSome(open.length, working);
    return Padding(
      padding: const EdgeInsets.only(bottom: 8),
      child: Material(
        color: needs > 0 ? c.attentionGround : Colors.transparent,
        borderRadius: BorderRadius.circular(12),
        child: Row(
          children: [
            Expanded(
              child: MergeSemantics(
                child: Semantics(
                  button: true,
                  liveRegion: true,
                  child: InkWell(
                    key: const Key('tasks-line'),
                    borderRadius: BorderRadius.circular(12),
                    onTap: onOpen,
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(minHeight: 48),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 12,
                          vertical: 8,
                        ),
                        child: Row(
                          children: [
                            Icon(Icons.checklist, size: 20, color: tone),
                            const SizedBox(width: 8),
                            Flexible(
                              child: Text(
                                words,
                                style: Theme.of(context).textTheme.labelLarge!
                                    .copyWith(color: tone),
                              ),
                            ),
                            const SizedBox(width: 4),
                            Icon(Icons.expand_less, size: 20, color: tone),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
            if (onAnswer != null)
              TextButton(
                key: const Key('show-question'),
                style: TextButton.styleFrom(foregroundColor: tone),
                onPressed: onAnswer,
                child: Text(t.showQuestion),
              ),
          ],
        ),
      ),
    );
  }
}
