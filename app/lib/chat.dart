/// The chat of General: each message and, under it, what Sandy did about it.
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

import 'choice.dart' show assistantName;
import 'client.dart';
import 'composer.dart' show markedText;
import 'computer.dart';
import 'draft.dart';
import 'l10n/app_localizations.dart';
import 'markdown.dart';
import 'ports.dart';
import 'progress.dart';
import 'projects.dart';
import 'tasks.dart';
import 'question.dart';
import 'result.dart';
import 'review.dart' show ReviewedLine;
import 'schedules.dart';
import 'services.dart';
import 'simulated_send.dart';
import 'memory.dart';
import 'ways.dart';
import 'theme.dart';
import 'tool_card.dart';
import 'work.dart';

/// An answer with more files than this shows the first one and how many more
/// there are, so that the rest of its text stays in reach.
const _filesShown = 3;

/// Picture files that can be shown as they are.
const _shownTypes = {'image/png', 'image/jpeg', 'image/gif', 'image/webp'};

/// What the program says General holds, with the pictures it has been asked
/// for.
class Chat extends ChangeNotifier {
  Chat(this.host);
  final HostClient? host;
  List<ChatEntry> turns = const [];
  List<Schedule> schedules = const [];
  List<Way> ways = const [];
  ChatReply? _latest;
  List<SimulatedSend> get simulations => _latest?.simulatedSends ?? const [];
  bool get sendHeld => _latest?.sendHeld ?? false;

  /// Null while it is not known, and from a program that cannot remember.
  List<Memory>? get memory => _latest?.memory;
  List<Recall> get recalls => _latest?.recalls ?? const [];
  int? get skills => _latest?.skills;

  /// A callback from a replaced card or an earlier workspace cannot answer.
  bool current(WorkItem work, PendingQuestion question) =>
      _latest?.turns.any(
        (turn) =>
            identical(turn.work, work) && work.questions.contains(question),
      ) ??
      false;

  bool mayApproveSend(SendQuestion question) =>
      _latest?.mayApproveSend(question, DateTime.now()) ?? false;

  /// Those whose button was pressed and that have no answer yet, and why
  /// nothing came of a press.
  final scheduleBusy = <String>{};
  final scheduleErrors = <String, String>{};
  final wayBusy = <String>{};
  final wayErrors = <String, String>{};
  void schedulesChanged() => notifyListeners();

  List<Project> get projects => _latest?.projects ?? const [];
  final projectBusy = <String>{};
  final projectProblems = <String, ProjectProblem>{};

  /// Null until the program has said.
  Brain? brain;

  /// The second service as the program last showed it. Null from a program
  /// that offers none.
  Review? review;

  /// Null from a program that cannot search.
  Search? search;

  /// The questions whose answer is on its way or stored, and those whose answer
  /// was not stored.
  final answering = <String>{}, lost = <String>{};

  List<ToolSetup> get toolSetups => _latest?.toolSetups ?? const [];
  bool toolsTrusted = false;
  final toolBusy = <String>{}, toolLost = <String>{};

  void unconfirmedTools() {
    if (_disposed || !toolsTrusted) return;
    toolsTrusted = false;
    notifyListeners();
  }

  void removing(String id, {bool failed = false}) {
    if (_disposed) return;
    (failed ? toolLost : toolBusy).add(id);
    (failed ? toolBusy : toolLost).remove(id);
    notifyListeners();
  }

  /// What was done for a message, as far as the app saw it being worked on. It
  /// stays above the answer until the next message is sent.
  final steps = <String, List<DoneStep>>{};

  /// The requests that went on beside another one, until a message is sent
  /// after all of them are over. They are listed as tasks.
  final together = <String>{};

  /// By file. An empty one reads as a picture that is not available.
  final pictures = <String, ImageProvider>{};
  final _asked = <String>{};

  /// What the person has opened up: a long list, or a folder of an answer.
  final unfolded = <Object>{};

  /// What came of saving, by the file, or by the message for all its files.
  final kept = <String, Kept>{};

  /// What is being saved just now, named as in [kept].
  final saving = <String>{};
  bool _disposed = false;

  /// A backup took the place of the chat. A job in it has yet to do again what
  /// was seen here, a question waits again, and a damaged file may be whole.
  void restored() {
    _latest = null;
    toolsTrusted = false;
    toolBusy.clear();
    toolLost.clear();
    steps.clear();
    together.clear();
    answering.clear();
    lost.clear();
    pictures.clear();
    _asked.clear();
  }

  void keep(String key, Kept came) {
    if (_disposed) return;
    kept[key] = came;
    notifyListeners();
  }

  /// False when [key] is being saved already.
  bool startSaving(String key) {
    if (!saving.add(key)) return false;
    notifyListeners();
    return true;
  }

