/// The chat of General: each message and, under it, what Sandy did about it.
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'composer.dart' show markedText;
import 'computer.dart';
import 'draft.dart';
import 'files.dart' show fileIcon;
import 'l10n/app_localizations.dart';
import 'markdown.dart';
import 'ports.dart';
import 'result.dart';
import 'theme.dart';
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

  /// Null until the program has said.
  Brain? brain;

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

  void take(ChatReply next) {
    turns = next.turns;
    brain = next.brain;
    for (final turn in turns) {
      for (final file in turn.reply?.files ?? const <MadeFile>[]) {
        if (hasPicture(file)) {
          _fetch(file.fileId, file.pages == null ? null : 1);
        }
      }
    }
    notifyListeners();
  }

  /// Whether the card of this file shows a picture.
  static bool hasPicture(MadeFile file) =>
      file.pages != null || _shownTypes.contains(file.mediaType);

  /// Opens up [what], or folds it again.
  void toggle(Object what) {
    if (!unfolded.remove(what)) unfolded.add(what);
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

/// One line about what Sandy does now, in the app's words.
String doingWords(AppLocalizations t, Doing? doing) => switch (doing) {
  null => t.doingThinking,
  Doing(kind: ToolKind.read, :final count?) => t.doingRead(t.fileCount(count)),
  Doing(kind: ToolKind.read, :final file?) => t.doingRead(file),
  Doing(kind: ToolKind.read) => t.doingLook,
  Doing(kind: ToolKind.write, :final file?) => t.doingWrite(file),
  Doing(kind: ToolKind.write) => t.doingWriteFile,
  Doing(kind: ToolKind.run) => t.doingRun,
};

/// What Sandy did, from the program's journal and never from the answer.
String didWords(AppLocalizations t, List<Did> did) {
  // More than three are a number; the cards name them.
  String names(List<String> files) =>
      files.length > 3 ? t.fileCount(files.length) : _joined(t, files);
  String ran(int times) => times == 1 ? t.didRunOnce : t.didRun(times);
  String done(Did entry) => switch (entry.kind) {
    ToolKind.read when entry.files.isEmpty => t.didLook,
    ToolKind.read => t.didRead(names(entry.files)),
    ToolKind.write when entry.files.isEmpty => t.didWriteFile,
    ToolKind.write => t.didWrite(names(entry.files)),
    ToolKind.run when entry.files.isEmpty => ran(entry.times),
    ToolKind.run => t.didRunMade(ran(entry.times), names(entry.files)),
  };
  final parts = [
    for (final entry in did)
      [
        // Nothing opened is not "looked at your files" beside what would not.
        if (entry.files.isNotEmpty || entry.unread.isEmpty) done(entry),
        if (entry.unread.isNotEmpty) t.didNotOpen(entry.unread.length),
      ].join(', '),
  ];
  return '${t.didLine(parts.isEmpty ? t.didOnlyAnswer : _joined(t, parts))}. '
      '${t.didSentNothing}';
}

/// "A, B and C" in the person's language.
String _joined(AppLocalizations t, List<String> items) => items.length < 2
    ? items.join()
    : t.listLast(items.sublist(0, items.length - 1).join(', '), items.last);

/// One message as a bubble, with Sandy's side of it below.
class ChatTurn extends StatelessWidget {
  const ChatTurn({
    super.key,
    required this.turn,
    required this.chat,
    required this.onOpen,
    required this.onReveal,
    required this.onSave,
    required this.onShow,
    required this.onControl,
    required this.onUsage,
    required this.onUnfold,
    required this.onAll,
    required this.room,
    this.free = false,
    this.answerKey,
  });
  final ChatEntry turn;
  final Chat chat;

  /// The height the chat and the box share, by which cards are sized.
  final double room;
  final ValueChanged<MadeFile> onOpen;
  final ValueChanged<MadeFile> onReveal;

  /// Saves one file, or with null all files of the answer. Null where nothing
  /// can be saved.
  final ValueChanged<MadeFile?>? onSave;

  /// Shows a saved place in its folder.
  final ValueChanged<String> onShow;
  final void Function(WorkItem work, WorkControl control) onControl;

  /// Asked for where something folded is pressed, named as in [Chat.unfolded].
  final ValueChanged<Object> onUnfold;

  /// Asked for where all files of the answer go onto this computer.
  final VoidCallback onAll;

  /// Put on the start of the answer, to open the chat there.
  final Key? answerKey;

  /// Null where no page can be opened.
  final VoidCallback? onUsage;

  /// The free models are the way in use, so the words are theirs.
  final bool free;

  @override
  Widget build(BuildContext context) {
    final reply = turn.reply;
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final t = AppLocalizations.of(context);
    final files = reply?.files ?? const <MadeFile>[];
    final id = turn.messageId;
    final inFolders = files.any((file) => file.folder.isNotEmpty);
    final folded = files.length > _filesShown && !chat.unfolded.contains(id);
    final save = onSave;
    Widget below(Widget child, [double gap = 12]) => Padding(
      padding: EdgeInsets.only(top: gap),
      child: child,
    );
    return Padding(
      padding: const EdgeInsets.only(top: 24),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          RequestBubble(
            _said(turn),
            all: chat.unfolded.contains(('said', id)),
            onAll: () => onUnfold(('said', id)),
          ),
          if (reply != null) ...[
            SizedBox(key: answerKey),
            if (reply.text.trim().isNotEmpty || reply.files.isNotEmpty)
              below(
                AnswerText(
                  reply.text,
                  files: [
                    if (inFolders)
                      FolderSet(
                        files: files,
                        isOpen: (folder) =>
                            chat.unfolded.contains(('folder', id, folder)),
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
                        saving: (file) =>
                            chat.saving.contains(file?.fileId ?? id),
                        // What the chat shows, above the box.
                        room: room - 150,
                        listOpen: chat.unfolded.contains(('list', id)),
                        onList: () => onUnfold(('list', id)),
                      )
                    else ...[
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
                          // In a low window the page gives way, so that the
                          // name and Open are seen with the first sentence.
                          // What is taken off is the box and that sentence
                          // and the slip.
                          pageHeight: (room - 420).clamp(104, 360),
                          picture: chat.pictures[file.fileId],
                          onOpen: () => onOpen(file),
                          onReveal: () => onReveal(file),
                          changesOpen: chat.unfolded.contains((
                            'changes',
                            file.fileId,
                          )),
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
                            child: Text(
                              folded
                                  ? t.moreFiles(files.length - 1)
                                  : t.fewerFiles,
                            ),
                          ),
                        ),
                    ],
                  ],
                ),
                16,
              ),
            if (reply.wordsMissing)
              below(Text(t.wordsMissing, style: text.bodyMedium)),
            if (reply.leftOut.isNotEmpty)
              below(
                Text(
                  t.leftOut(reply.leftOut.join(', ')),
                  style: text.bodyMedium,
                ),
              ),
            below(
              Text(
                didWords(t, reply.did),
                key: const Key('did'),
                style: text.bodySmall!.copyWith(color: c.muted),
              ),
            ),
          ] else
            below(_standing(context)),
        ],
      ),
    );
  }

  /// Where a job without an answer stands.
  Widget _standing(BuildContext context) {
    final t = AppLocalizations.of(context);
    final work = turn.work;
    if (work == null) {
      return WorkLine(t.workPending);
    }
    final stop = ('stop', t.stopWork, () => onControl(work, WorkControl.stop));
    WorkStep retry() =>
        ('retry', t.retry, () => onControl(work, WorkControl.resume));
    return switch (work.state) {
      'running' => WorkLine(
        doingWords(t, work.doing),
        live: true,
        steps: [stop],
      ),
      'pending' => WorkLine(t.workPending, steps: [stop]),
      'pending_inputs' => WorkLine(t.workPendingInputs, steps: [stop]),
      'interrupted' => WorkLine(t.workInterrupted, steps: [stop]),
      'paused' => WorkLine(
        t.workStopped,
        steps: [
          ('resume', t.resume, () => onControl(work, WorkControl.resume)),
          stop,
        ],
      ),
      'stopped' => WorkLine(t.workStopped),
      'finished' => WorkLine(t.workFinished),
      _ => WorkLine(
        _trouble(context, work),
        attention: true,
        // The card that connects stands below, with its own button.
        steps: switch (work.trouble) {
          Trouble.needsBrain || Trouble.signedOut => [stop],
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

  String _trouble(BuildContext context, WorkItem work) {
    final t = AppLocalizations.of(context);
    final until = work.until;
    String say(String now, String Function(String) later) =>
        until == null ? now : later(_when(context, until));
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
      Trouble.blocked => t.troubleBlocked,
      Trouble.charged => t.problemCharged,
      Trouble.offline => free ? t.troubleOfflineFree : t.troubleOffline,
      Trouble.tooLong => t.troubleTooLong,
      Trouble.broken || null => t.troubleBroken,
    };
  }

  /// The time, with the day when it is not today.
  static String _when(BuildContext context, DateTime at) {
    final language = Localizations.localeOf(context).languageCode;
    final now = DateTime.now();
    final today =
        at.year == now.year && at.month == now.month && at.day == now.day;
    final time = DateFormat.Hm(language).format(at);
    return today ? time : '${DateFormat.MMMd(language).format(at)}, $time';
  }
}

/// What a sent message says. One that cannot be read says nothing.
Content _said(ChatEntry turn) {
  try {
    return Content.fromParts(turn.parts);
  } catch (_) {
    return const Content();
  }
}

/// The name of the folder on this computer for the files of one answer: the
/// person's own first words, below a part of its own for each message.
String folderFor(ChatEntry turn) {
  final words = _said(turn)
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
    required this.all,
    required this.onAll,
  });
  final Content content;

  /// Whether a long list of files is shown whole, and how it is asked to be.
  final bool all;
  final VoidCallback onAll;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final words = content.spelled((_) => '');
    final files = [
      for (final ref in [...content.refs, ...content.files])
        if (ref.kind == 'attachment') ref,
    ];
    final folded = files.length > _filesShown && !all;
    Widget item(IconData icon, String name) => Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 20, color: c.ink2),
          const SizedBox(width: 8),
          Flexible(child: Text(name, style: text.bodyMedium)),
        ],
      ),
    );
    return Align(
      alignment: AlignmentDirectional.centerEnd,
      child: Container(
        constraints: const BoxConstraints(maxWidth: 480),
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
        decoration: BoxDecoration(
          color: c.docket,
          borderRadius: BorderRadius.circular(16),
        ),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            for (final ref in folded ? files.take(1) : files)
              item(fileIcon(ref.label), ref.label),
            if (files.length > _filesShown)
              TextButton(
                onPressed: onAll,
                child: Text(
                  folded
                      ? AppLocalizations.of(context).moreFiles(files.length - 1)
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
    );
  }
}
