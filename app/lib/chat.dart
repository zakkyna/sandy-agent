/// The chat of General: each message and, under it, what Sandy did about it.
library;

import 'dart:async';
import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'composer.dart' show markedText;
import 'computer.dart';
import 'draft.dart';
import 'files.dart' show fileIcon;
import 'l10n/app_localizations.dart';
import 'question.dart';
import 'result.dart';
import 'theme.dart';
import 'work.dart';

/// One file of a result: its ID and version.
typedef Version = (String, String);

/// One message with what belongs to it.
class Turn {
  Turn(this.message);
  final SentMessage message;
  SandyReply? reply;

  /// The newest file made for this message.
  ResultCard? card;

  /// A file made for it that a newer one has replaced.
  ResultCard? earlier;
  WorkItem? work;
  SandyQuestion? question;

  /// Sent, and nothing has come of it yet.
  bool running = false;

  bool get empty =>
      reply == null &&
      card == null &&
      earlier == null &&
      work == null &&
      question == null;
}

/// What the program says General holds, with the older versions and the page
/// pictures it has been asked for.
class Chat extends ChangeNotifier {
  Chat(this.host);
  final HostClient? host;
  OverviewReply? view;
  final pages = <Version, ImageProvider>{};
  final _older = <Version, ResultCard>{};
  final _asked = <(bool, Version)>{};
  bool _disposed = false;

  void take(OverviewReply next) {
    view = next;
    for (final card in next.results) {
      if (card.workId.isEmpty) continue;
      _fetchPage(card);
      for (final version in card.olderVersions) {
        _fetchOlder((card.id, version));
        if (_older[(card.id, version)] case final older?) _fetchPage(older);
      }
    }
    notifyListeners();
  }

  /// Asks once. A lost reply is asked again with the next news.
  Future<void> _fetch((bool, Version) what, Future<void> Function() ask) async {
    if (host == null || !_asked.add(what)) return;
    try {
      await ask();
      if (!_disposed) notifyListeners();
    } on Exception {
      _asked.remove(what);
    }
  }

  void _fetchPage(ResultCard card) {
    final at = (card.id, card.version);
    _fetch((true, at), () async {
      final bytes = await readWhole(host!, at.$1, at.$2, page: card.shownPage);
      // No bytes at all reads as a picture that is not available.
      pages[at] = MemoryImage(bytes ?? Uint8List(0));
    });
  }

  void _fetchOlder(Version at) => _fetch((false, at), () async {
    final reply = await host!.exchange(
      openResult(resultId: at.$1, version: at.$2),
    );
    if (reply is! ResultReply) return;
    _older[at] = reply.card;
    _fetchPage(reply.card);
  });

  /// Every version of the file that this one is a version of, newest first.
  List<ResultCard> versionsOf(String resultId) => [
    for (final card in {
      for (final card in [..._older.values, ...?view?.results])
        (card.id, card.version): card,
    }.values)
      if (card.id == resultId) card,
  ]..sort((a, b) => _number(b) - _number(a));

  /// Oldest first.
  List<Turn> get turns {
    final view = this.view;
    if (view == null) return const [];
    final works = {for (final work in view.work) work.workId: work};
    ResultCard? newest(Iterable<ResultCard> cards, String messageId) =>
        (cards.where((c) => c.messageId == messageId).toList()
              ..sort((a, b) => _number(b) - _number(a)))
            .firstOrNull;
    // A draft of a version that is still being made is not shown.
    final shown = view.results.where(
      (card) => card.current || !_active(works[card.workId]),
    );
    final turns = [
      for (final message in view.messages)
        Turn(message)
          ..reply = view.replies
              .where((r) => r.messageId == message.messageId)
              .firstOrNull
          ..card = newest(shown, message.messageId)
          ..earlier = newest(shown, message.messageId) == null
              ? newest(_older.values, message.messageId)
              : null
          ..work = view.work
              .where((w) => w.messageId == message.messageId)
              .firstOrNull
          ..question = view.questions
              .where((q) => q.messageId == message.messageId)
              .lastOrNull,
    ];
    final last = turns.lastOrNull;
    if (last != null && (last.empty || last.reply != null)) {
      // What an earlier message left open is answered here, where the person
      // looks. Under an answer only a question moves.
      final open = turns.reversed
          .where(
            (t) =>
                t != last &&
                (t.question != null || last.empty && _open(t.work)),
          )
          .firstOrNull;
      if (open == null) {
        last.running = last.empty;
      } else {
        last
          ..work = open.work
          ..question = open.question;
        open
          ..work = null
          ..question = null;
      }
    }
    return turns;
  }