  void endSaving(String key) {
    saving.remove(key);
    if (!_disposed) notifyListeners();
  }

  /// What the files Sandy made are called, by their id.
  Map<String, String> get names => {
    for (final turn in turns)
      for (final file in turn.reply?.files ?? const <MadeFile>[])
        file.fileId: file.name,
  };

  /// [newer]: a message that is not among them yet was sent after them.
  void take(ChatReply next, {bool newer = false}) {
    final was = {for (final turn in turns) turn.messageId: turn.work};
    for (final ChatEntry(messageId: id, :work, :reply) in next.turns) {
      final before = was[id];
      if (work?.state == 'running') {
        steps[id] = work!.steps;
      } else if (steps[id] case final seen? when before?.state != work?.state) {
        // What Sandy thinks belongs to the step it leads to, here the answer.
        final since = before?.doing == null ? before?.since : null;
        steps[id] = [
          // An answered job no longer says them.
          ...work == null || work.steps.isEmpty
              ? seen.where((step) => step.what != null)
              : work.steps,
          if (reply != null || work?.writing != null)
            DoneStep(
              null,
              since == null ? null : workClock().difference(since),
            ),
        ];
      } else if (work != null &&
          work.steps.isNotEmpty &&
          (!_over(work) ||
              !newer &&
                  id == next.turns.last.messageId &&
                  before?.state != work.state)) {
        // This app did not see it being done.
        steps[id] = work.steps;
      }
    }
    _latest = next;
    toolsTrusted = true;
    turns = next.turns;
    final open = [
      for (final turn in turns)
        if (!taskOver(turn)) turn.messageId,
    ];
    if (open.length > 1 || together.isNotEmpty) together.addAll(open);
    together.retainAll({for (final turn in turns) turn.messageId});
    // One whose neighbours were deleted stands alone again.
    if (together.length < 2) together.clear();
    schedules = next.schedules;
    ways = next.ways;
    brain = next.brain;
    review = next.review;
    search = next.search;
    final asked = {
      for (final turn in turns)
        if (turn.work case final work?)
          for (final asked in work.questions) work.answerKey(asked),
    };
    answering.retainAll(asked);
    lost.retainAll(asked);
    final removable = {
      for (final setup in toolSetups)
        if (setup.canRemove) setup.questionId,
    };
    toolBusy.retainAll(removable);
    toolLost.retainAll(removable);
    for (final turn in turns) {
      for (final file in turn.reply?.files ?? const <MadeFile>[]) {
        if (hasPicture(file)) {
          _fetch(file.fileId, file.pages == null ? null : 1);
        }
      }
    }
    notifyListeners();
  }

  /// A message was sent, so what was done for those that are over goes.
  void forgetSteps() {
    steps.removeWhere(
      (id, _) => turns.any((t) => t.messageId == id && _over(t.work)),
    );
    if (turns.every(taskOver)) together.clear();
  }

  static bool _over(WorkItem? work) =>
      const {'finished', 'stopped'}.contains(work?.state);

  /// Whether the card of this file shows a picture.
  static bool hasPicture(MadeFile file) =>
      file.pages != null || _shownTypes.contains(file.mediaType);

  /// Opens up [what], or folds it again.
  void toggle(Object what) {
    if (!unfolded.remove(what)) unfolded.add(what);
    notifyListeners();
  }

  /// The answer to this question is sent, or with [sent] false was not stored.
  void answer(String questionId, {bool sent = true}) {
    if (_disposed) return;
    (sent ? answering : lost).add(questionId);
    (sent ? lost : answering).remove(questionId);
    notifyListeners();
  }

  void takeBrain(Brain next) {
    brain = next;
    notifyListeners();
  }

