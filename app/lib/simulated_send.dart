/// The question before a simulated send, and what is shown of it afterwards.
/// Nothing here sends: a yes only asks the program to pretend, and an edit only
/// asks for a new question with new words.
library;

import 'dart:async';

import 'package:intl/intl.dart' show DateFormat;
import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'files.dart' show formatSize;
import 'l10n/app_localizations.dart';
import 'question.dart' show questionButtonStyle;
import 'result.dart' show Paper, TearLine;
import 'theme.dart';

/// A yes cannot answer a question that just appeared, or moved, under a press
/// that was meant for something else.
const _yesDelay = Duration(milliseconds: 700);

class SimulatedQuestion extends StatefulWidget {
  const SimulatedQuestion({
    super.key,
    required this.question,
    required this.place,
    this.held = false,
    required this.resting,
    required this.lost,
    required this.onAnswer,
    required this.onRevise,
  });
  final SendQuestion question;

  /// Which questions stand together. When it changes, this card may have moved.
  final String place;

  /// An answer is on its way, or stored and not yet shown.
  final bool resting;
  final bool held;

  /// The answer was not stored.
  final bool lost;
  final ValueChanged<bool> onAnswer;

  /// New words for the message. Never a send.
  final ValueChanged<String> onRevise;

  @override
  State<SimulatedQuestion> createState() => _SimulatedQuestionState();
}

class _SimulatedQuestionState extends State<SimulatedQuestion> {
  final _text = TextEditingController();
  late Key _controls;
  Locale? _locale;
  Timer? _delay;
  Timer? _expiry;
  bool _ready = false;
  bool _editing = false;
  bool _elapsed = false;

  @override
  void initState() {
    super.initState();
    _wait();
    _watchExpiry();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final locale = Localizations.localeOf(context);
    if (_locale != null && _locale != locale) _wait();
    _locale = locale;
  }

  @override
  void didUpdateWidget(SimulatedQuestion old) {
    super.didUpdateWidget(old);
    final was = old.question;
    final now = widget.question;
    if (was.questionId != now.questionId) {
      // The words it was about are gone, so is an edit of them.
      _editing = false;
      _text.clear();
    }
    if (old.place != widget.place ||
        old.held != widget.held ||
        old.resting != widget.resting ||
        old.lost != widget.lost ||
        !_same(was, now)) {
      _wait();
    }
    if (was.questionId != now.questionId ||
        was.send.expiresAt != now.send.expiresAt) {
      _watchExpiry();
    }
  }

  @override
  void dispose() {
    _delay?.cancel();
    _expiry?.cancel();
    _text.dispose();
    super.dispose();
  }

  void _wait() {
    // A finger can stay down longer than the delay. Discard the recognizers
    // and their old callbacks while keeping the draft and its focus intact.
    _controls = UniqueKey();
    _delay?.cancel();
    _ready = false;
    _delay = Timer(_yesDelay, () => _ready = true);
  }

  /// One timer, once: the card says so when the yes runs out, even if nobody
  /// touches it.
  void _watchExpiry() {
    _expiry?.cancel();
    final left = widget.question.send.expiresAt.difference(DateTime.now());
    _elapsed = left <= Duration.zero;
    if (!_elapsed) {
      _expiry = Timer(left, () {
        if (mounted) setState(() => _elapsed = true);
      });
    }
  }

  bool get _expired => _elapsed || widget.question.send.expired(DateTime.now());

  void _yes() {
    if (!_ready || widget.held || widget.resting || _editing) return;
    if (_expired) {
      setState(() {});
      return;
    }
    widget.onAnswer(true);
  }

  void _no() {
    if (!widget.resting) widget.onAnswer(false);
  }

  void _startEdit() {
    _text.text = widget.question.send.text;
    setState(() => _editing = true);
    _wait();
  }

  void _stopEdit() {
    _text.clear();
    setState(() => _editing = false);
    _wait();
  }

  /// The same check the host makes, so a refused text is never sent.
  SendTextProblem? get _problem => sendTextProblem(_text.text);

  bool get _mayRevise =>
      !widget.resting &&
      !widget.held &&
      _problem == null &&
      _text.text != widget.question.send.text;

