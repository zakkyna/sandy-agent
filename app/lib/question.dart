/// The question before Sandy goes to the internet: what would leave, who would
/// get it, and one button for each answer.
library;

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/rendering.dart';
import 'package:intl/intl.dart' show NumberFormat;
import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'l10n/app_localizations.dart';
import 'result.dart' show Paper, TearLine;
import 'theme.dart';

/// A press that was meant for something else cannot answer a question that just
/// appeared, or moved, under it.
class PressDelay {
  PressDelay({this.onReady});

  final VoidCallback? onReady;
  Timer? _timer;
  bool ready = false;
  void wait() {
    _timer?.cancel();
    ready = false;
    _timer = Timer(const Duration(milliseconds: 500), () {
      ready = true;
      onReady?.call();
    });
  }

  void dispose() => _timer?.cancel();
}

ButtonStyle questionButtonStyle(BuildContext context) {
  final c = SandyColors.of(context);
  return TextButton.styleFrom(
    foregroundColor: c.ink,
    backgroundColor: c.docket,
    disabledForegroundColor: c.muted,
    disabledBackgroundColor: c.docket.withValues(alpha: .5),
    minimumSize: const Size(64, 48),
    padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
  );
}

/// How much of a long address is shown below the buttons before the rest is only
/// counted. What the site gets to read of it stands whole above them.
const _shownCharacters = 300;

class QuestionCard extends StatefulWidget {
  const QuestionCard({
    super.key,
    required this.question,
    required this.onAnswer,
    this.place = '',
    this.resting = false,
    this.lost = false,
  });
  final Question question;
  final ValueChanged<bool> onAnswer;

  /// Which questions stand together. When it changes, this card may have moved.
  final String place;

  /// An answer is on its way, or stored and not yet shown.
  final bool resting;

  /// The answer was not stored.
  final bool lost;

  @override
  State<QuestionCard> createState() => _QuestionCardState();
}

class _QuestionCardState extends State<QuestionCard> {
  late final _delay = PressDelay(onReady: () => setState(() {}));
  final _scope = GlobalKey();

  @override
  void initState() {
    super.initState();
    _delay.wait();
  }

  @override
  void didUpdateWidget(QuestionCard old) {
    super.didUpdateWidget(old);
    if (old.place != widget.place) _delay.wait();
  }

  @override
  void dispose() {
    _delay.dispose();
    super.dispose();
  }

  void _answer(bool yes) {
    if (_delay.ready) widget.onAnswer(yes);
  }

  /// Tab can arrive from below. Show the scope of consent with the focused
  /// answer and keep the answer clear of the floating scroll button.
  void _showScope(bool focused) {
    if (!focused) return;
    final button = FocusManager.instance.primaryFocus?.context
        ?.findRenderObject();
    final note = _scope.currentContext?.findRenderObject();
    final scroll = Scrollable.maybeOf(context)?.position;
    if (button == null || note == null || scroll == null) return;
    final view = RenderAbstractViewport.of(button);
    final start = view.getOffsetToReveal(note, 0).offset;
    final end = view.getOffsetToReveal(button, 1).offset;
    final top = view.getOffsetToReveal(button, 0).offset;
    final clear = math.min(top, end + kMinInteractiveDimension + 8);
    final target = math
        .max(clear, math.min(scroll.pixels, start))
        .clamp(scroll.minScrollExtent, scroll.maxScrollExtent);
    if (target != scroll.pixels) scroll.jumpTo(target);
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final muted = text.bodySmall!.copyWith(color: c.muted);
    final body = text.bodyMedium!.copyWith(color: c.ink2);
    final question = widget.question;

    Widget below(Widget child, [double gap = 12]) => Padding(
      padding: EdgeInsets.only(top: gap),
      child: child,
    );

    /// What leaves this computer stands on a slip of its own.
    Widget leaves(String label, List<Widget> words) => Container(
      padding: const EdgeInsets.fromLTRB(12, 8, 12, 10),
      decoration: BoxDecoration(
        color: c.docket,
        borderRadius: BorderRadius.circular(8),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(label, style: text.bodySmall!.copyWith(color: c.ink2)),
          const SizedBox(height: 2),
          ...words,
        ],
      ),
    );