  /// Asks once. A lost reply is asked again with the next news.
  Future<void> _fetch(String fileId, int? page) async {
    if (host == null || !_asked.add(fileId)) return;
    try {
      final bytes = await readWhole(host!, fileId, page: page);
      if (_disposed) return;
      pictures[fileId] = MemoryImage(bytes ?? Uint8List(0));
      notifyListeners();
    } on Exception {
      _asked.remove(fileId);
    }
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}

/// The name the person knows it by.
String _ai(String by) => switch (Assistant.values.asNameMap()[by]) {
  final one? => assistantName(one),
  null => by,
};

/// One line about what Sandy does now, in the app's words.
String doingWords(AppLocalizations t, Doing? doing) => switch (doing) {
  null => t.doingThinking,
  Doing(kind: ToolKind.read, :final count?) => t.doingRead(t.fileCount(count)),
  Doing(kind: ToolKind.read, :final file?) => t.doingRead(file),
  Doing(kind: ToolKind.read) => t.doingLook,
  Doing(kind: ToolKind.write, :final count?) => t.doingWrite(
    t.fileCount(count),
  ),
  Doing(kind: ToolKind.write, :final file?) => t.doingWrite(file),
  Doing(kind: ToolKind.write) => t.doingWriteFile,
  Doing(role: Role.write, :final by?) => t.doingProjectWrite(_ai(by)),
  Doing(role: Role.check, :final by?) => t.doingProjectCheck(_ai(by)),
  Doing(role: Role.test, :final by?) => t.doingProjectTest(_ai(by)),
  Doing(role: Role.pictures, :final by?) => t.doingProjectPictures(_ai(by)),
  Doing(kind: ToolKind.run) => t.doingRun,
  Doing(:final service?) => t.doingService(serviceName(service)),
  Doing(research: true, :final count?) => t.doingResearchMany(count),
  Doing(research: true, :final words?, :final by?) => t.doingResearchBy(
    by,
    words,
  ),
  Doing(research: true, :final words?) => t.doingResearch(words),
  Doing(kind: ToolKind.internet, :final words?) => t.doingSearch(words),
  Doing(kind: ToolKind.internet, :final site?) => t.doingRead(site),
  Doing(kind: ToolKind.internet) => t.doingInternet,
};

/// The time, with the day when it is not today.
String whenWords(BuildContext context, DateTime at) {
  final language = Localizations.localeOf(context).languageCode;
  final now = DateTime.now();
  final today =
      at.year == now.year && at.month == now.month && at.day == now.day;
  final time = DateFormat.Hm(language).format(at);
  return today ? time : '${DateFormat.MMMd(language).format(at)}, $time';
}

/// What Sandy did, from the program's journal and never from the answer.
String didWords(
  AppLocalizations t,
  List<Did> did, [
  WebUse? web,
  List<String> skills = const [],
]) {
  // More than three are a number; the cards name them.
  String names(List<String> files) =>
      files.length > 3 ? t.fileCount(files.length) : listed(t, files);
  String ran(int times) => times == 1 ? t.didRunOnce : t.didRun(times);
  String done(Did entry) => switch (entry.kind) {
    ToolKind.read when entry.files.isEmpty => t.didLook,
    ToolKind.read => t.didRead(names(entry.files)),
    ToolKind.write when entry.files.isEmpty => t.didWriteFile,
    ToolKind.write => t.didWrite(names(entry.files)),
    ToolKind.run when entry.files.isEmpty => ran(entry.times),
    ToolKind.run => t.didRunMade(ran(entry.times), names(entry.files)),
    // Never in a [Did]; see [WebUse].
    ToolKind.internet => '',
  };
  final read = {
    for (final source in web?.sources ?? const <Source>[])
      if (source.opened) source.site,
  }.toList();
  final unread = web?.unread ?? const <String>[];
  final passed = web?.passed ?? const <String>[];
  final services = [
    for (final one in web?.services ?? const <String>[]) serviceName(one),
  ];
  final parts = [
    // One in a plugin is called plugin:skill.
    if (skills.isNotEmpty)
      t.didSkill(
        listed(t, {for (final one in skills) one.split(':').last}.toList()),
      ),
    for (final entry in did)
      [
        // Nothing opened is not "looked at files" beside what would not.
        if (entry.files.isNotEmpty || entry.unread.isEmpty) done(entry),
        if (entry.unread.isNotEmpty) t.didNotOpen(entry.unread.length),
      ].join(', '),
    for (final search in web?.searches ?? const <Searched>[])
      search.companies.isEmpty
          ? t.didNotSearch(search.words)
          : (search.failed ? t.didSearchFailed : t.didSearched)(
              search.words,
              listed(t, search.companies),
            ),
    if (services.isNotEmpty) t.didService(listed(t, services)),
    // Every site by its name, never only a number of them.
    if (read.isNotEmpty) t.didRead(listed(t, read)),
    if (unread.isNotEmpty) t.didNotRead(listed(t, unread)),
    if (passed.isNotEmpty) t.didPass(listed(t, passed)),
  ];
  final declined = [
    if (web?.searchDeclined ?? false) t.didDeclinedSearch,
    for (final words in web?.declinedWords ?? const <String>[])
      t.didDeclinedWords(words),
    ...?web?.declined,
  ];
  final sent =
      services.isNotEmpty ||
      read.isNotEmpty ||
      unread.isNotEmpty ||
      passed.isNotEmpty ||
      (web?.searches.any((search) => search.companies.isNotEmpty) ?? false);
  return [
    '${t.didLine(parts.isEmpty ? t.didOnlyAnswer : listed(t, parts))}.',
    if (declined.isNotEmpty) '${t.didDeclined(listed(t, declined))}.',
    sent ? t.didSentNothingElse : t.didSentNothing,
  ].join(' ');
}

/// "A, B and C" in the person's language.
String listed(AppLocalizations t, List<String> items) => items.length < 2
    ? items.join()
    : t.listLast(items.sublist(0, items.length - 1).join(', '), items.last);

/// One message as a bubble, with Sandy's side of it below.
class ChatTurn extends StatelessWidget {
  const ChatTurn({
    super.key,
    required this.turn,
    required this.chat,
    required this.onOpen,
    required this.onGiven,
    required this.onReveal,
    required this.onSave,
    required this.onShow,
    required this.onControl,
    this.onAgain,
    required this.onUsage,
    required this.onUnfold,
    required this.onAll,
    required this.room,
    required this.onAnswer,
    required this.onRevise,
    required this.onRemoveTool,
    required this.computer,
    required this.services,
    this.onSchedule,
    this.onWay,
    this.onProject,
    this.onForgetNote,
    this.onEditWay,
    this.onSource,
    this.share,
    this.onShareFile,
    this.free = false,
    this.idle = false,
    this.askedEnd,
    this.filesKey,
    this.questionKey,
  });
  final void Function(WorkItem work, PendingQuestion question, bool yes)
  onAnswer;
  final void Function(WorkItem work, SendQuestion question, String text)
  onRevise;
  final ValueChanged<ToolSetup> onRemoveTool;
  final String computer;
  final void Function(Schedule schedule, String control)? onSchedule;
  final ControlWay? onWay;