  void _save() {
    if (!_mayRevise) return;
    // The previous card disappears only once the host has the revised text.
    // Keep the draft available for a retry if the exchange is lost.
    widget.onRevise(_text.text);
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final muted = text.bodySmall!.copyWith(color: c.muted);
    final label = text.bodySmall!.copyWith(color: c.ink2);
    final question = widget.question;
    final id = question.questionId;
    final send = question.send;
    final expired = _expired;
    final language = Localizations.localeOf(context).languageCode;
    final problem = _editing ? _problem : null;

    Widget below(Widget child, [double gap = 12]) => Padding(
      padding: EdgeInsets.only(top: gap),
      child: child,
    );

    /// A small label with what it names under it.
    Widget fact(String name, List<Widget> words) => Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(name, style: label),
        const SizedBox(height: 2),
        ...words,
      ],
    );

    final words = _editing
        ? Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              TextField(
                key: Key('sim-field-$id'),
                controller: _text,
                readOnly: widget.resting,
                minLines: 3,
                maxLines: 10,
                // No maxLength: it would cut a long paste without a word.
                onChanged: (_) => setState(() {}),
                keyboardType: TextInputType.multiline,
                textInputAction: TextInputAction.newline,
                style: text.bodyMedium,
                decoration: InputDecoration(
                  labelText: t.simEditLabel,
                  filled: true,
                  fillColor: c.surface,
                  border: OutlineInputBorder(
                    borderRadius: BorderRadius.circular(10),
                    borderSide: BorderSide(color: c.muted),
                  ),
                  focusedBorder: OutlineInputBorder(
                    borderRadius: BorderRadius.circular(10),
                    borderSide: BorderSide(color: c.accent, width: 2),
                  ),
                ),
              ),
              below(
                Semantics(
                  liveRegion: true,
                  child: Text(
                    switch (problem) {
                      SendTextProblem.tooLong => t.simEditLong(maxSendText),
                      SendTextProblem.blank => t.simEditBlank,
                      SendTextProblem.hidden => t.simEditHidden(
                        hiddenIn(_text.text),
                      ),
                      null => t.simEditNote,
                    },
                    key: Key('sim-edit-note-$id'),
                    style: problem == null
                        ? muted
                        : text.bodySmall!.copyWith(
                            color: c.attention,
                            fontWeight: FontWeight.w600,
                          ),
                  ),
                ),
                8,
              ),
            ],
          )
        : Container(
            padding: const EdgeInsets.fromLTRB(12, 8, 12, 10),
            decoration: BoxDecoration(
              color: c.docket,
              borderRadius: BorderRadius.circular(8),
            ),
            child: fact(t.simMessage, [
              Text(send.text, key: Key('sim-text-$id'), style: text.bodyMedium),
            ]),
          );

    final style = questionButtonStyle(context);
    final controls = _controls;
    Widget button(String what, String word, VoidCallback? run) => TextButton(
      key: Key('sim-$what-$id'),
      style: style,
      onPressed: run == null
          ? null
          : () {
              if (mounted && controls == _controls) run();
            },
      child: Text(word, textAlign: TextAlign.center),
    );

    final actions = _editing
        ? [
            button('save', t.simEditSave, _mayRevise ? _save : null),
            button(
              'cancel',
              t.simEditCancel,
              widget.resting ? null : _stopEdit,
            ),
          ]
        : [
            button(
              'edit',
              t.simEditText,
              widget.resting || widget.held ? null : _startEdit,
            ),
            button('no', t.simNo, widget.resting ? null : _no),
            button(
              'yes',
              t.simYes(send.recipients.length),
              widget.resting || widget.held || expired ? null : _yes,
            ),
          ];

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
                        // With large text the words need the room.
                        if (MediaQuery.textScalerOf(context).scale(10) < 15)
                          Padding(
                            padding: const EdgeInsetsDirectional.only(end: 12),
                            child: Icon(
                              Icons.mail_outline,
                              size: 24,
                              color: c.accent,
                            ),
                          ),
                        Expanded(
                          child: Semantics(
                            header: true,
                            child: Text(t.simTitle, style: text.titleMedium),
                          ),
                        ),
                      ],
                    ),
                    below(Text(t.simNotice, style: text.bodyMedium), 8),
                    below(
                      fact(t.simFrom, [
                        Text(send.account, style: text.bodyMedium),
                      ]),
                    ),
                    below(
                      fact(t.simTo, [
                        for (final who in send.recipients)
                          Text(who, style: text.bodyMedium),
                      ]),
                    ),
                    below(words),
                    below(
                      fact(t.simFiles, [
                        if (send.attachments.isEmpty)
                          Text(t.simNoFiles, style: text.bodyMedium)
                        else
                          for (final file in send.attachments)
                            Padding(
                              padding: const EdgeInsets.only(bottom: 4),
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.stretch,
                                children: [
                                  Text(file.name, style: text.bodyMedium),
                                  Text(
                                    formatSize(file.size, language),
                                    style: muted,
                                  ),
                                ],
                              ),
                            ),
                      ]),
                    ),
                    if (send.mayHaveSent)
                      below(
                        Text(
                          t.simMayHaveSent,
                          key: Key('sim-may-$id'),
                          style: text.bodyMedium!.copyWith(
                            color: c.attention,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ),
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
                    fact(t.simCost, [
                      Text(t.simCostNothing, style: text.bodyMedium),
                    ]),
                    below(
                      Semantics(
                        liveRegion: true,
                        child: Text(
                          expired
                              ? t.simExpired(_when(context, send.expiresAt))
                              : t.simExpiresAt(_when(context, send.expiresAt)),
                          key: Key('sim-expiry-$id'),
                          style: expired
                              ? text.bodyMedium!.copyWith(
                                  color: c.attention,
                                  fontWeight: FontWeight.w600,
                                )
                              : muted,
                        ),
                      ),
                      8,
                    ),
                    below(
                      LayoutBuilder(
                        key: controls,
                        builder: (context, box) =>
                            _editing ||
                                box.maxWidth <
                                    MediaQuery.textScalerOf(context).scale(560)
                            ? Column(
                                crossAxisAlignment: CrossAxisAlignment.stretch,
                                children: [
                                  for (final (i, a) in actions.indexed) ...[
                                    if (i > 0) const SizedBox(height: 8),
                                    a,
                                  ],
                                ],
                              )
                            : Row(
                                children: [
                                  for (final (i, a) in actions.indexed) ...[
                                    if (i > 0) const SizedBox(width: 8),
                                    Expanded(child: a),
                                  ],
                                ],
                              ),
                      ),
                      16,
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

/// Whether two questions say the same to the person: if not, a press meant for
/// one must not answer the other.
bool _same(SendQuestion a, SendQuestion b) {
  final x = a.send, y = b.send;
  if (a.questionId != b.questionId ||
      x.account != y.account ||
      x.text != y.text ||
      x.expiresAt != y.expiresAt ||
      x.mayHaveSent != y.mayHaveSent ||
      x.recipients.length != y.recipients.length ||
      x.attachments.length != y.attachments.length) {
    return false;
  }
  for (var i = 0; i < x.recipients.length; i++) {
    if (x.recipients[i] != y.recipients[i]) return false;
  }
  for (var i = 0; i < x.attachments.length; i++) {
    final p = x.attachments[i], q = y.attachments[i];
    if (p.name != q.name || p.size != q.size || p.digest != q.digest) {
      return false;
    }
  }
  return true;
}

/// A clock time, with the day when it is not today.
String _when(BuildContext context, DateTime at) {
  final language = Localizations.localeOf(context).languageCode;
  final local = at.toLocal();
  final now = DateTime.now();
  final time = DateFormat.jm(language).format(local);
  final today =
      local.year == now.year &&
      local.month == now.month &&
      local.day == now.day;
  return today ? time : '${DateFormat.yMMMd(language).format(local)}, $time';
}

/// What became of a simulated send, in a line or two. Only an accepted send that
/// still has its message and words says the fake service took it, and even then
/// nothing was really sent.
class SimulatedReceipt extends StatelessWidget {
  const SimulatedReceipt({super.key, required this.receipt});
  final SimulatedSend receipt;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final solid =
        receipt.status != SendStatus.accepted ||
        (receipt.messageId != null && receipt.preview != null);
    final status = solid ? receipt.status : SendStatus.uncertain;
    final (IconData icon, String said, Color color) = switch (status) {
      SendStatus.accepted => (Icons.check, t.simReceiptAccepted, c.accent),
      SendStatus.declined => (Icons.close, t.simReceiptDeclined, c.ink2),
      SendStatus.canceled => (Icons.block, t.simReceiptCanceled, c.ink2),
      SendStatus.uncertain => (
        Icons.help_outline,
        t.simReceiptUncertain,
        c.attention,
      ),
    };
    final when = _when(context, receipt.at);
    final preview = receipt.preview;
    final details = preview == null
        ? t.simReceiptTime(when)
        : t.simReceiptDetails(
            preview.recipients.join(', '),
            preview.attachments.isEmpty
                ? t.simNoFiles
                : t.simEditFiles(preview.attachments.length),
            when,
          );
    return MergeSemantics(
      child: Container(
        key: Key('sim-receipt-${receipt.questionId}'),
        padding: const EdgeInsets.fromLTRB(12, 8, 12, 10),
        decoration: BoxDecoration(
          color: c.docket,
          borderRadius: BorderRadius.circular(8),
        ),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Padding(
              padding: const EdgeInsetsDirectional.only(end: 8, top: 2),
              child: Icon(icon, size: 20, color: color),
            ),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Text(
                    said,
                    style: text.bodyMedium!.copyWith(
                      color: status == SendStatus.uncertain ? color : c.ink,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                  Text(
                    details,
                    style: text.bodySmall!.copyWith(color: c.muted),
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