  /// A newer version of the file of [card] is being made.
  bool renewing(ResultCard card) =>
      card.current &&
      (view?.work.any((w) => w.workId == card.workId && _active(w)) ?? false);

  static bool _active(WorkItem? work) =>
      work != null && WorkState.of(work.state).active;

  static bool _open(WorkItem? work) =>
      work != null &&
      (_active(work) || WorkState.of(work.state) == WorkState.paused);

  static int _number(ResultCard card) => int.tryParse(card.version) ?? 0;

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}

/// A result of the program as the result views show it.
ResultView resultView(ResultCard card) {
  final width = card.pageWidth, height = card.pageHeight;
  return ResultView(
    id: card.id,
    version: int.tryParse(card.version) ?? 1,
    title: card.title,
    state: switch (card.state) {
      CardState.checked => ResultState.checked,
      CardState.incomplete => ResultState.incomplete,
      CardState.outdated => ResultState.outdated,
      CardState.changedOutside => ResultState.changedOutside,
    },
    source: card.sourceName,
    items: card.items,
    total: card.total,
    pageRatio: width == null || height == null ? 842 / 595 : height / width,
    pages: card.pages,
    shownPage: card.shownPage,
    cut: card.cut,
    changes: [
      for (final change in card.changes)
        Change(
          change.name,
          change.before,
          change.after,
          // A change on another page has no place on this picture.
          at: switch (change.at) {
            [final l, final t, final r, final b]
                when change.page == card.shownPage =>
              Rect.fromLTRB(l, t, r, b),
            _ => null,
          },
        ),
    ],
    checks: [
      // What is only stated was not checked, so no line claims it.
      for (final check in card.checks)
        if (check.outcome != CheckOutcome.stated)
          Check(
            check.name,
            switch (check.outcome) {
              CheckOutcome.pass => CheckState.passed,
              CheckOutcome.fail => CheckState.failed,
              _ => CheckState.notRun,
            },
            expected: check.expected,
            found: check.found,
          ),
    ],
  );
}

/// The sentence for an answer the program gave without doing the work.
String replyWords(AppLocalizations t, SandyReply reply) => switch (reply.code) {
  SandyReplyCode.needsFile => t.replyNeedsFile,
  SandyReplyCode.cannotDoYet when reply.can.isNotEmpty => t.replyCannot,
  SandyReplyCode.cannotDoYet =>
    reply.name == null ? t.replyCannotNoFile : t.replyCannotHere,
  SandyReplyCode.oneFileOnly => t.replyOneFile,
  SandyReplyCode.fileUnclear => switch (reply.reason) {
    'unsupported_format' => t.replyFileUnreadable(reply.name ?? ''),
    'uncertain_currency' => t.replyFileCurrency(reply.name ?? ''),
    'total_in_file' => t.replyTotalDiffers(reply.stated ?? '', reply.sum ?? ''),
    'no_line_totals' => t.replyNoLineTotals,
    'several_months' => t.replySeveralMonths,
    'unprintable_name' => t.replyUnprintable(
      reply.item ?? '',
      reply.name ?? '',
    ),
    _ => t.replyFileUnclear(reply.name ?? ''),
  },
  SandyReplyCode.whichFile => t.replyWhichFile,
  SandyReplyCode.listStopped => t.replyListStopped,
  SandyReplyCode.whatToDo => t.replyWhatToDo(reply.name ?? ''),
  SandyReplyCode.already => t.replyAlready(
    reply.name ?? '',
    reply.amount ?? '',
  ),
  SandyReplyCode.alreadyMade => t.replyAlreadyMade(reply.name ?? ''),
  SandyReplyCode.stillAsking => t.replyStillAsking,
  SandyReplyCode.other => t.replyOther,
};