  /// Null away from the computer.
  final ControlProjects? onProject;

  final ServicesControl services;

  /// Whether Sandy forgot the note with this id.
  final Future<bool> Function(String id)? onForgetNote;
  final void Function(Way way)? onEditWay;

  /// Opens a source in the browser. Null where no page can be opened.
  final ValueChanged<Uri>? onSource;

  /// Hands words to another app. Null where nothing can be shared.
  final Sharer? share;
  final void Function(MadeFile file, Rect at)? onShareFile;

  /// Put on the first open question and on the made files, to lead the person
  /// there.
  final Key? questionKey, filesKey;

  /// Put where the message ends and what Sandy does begins.
  final Key? askedEnd;
  final ChatEntry turn;
  final Chat chat;

  /// The height the chat and the box share, by which cards are sized.
  final double room;
  final ValueChanged<MadeFile> onOpen;

  /// Opens a file that the person gave.
  final ValueChanged<Ref> onGiven;
  final ValueChanged<MadeFile> onReveal;

  /// Saves one file, or with null all files of the answer. Null where nothing
  /// can be saved.
  final ValueChanged<MadeFile?>? onSave;

  /// Shows a saved place in its folder.
  final ValueChanged<String> onShow;
  final void Function(WorkItem work, WorkControl control) onControl;

  /// Puts the words of a guest message without an answer back into the box.
  final ValueChanged<String>? onAgain;

  /// Asked for where something folded is pressed, named as in [Chat.unfolded].
  final ValueChanged<Object> onUnfold;

  /// Asked for where all files of the answer go onto this computer.
  final VoidCallback onAll;

  /// Null where no page can be opened.
  final VoidCallback? onUsage;

  /// The free models are the way in use, so the words are theirs.
  final bool free;

  /// There is no helper, so a running job does not go on.
  final bool idle;