    final (
      IconData icon,
      Widget title,
      List<Widget> about,
    ) = switch (question) {
      SearchQuestion(:final words, :final readers) => (
        Icons.search,
        Text(
          question.why == Why.private ? t.askPrivateTitle : t.askSearchTitle,
          style: text.titleMedium,
        ),
        [
          if (question.why == Why.private) below(Text(t.privateWhy)),
          below(
            leaves(t.searchWords, [
              Text(_cut(context, words), style: text.titleMedium),
            ]),
          ),
          // Private words may come from a file, so only the first question
          // can say that files stay.
          below(
            Text(
              [
                _goTo(t, readers),
                if (question.why == Why.first) t.filesStay,
              ].join(' '),
              style: body,
            ),
          ),
          if (question.why == Why.first)
            below(Text(t.askedOnce, key: _scope, style: body)),
        ],
      ),
      ChangeQuestion() => (
        Icons.edit_outlined,
        Text(
          t.askChange(serviceName(question.service)),
          style: text.titleMedium,
        ),
        [
          below(Text(question.act, style: text.bodyLarge), 8),
          if (question.sends.isNotEmpty)
            below(
              leaves(t.changeSends, [
                for (final part in question.sends) _Sent(part),
              ]),
            ),
          below(Text(question.site, style: muted), 8),
        ],
      ),
      AddressQuestion() => (
        Icons.public,
        _siteTitle(t.openPageAt(question.site), question.site, text),
        [
          below(
            Text(switch ((question.why, question.file)) {
              (Why.file, final file?) => t.standsIn(file),
              (Why.file, null) => t.standsInAFile,
              _ => t.composedBy,
            }),
            8,
          ),
          if (question.carries.isNotEmpty)
            below(
              leaves(t.siteReads, [
                for (final piece in question.carries)
                  Text(
                    piece,
                    style: text.bodyMedium!.copyWith(fontFamily: monoFamily),
                  ),
              ]),
            ),
          if (question.files || question.unreadable)
            below(
              Text(
                question.files ? t.filesMayBeInIt : t.unreadableAddress,
                style: text.bodyMedium!.copyWith(
                  color: c.attention,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ),
        ],
      ),
    };

    final (yesWord, noWord) = switch (question) {
      SearchQuestion() => (t.yesSearch, t.noSearch),
      ChangeQuestion() => (t.yesChange, t.noChange),
      AddressQuestion() => (t.yesOpenPage, t.noOpenPage),
    };
    // Both answers look alike: neither is the one Sandy would rather have.
    final style = questionButtonStyle(context);
    // Check the start of a press too. Discard a gesture still in progress
    // when a language change or a different group moves the answers.
    Widget button(bool yes, String word) => AbsorbPointer(
      key: ValueKey((yes, widget.place, t.localeName)),
      absorbing: !_delay.ready,
      child: TextButton(
        key: Key('${yes ? 'yes' : 'no'}-${question.questionId}'),
        style: style,
        onFocusChange: question.why == Why.first ? _showScope : null,
        onPressed: widget.resting ? null : () => _answer(yes),
        child: Text(word, textAlign: TextAlign.center),
      ),
    );
    final yes = button(true, yesWord), no = button(false, noWord);

    return Semantics(
      container: true,
      explicitChildNodes: true,
      child: Paper([
        Material(
          color: c.raised,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        // With large text the site's name needs the room.
                        if (MediaQuery.textScalerOf(context).scale(10) < 15)
                          Padding(
                            padding: const EdgeInsetsDirectional.only(end: 12),
                            child: Icon(icon, size: 24, color: c.accent),
                          ),
                        Expanded(child: Semantics(header: true, child: title)),
                      ],
                    ),
                    ...about,
                  ],
                ),
              ),
              CustomPaint(
                size: const Size.fromHeight(1),
                painter: TearLine(c.muted),
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    LayoutBuilder(
                      builder: (context, box) =>
                          box.maxWidth <
                              MediaQuery.textScalerOf(context).scale(440)
                          ? Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              children: [yes, const SizedBox(height: 8), no],
                            )
                          : Row(
                              children: [
                                Expanded(child: yes),
                                const SizedBox(width: 8),
                                Expanded(child: no),
                              ],
                            ),
                    ),
                    if (widget.lost)
                      below(
                        Semantics(
                          liveRegion: true,
                          child: Text(
                            t.answerNotSaved,
                            style: text.bodyMedium!.copyWith(
                              color: c.attention,
                            ),
                          ),
                        ),
                        8,
                      ),
                    if (question case AddressQuestion(:final address))
                      below(
                        SelectableText(
                          _cut(context, address),
                          style: muted.copyWith(fontFamily: monoFamily),
                        ),
                      ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ]),
    );
  }
}