String questionWords(AppLocalizations t, SandyQuestion question) =>
    switch (question.code) {
      'missing_product' => t.askMissing(question.named),
      'duplicate_name' => t.askWhich(question.named),
      'unclear_amount' => t.askAmount,
      'uncertain_currency' => t.askCurrency,
      'unclear_base' => t.askBase(question.named),
      'unclear_target' => t.askTarget,
      'rounding_needed' => t.askRounding,
      _ => t.askChange,
    };

/// One message as a bubble, with Sandy's side of it below.
class ChatTurn extends StatelessWidget {
  const ChatTurn({
    super.key,
    required this.turn,
    required this.chat,
    required this.onSentence,
    required this.onAddFile,
    required this.onChoose,
    required this.onOffer,
    required this.onOpen,
    required this.onRevise,
    required this.onVersions,
    required this.onAnswer,
    required this.answering,
    required this.onStop,
    required this.onResume,
  });
  final Turn turn;
  final Chat chat;

  /// Puts a sentence that works today into the box, to be changed first.
  final ValueChanged<String> onSentence;

  /// Opens the choice of a file. Null where there is none to open.
  final VoidCallback? onAddFile;

  /// Sends the message again, now about one file. Null once something newer
  /// was sent, so that one change is never made twice.
  final ValueChanged<FileChoice>? onChoose;

  /// Sends the sentence Sandy offers, with the files of this message if it had
  /// any. Null like [onChoose].
  final ValueChanged<String>? onOffer;
  final ValueChanged<ResultCard> onOpen;
  final ValueChanged<ResultCard> onRevise;

  /// Opens the versions of a file at this one.
  final ValueChanged<ResultCard> onVersions;
  final void Function(SandyQuestion question, String choiceId) onAnswer;