  /// Everything stands in the order in which it came, so that nothing is ever
  /// put between what is being read: the message, what was done for it, the
  /// words, the files, the sources and the closing line.
  @override
  Widget build(BuildContext context) {
    final reply = turn.reply, work = turn.work;
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final t = AppLocalizations.of(context);
    final files = reply?.files ?? const <MadeFile>[];
    final id = turn.messageId;
    final running = work?.state == 'running';
    final setups = chat.toolSetups.where((setup) => setup.messageId == id);
    final schedules = [
      for (final one in chat.schedules)
        if (one.messageId == id) one,
    ];
    final ways = [
      for (final one in chat.ways)
        if (one.messageId == id) one,
    ];
    final projects = [
      for (final one in chat.projects)
        if (work != null && one.workId == work.workId) one,
    ];
    final steps = chat.steps[id];
    final looked = steps?.any((one) => one.what?.kind == ToolKind.internet);
    // Until they are an answer nobody can say which address is a source, only
    // whether there can be one.
    final words = citedBySite(
      reply?.text ?? work?.writing ?? '',
      reply == null && (looked ?? false)
          ? null
          : reply?.web?.sources ?? const [],
    );
    Widget below(Widget child, {double gap = 12, Key? key}) => Padding(
      key: key,
      padding: EdgeInsets.only(top: gap),
      child: child,
    );
    return Padding(
      padding: const EdgeInsets.only(top: 24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (turn.clock case final clock?)
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Text(
                clockWords(t, clock),
                textAlign: TextAlign.end,
                style: text.bodySmall!.copyWith(color: c.muted),
              ),
            ),
          RequestBubble(
            said(turn),
            names: chat.names,
            all: chat.unfolded.contains(('said', id)),
            onAll: () => onUnfold(('said', id)),
            onOpen: onGiven,
          ),
          SizedBox(key: askedEnd),
          if (steps != null)
            below(
              Progress(
                steps,
                work: work,
                idle: idle,
                about: chat.together.contains(id) ? taskName(turn) : null,
                all: chat.unfolded.contains(('steps', id)),
                onAll: () => onUnfold(('steps', id)),
              ),
              gap: 20,
            ),
          if (words.trim().isNotEmpty)
            below(
              reply != null
                  ? AnswerText(words, share: share)
                  : AnswerText.unfinished(
                      words,
                      caret: running && !idle,
                      share: share,
                    ),
              // They stay the same ones: what is marked in them stays marked.
              key: const ValueKey('words'),
              gap: 16,
            ),
          if (files.isNotEmpty)
            below(
              Column(
                key: filesKey,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  for (final (i, card) in _cards(context, files).indexed)
                    Padding(
                      padding: EdgeInsets.only(top: i == 0 ? 0 : 16),
                      child: card,
                    ),
                ],
              ),
              gap: 16,
            ),
          // It can be looked at while others check it.
          for (final project in projects)
            if (!running || project.door != null)
              below(
                ProjectCard(
                  key: ValueKey(project.projectId),
                  project: project,
                  onControl: idle ? null : onProject,
                  resting: chat.projectBusy.contains(project.projectId),
                  working: running,
                  problem: chat.projectProblems[project.projectId],
                ),
                gap: 16,
              ),
          if (reply != null) ...[
            if (reply.wordsMissing)
              below(Text(t.wordsMissing, style: text.bodyMedium)),
            if (reply.leftOut.isNotEmpty)
              below(
                Text(
                  t.leftOut(reply.leftOut.join(', ')),
                  style: text.bodyMedium,
                ),
              ),
            if (reply.web case WebUse(:final sources) when sources.isNotEmpty)
              below(_Sources(sources, onSource), gap: 16),
            // The card says who worked, and what they did is not in the journal.
            if (!reply.did.any((did) => did.others))
              below(
                Text(
                  work?.guest ?? false
                      ? t.guestDid
                      : didWords(t, reply.did, reply.web, reply.skills),
                  key: const Key('did'),
                  style: text.bodySmall!.copyWith(color: c.muted),
                ),
              ),
            if (reply.review case final reviewed?)
              ReviewedLine(reviewed, key: const Key('reviewed')),
            if (words.trim().isNotEmpty && !oneBlock(reply.text))
              below(
                // The first sign stands below the first letter of the words.
                Transform.translate(
                  offset: const Offset(-8, 0),
                  child: TextActions(
                    plainAnswer(reply.text),
                    all: reply.text.contains('```'),
                    share: share,
                  ),
                ),
              ),
          ] else if (!running && (work?.state != 'finished' || setups.isEmpty))
            below(_standing(context)),
          // Each of several has its own line at the end of its turn, where its
          // going away moves nothing that is read.
          if (running && !idle && chat.together.contains(id))
            below(
              WorkingLine(
                work!.began,
                about: taskName(turn),
                onStop: () => onControl(work, WorkControl.stop),
              ),
              key: Key('task-line-${work.workId}'),
            ),
          for (final receipt in chat.simulations)
            if (receipt.messageId == id)
              below(SimulatedReceipt(receipt: receipt)),
          for (final setup in setups)
            below(
              ToolRecord(
                key: ValueKey((
                  chat._latest?.authorityGeneration,
                  setup.questionId,
                )),
                setup: setup,
                unavailable: idle || !chat.toolsTrusted,
                resting: chat.toolBusy.contains(setup.questionId),
                lost: chat.toolLost.contains(setup.questionId),
                onRemove: () => onRemoveTool(setup),
              ),
            ),
          // While the answer is written its words would push them down.
          if (!running)
            for (final schedule in schedules)
              below(
                ScheduleCard(
                  key: ValueKey(schedule.id),
                  schedule: schedule,
                  place: schedules.map((one) => one.id).join(','),
                  free: free,
                  resting: chat.scheduleBusy.contains(schedule.id),
                  error: scheduleError(t, chat.scheduleErrors[schedule.id]),
                  onControl: (control) => onSchedule?.call(schedule, control),
                ),
                gap: 16,
              ),
          if (!running)
            for (final way in ways)
              below(
                WayCard(
                  key: ValueKey(way.id),
                  way: way,
                  place: ways.map((one) => one.id).join(','),
                  resting: chat.wayBusy.contains(way.id),
                  error: wayError(t, chat.wayErrors[way.id]),
                  onControl: (way, control, {how}) async =>
                      await onWay?.call(way, control, how: how) ?? false,
                  onEdit: () => onEditWay?.call(way),
                ),
                gap: 16,
              ),
          if (!running)
            for (final note in chat.memory ?? const <Memory>[])
              if (note.messageId == id)
                below(
                  MemoryNote(
                    key: ValueKey(note.id),
                    note: note,
                    onForget: onForgetNote,
                  ),
                  gap: 12,
                ),
        ],
      ),
    );
  }

  /// The files Sandy made: each as a card, or sorted as one set.
  List<Widget> _cards(BuildContext context, List<MadeFile> files) {
    final t = AppLocalizations.of(context);
    final id = turn.messageId;
    final folded = files.length > _filesShown && !chat.unfolded.contains(id);
    final save = onSave;
    if (files.any((file) => file.folder.isNotEmpty)) {
      return [
        FolderSet(
          files: files,
          isOpen: (folder) => chat.unfolded.contains(('folder', id, folder)),
          onFolder: (folder) => onUnfold(('folder', id, folder)),
          onOpen: onOpen,
          onReveal: onReveal,
          onAll: onAll,
          changesOpen: (file) =>
              chat.unfolded.contains(('changes', file.fileId)),
          onChanges: (file) => onUnfold(('changes', file.fileId)),
          onSave: save,
          onShow: onShow,
          kept: (file) => chat.kept[file?.fileId ?? id],
          saving: (file) => chat.saving.contains(file?.fileId ?? id),
          // What the chat shows, above the box.
          room: room - 150,
          listOpen: chat.unfolded.contains(('list', id)),
          onList: () => onUnfold(('list', id)),
        ),
      ];
    }
    return [
      if (files.length > 1)
        AllFiles(
          count: files.length,
          onOpen: onAll,
          onSave: save == null ? null : () => save(null),
          onShow: onShow,
          kept: chat.kept[id],
          saving: chat.saving.contains(id),
        ),
      for (final file in folded ? files.take(1) : files)
        FileCard(
          key: ValueKey(file.fileId),
          file: file,
          hasPicture: Chat.hasPicture(file),
          // In a low window the page gives way, so that the name and Open are
          // seen with it. What is taken off is the box and the slip.
          pageHeight: (room - 420).clamp(104, 360),
          picture: chat.pictures[file.fileId],
          onOpen: () => onOpen(file),
          onReveal: () => onReveal(file),
          onShare: onShareFile == null ? null : (at) => onShareFile!(file, at),
          changesOpen: chat.unfolded.contains(('changes', file.fileId)),
          onChanges: () => onUnfold(('changes', file.fileId)),
          onSave: save == null ? null : () => save(file),
          onShow: onShow,
          kept: chat.kept[file.fileId],
          saving: chat.saving.contains(file.fileId),
          // Said once for a set, above its cards.
          saysOpenOnlyLooks: files.length == 1,
        ),
      if (files.length > _filesShown)
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: TextButton(
            key: Key('all-files-$id'),
            onPressed: () => onUnfold(id),
            child: Text(folded ? t.moreFiles(files.length - 1) : t.fewerFiles),
          ),
        ),
    ];
  }

  /// Where a job stands that has no answer and is not being worked on.
  Widget _standing(BuildContext context) {
    final t = AppLocalizations.of(context);
    final work = turn.work;
    if (work == null) {
      return WorkLine(t.workPending);
    }
    final stop = ('stop', t.stopWork, () => onControl(work, WorkControl.stop));
    // A guest message is one plain text part.
    final again = (
      'again',
      t.guestPutBack,
      () => onAgain?.call(
        [
          for (final part in turn.parts)
            if (part case {'text': final String words}) words,
        ].join(),
      ),
    );
    final place = [
      work.revision,
      for (final q in work.questions) q.questionId,
    ].join(' ');
    // It has not begun, so this takes back the message, not the running work.
    final cancel = ('stop', t.cancelMessage, stop.$3);
    WorkStep retry() =>
        ('retry', t.retry, () => onControl(work, WorkControl.resume));
    return switch (work.state) {
      'pending' => WorkLine(
        chat.together.contains(turn.messageId)
            ? taskStatus(context, chat, turn)
            : t.workPending,
        steps: [cancel],
      ),
      'pending_inputs' => WorkLine(t.workPendingInputs, steps: [cancel]),
      'interrupted' => WorkLine(t.workInterrupted, steps: [stop]),
      // The program never resumes or repeats a guest message.
      'paused' || 'needs_review' when work.guest => WorkLine(
        t.guestFailed,
        attention: true,
        steps: [again],
      ),
      'paused' => WorkLine(
        t.workPaused,
        steps: [
          ('resume', t.resume, () => onControl(work, WorkControl.resume)),
          stop,
        ],
      ),
      // The program hands files over only at the finish, and throws away what a
      // stopped job made.
      'stopped' => WorkLine(
        work.steps.any(_madeFile) ? t.workStoppedFiles : t.workStopped,
      ),
      'finished' => WorkLine(t.workFinished),
      // Where "Sandy is thinking" stands otherwise, one card a question.
      'needs_permission' => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          for (final (i, asked) in work.questions.indexed)
            Padding(
              key: ValueKey(asked.questionId),
              padding: EdgeInsets.only(top: i == 0 ? 0 : 16),
              child: KeyedSubtree(
                key: i == 0 ? questionKey : null,
                child: switch (asked) {
                  Question() => QuestionCard(
                    question: asked,
                    place: place,
                    resting: chat.answering.contains(asked.questionId),
                    lost: chat.lost.contains(asked.questionId),
                    onAnswer: (yes) => onAnswer(work, asked, yes),
                  ),
                  ConnectQuestion() => ServiceQuestion(
                    question: asked,
                    services: services,
                    resting: chat.answering.contains(asked.questionId),
                    lost: chat.lost.contains(asked.questionId),
                    onSkip: () => onAnswer(work, asked, false),
                  ),
                  SendQuestion() => SimulatedQuestion(
                    key: ValueKey((
                      chat._latest?.authorityGeneration,
                      work.workId,
                    )),
                    question: asked,
                    place: place,
                    held: chat.sendHeld,
                    resting: chat.answering.contains(asked.questionId),
                    lost: chat.lost.contains(asked.questionId),
                    onAnswer: (yes) => onAnswer(work, asked, yes),
                    onRevise: (text) => onRevise(work, asked, text),
                  ),
                  ToolQuestion() => ToolConsent(
                    key: ValueKey(chat._latest?.authorityGeneration),
                    question: asked,
                    computer: computer,
                    place: place,
                    unavailable: idle || !chat.toolsTrusted,
                    resting: chat.answering.contains(work.answerKey(asked)),
                    lost: chat.lost.contains(work.answerKey(asked)),
                    onAnswer: (yes) => onAnswer(work, asked, yes),
                  ),
                },
              ),
            ),
          const SizedBox(height: 4),
          WorkLine(t.waitingAnswer, steps: [stop], quiet: true),
        ],
      ),
      _ => WorkLine(
        _trouble(context, work),
        attention: true,
        // The card that connects stands below, with its own button.
        steps: switch (work.trouble) {
          Trouble.needsBrain || Trouble.signedOut => [stop],
          // Retry can check a listed account again, never a withdrawn plan.
          Trouble.billingUnknown when !(chat.brain?.canRecheckCost ?? false) =>
            [stop],
          Trouble.limit when work.until != null => [
            if (onUsage case final usage?) ('usage', t.seeUsage, usage),
            retry(),
            stop,
          ],
          _ => [retry(), stop],
        },
      ),
    };
  }

  /// Whether a file came of this step. A program that ended with an error can
  /// have made one too.
  static bool _madeFile(DoneStep step) => switch (step.what) {
    Doing(kind: ToolKind.write) => !step.failed,
    Doing(kind: ToolKind.run, :final file) => file != null,
    _ => false,
  };

  String _trouble(BuildContext context, WorkItem work) {
    final t = AppLocalizations.of(context);
    final until = work.until;
    String say(String now, String Function(String) later) =>
        until == null ? now : later(whenWords(context, until));
    return switch (work.trouble) {
      Trouble.needsBrain => t.troubleNeedsBrain,
      Trouble.signedOut => t.troubleSignedOut,
      Trouble.limit when free => say(
        t.troubleLimitFree,
        t.troubleLimitFreeUntil,
      ),
      Trouble.limit => say(t.troubleLimit, t.troubleLimitUntil),
      Trouble.minuteLimit => say(t.troubleMinute, t.troubleMinuteUntil),
      Trouble.busy => say(t.troubleBusy, t.troubleBusyUntil),
      Trouble.noModel => say(t.troubleNoModel, t.troubleNoModelUntil),
      Trouble.noCredit => t.troubleNoCredit,
      Trouble.billingUnknown => t.troubleBillingUnknown,
      Trouble.blocked => t.troubleBlocked,
      Trouble.charged => t.problemCharged,
      Trouble.offline => free ? t.troubleOfflineFree : t.troubleOffline,
      Trouble.tooLong => t.troubleTooLong,
      Trouble.broken || null => t.troubleBroken,
    };
  }
}