/// A piece of what a service gets. All of it can be read before the answer.
class _Sent extends StatefulWidget {
  const _Sent(this.part);
  final ({String name, String value}) part;

  @override
  State<_Sent> createState() => _SentState();
}

class _SentState extends State<_Sent> {
  bool _all = false;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final (:name, :value) = widget.part;
    final short = _cut(context, value, lines: 6);
    return Padding(
      padding: const EdgeInsets.only(top: 6),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (name.isNotEmpty)
            Text(name, style: text.bodySmall!.copyWith(color: c.muted)),
          SelectableText(_all ? value : short, style: text.bodyMedium),
          if (short != value)
            TextButton(
              key: Key('sent-$name'),
              style: TextButton.styleFrom(padding: EdgeInsets.zero),
              onPressed: () => setState(() => _all = !_all),
              child: Text(
                _all
                    ? AppLocalizations.of(context).showLess
                    : AppLocalizations.of(context).showAll,
              ),
            ),
        ],
      ),
    );
  }
}

/// The whole of [words], or its start and how much more there is. Never a cut
/// that does not say so.
String _cut(BuildContext context, String words, {int? lines}) {
  final some = lines == null ? words : words.split('\n').take(lines).join('\n');
  final start = String.fromCharCodes(some.runes.take(_shownCharacters));
  final more = words.runes.length - start.runes.length;
  if (more <= 0) return words;
  final language = Localizations.localeOf(context).languageCode;
  final count = NumberFormat.decimalPattern(language).format(more);
  return '$start\n${AppLocalizations.of(context).moreCharacters(more, count)}';
}

/// "A or B" in the person's language.
String eitherOf(AppLocalizations t, List<String> names) => names.length < 2
    ? names.join()
    : t.listOr(names.sublist(0, names.length - 1).join(', '), names.last);

/// Who would get the words and what becomes of them.
String _goTo(AppLocalizations t, List<String> readers) => switch (readers) {
  [] => t.wordsGoUnnamed,
  [final only] => t.wordsGoToOne(only),
  [final first, ...final others] => t.wordsGoTo(first, eitherOf(t, others)),
};

/// The question with the site's name in bold.
Widget _siteTitle(String question, String site, TextTheme text) {
  final at = question.indexOf(site);
  final plain = text.titleMedium!.copyWith(fontWeight: FontWeight.w400);
  return Text.rich(
    TextSpan(
      children: [
        TextSpan(text: question.substring(0, at)),
        TextSpan(
          text: site,
          style: const TextStyle(fontWeight: FontWeight.w600),
        ),
        TextSpan(text: question.substring(at + site.length)),
      ],
    ),
    style: plain,
  );
}