  /// Questions whose answer is on its way.
  final Set<String> answering;
  final ValueChanged<WorkItem> onStop;
  final ValueChanged<WorkItem> onResume;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final work = turn.work;
    final state = work == null ? null : WorkState.of(work.state);
    final card = turn.card;
    final earlier = turn.earlier;
    final question = turn.question;
    return Padding(
      padding: const EdgeInsets.only(top: 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          RequestBubble(_said(turn.message), chat),
          if (turn.reply case final reply?) ..._reply(context, reply),
          if (turn.running)
            const Padding(
              padding: EdgeInsets.only(top: 12),
              child: WorkLine(state: WorkState.running),
            ),
          // A question says itself that the work waits.
          if (state != null &&
              state != WorkState.finished &&
              (state != WorkState.waiting || question == null))
            Padding(
              padding: const EdgeInsets.only(top: 12),
              child: WorkLine(
                state: state,
                onStop: state.active ? () => onStop(work!) : null,
                onResume: () => onResume(work!),
              ),
            ),
          if (question != null)
            Padding(
              padding: const EdgeInsets.only(top: 12),
              child: QuestionCard(
                sending: answering.contains(question.questionId),
                onAnswer: (answer) => onAnswer(question, answer.choice),
                question: QuestionView(
                  id: question.questionId,
                  text: questionWords(t, question),
                  choices: [
                    for (final choice in question.choices)
                      Choice(choice.choiceId, _choice(t, question, choice)),
                  ],
                ),
              ),
            ),
          if (card != null && chat.renewing(card))
            Padding(
              padding: const EdgeInsets.only(top: 16),
              child: Text(
                t.newVersionComing,
                style: text.bodyMedium!.copyWith(color: c.ink2),
              ),
            ),
          if (card != null)
            Padding(
              padding: const EdgeInsets.only(top: 16),
              child: ResultSheet(
                key: ValueKey((card.id, card.version)),
                result: resultView(card),
                page: chat.pages[(card.id, card.version)],
                onOpen: () => onOpen(card),
                onRevise: card.current ? () => onRevise(card) : null,
              ),
            ),
          if (earlier != null) ...[
            Padding(
              padding: const EdgeInsets.only(top: 16),
              child: Text(
                earlier.state == CardState.incomplete
                    ? t.notAllChecked
                    : resultSentence(t, resultView(earlier)),
                style: text.titleMedium!.copyWith(color: c.ink2),
              ),
            ),
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: TextButton(
                key: const Key('previous-version'),
                // In line with the sentence above it.
                style: TextButton.styleFrom(padding: EdgeInsets.zero),
                onPressed: () => onVersions(earlier),
                child: Text(t.previousVersion),
              ),
            ),
          ],
        ],
      ),
    );
  }

  /// Name and price. Items that read the same in both are told apart by which
  /// comes first, as no list on the screen has line numbers.
  String _choice(
    AppLocalizations t,
    SandyQuestion question,
    QuestionChoice choice,
  ) {
    final alike = [
      for (final other in question.choices)
        if (other.name == choice.name && other.amount == choice.amount) other,
    ];
    return question.code == 'duplicate_name' && alike.length > 1
        ? t.nthItem('${alike.indexOf(choice) + 1}', choice.name)
        : '${choice.name}, ${choice.amount}';
  }

  /// Two files that read the same are told apart by their order, which is the
  /// newest first.
  String _fileLabel(AppLocalizations t, List<FileChoice> files, int i) {
    String label(FileChoice file) => '${file.title}, ${file.name}';
    final mine = label(files[i]);
    if (files.where((file) => label(file) == mine).length == 1) return mine;
    final newer = files.take(i).where((file) => label(file) == mine).length;
    return newer == 0 ? t.newestFile(mine) : t.olderFile(mine, newer);
  }

  List<Widget> _reply(BuildContext context, SandyReply reply) {
    final t = AppLocalizations.of(context);
    final text = Theme.of(context).textTheme;
    Widget press(String label, VoidCallback run) => Padding(
      padding: const EdgeInsets.only(top: 8),
      child: OutlinedButton(onPressed: run, child: Text(label)),
    );
    return [
          Padding(
            padding: const EdgeInsets.only(top: 12),
            child: Text(
              replyWords(t, reply),
              key: const Key('reply'),
              style: text.bodyLarge,
            ),
          ),
          if (onOffer case final offer?
              when reply.code == SandyReplyCode.whatToDo ||
                  reply.can.contains('list_from_file'))
            press(
              t.sentenceFromFile(reply.name ?? ''),
              () => offer(t.sentenceFromFile(reply.name ?? '')),
            ),
          // Not sent at once: the amount is only a suggestion.
          if (reply.can.contains('change_amount'))
            press(
              t.sentenceChange(reply.name ?? '', reply.amount ?? ''),
              () => onSentence(
                t.sentenceChange(reply.name ?? '', reply.amount ?? ''),
              ),
            ),
          if (onAddFile case final add?
              when reply.code == SandyReplyCode.cannotDoYet &&
                  reply.can.isEmpty &&
                  reply.name == null)
            press(t.attach, add),
          if (onChoose case final choose?)
            for (final (i, choice) in reply.choices.indexed)
              press(_fileLabel(t, reply.choices, i), () => choose(choice)),
        ]
        .map(
          (w) => Align(alignment: AlignmentDirectional.centerStart, child: w),
        )
        .toList();
  }
}

/// What a sent message says. One that cannot be read says nothing.
Content _said(SentMessage message) {
  try {
    return Content.fromParts(message.parts);
  } catch (_) {
    return const Content();
  }
}

/// The request as it was written, with the names of its files.
class RequestBubble extends StatelessWidget {
  const RequestBubble(this.content, this.chat, {super.key});
  final Content content;
  final Chat chat;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final words = content.spelled((_) => '');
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
            for (final ref in [...content.refs, ...content.files])
              if (ref.kind == 'attachment')
                item(fileIcon(ref.label), ref.label)
              else if (ref.target == 'result')
                for (final card in chat.versionsOf(ref.id).take(1))
                  item(Icons.edit_outlined, t.aboutFile(card.title)),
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