/// The pages an answer stands on. A press opens one in the browser.
class _Sources extends StatelessWidget {
  const _Sources(this.sources, this.onOpen);
  final List<Source> sources;
  final ValueChanged<Uri>? onOpen;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final muted = text.bodySmall!.copyWith(color: c.muted);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(AppLocalizations.of(context).sources, style: muted),
        const SizedBox(height: 4),
        for (final source in sources) ...[
          const Divider(),
          _row(context, source, muted),
        ],
        const Divider(),
      ],
    );
  }

  Widget _row(BuildContext context, Source source, TextStyle muted) {
    final c = SandyColors.of(context);
    final address = Uri.tryParse(source.address);
    final open = onOpen;
    // Only a web page goes to the browser.
    final press = open == null || address?.scheme != 'https'
        ? null
        : () => open(address!);
    return Semantics(
      link: press != null,
      child: InkWell(
        onTap: press,
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 8, horizontal: 4),
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      source.title.isEmpty ? source.site : source.title,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                      style: Theme.of(context).textTheme.bodyMedium,
                    ),
                    Text(source.site, style: muted),
                  ],
                ),
              ),
              if (press != null) ...[
                const SizedBox(width: 12),
                Icon(Icons.open_in_new, size: 20, color: c.accent),
              ],
            ],
          ),
        ),
      ),
    );
  }
}

/// What a sent message says. One that cannot be read says nothing.
Content said(ChatEntry turn) {
  try {
    return Content.fromParts(turn.parts);
  } catch (_) {
    return const Content();
  }
}

/// The name of the folder on this computer for the files of one answer: the
/// person's own first words, below a part of its own for each message.
String folderFor(ChatEntry turn) {
  final words = said(turn)
      .spelled((_) => '')
      .text
      .replaceAll(RegExp(r'[^\p{L}\p{M}\p{N}-]+', unicode: true), ' ')
      .trim();
  var name = String.fromCharCodes(words.runes.take(40));
  // Not in the middle of a word, unless the first one is longer than that.
  final rest = words.substring(name.length);
  if (rest.isNotEmpty && !rest.startsWith(' ')) {
    final end = name.lastIndexOf(' ');
    if (end > 0) name = name.substring(0, end);
  }
  name = name.trim();
  final own = '${sha256.convert(utf8.encode(turn.messageId))}'.substring(0, 8);
  return '$own/${name.isEmpty ? 'Sandy' : name}';
}

/// The request as it was written, with the names of its files.
class RequestBubble extends StatelessWidget {
  const RequestBubble(
    this.content, {
    super.key,
    required this.names,
    required this.all,
    required this.onAll,
    this.onOpen,
  });
  final Content content;

  /// What the files are called that Sandy made and that went along.
  final Map<String, String> names;

  /// Whether a long list of files is shown whole, and how it is asked to be.
  final bool all;
  final VoidCallback onAll;

  /// Opens a file that the person gave. Null while the program does not have it.
  final ValueChanged<Ref>? onOpen;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final words = content.spelled((_) => '');
    final files = [
      for (final ref in [...content.refs, ...content.files])
        if (ref.kind == 'attachment')
          (ref.label, onOpen == null ? null : () => onOpen!(ref))
        else if (ref.target == 'result')
          if (names[ref.id] case final name?) (name, null),
    ];
    final folded = files.length > _filesShown && !all;
    return LayoutBuilder(
      builder: (context, room) => Align(
        alignment: AlignmentDirectional.centerEnd,
        child: Container(
          constraints: BoxConstraints(maxWidth: room.maxWidth * .76),
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
          decoration: BoxDecoration(
            color: c.docket,
            borderRadius: BorderRadius.circular(16),
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (files.isNotEmpty)
                Padding(
                  padding: const EdgeInsets.only(bottom: 6),
                  child: Wrap(
                    spacing: 8,
                    runSpacing: 4,
                    children: [
                      for (final (name, open) in folded ? files.take(1) : files)
                        InkWell(
                          onTap: open,
                          child: Text(
                            name,
                            style: text.bodySmall!.copyWith(
                              color: open == null ? c.ink2 : c.accent,
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              if (files.length > _filesShown)
                TextButton(
                  onPressed: onAll,
                  child: Text(
                    folded
                        ? AppLocalizations.of(context)
                              .moreFiles(files.length - 1)
                        : AppLocalizations.of(context).fewerFiles,
                  ),
                ),
              if (words.text.trim().isNotEmpty)
                SelectableText.rich(
                  markedText(words.text, words.marks, c),
                  style: text.bodyLarge,
                ),
            ],
          ),
        ),
      ),
    );
  }
}
