/// Review of the words in one attached voice note, before they go to the AI.
///
/// Nothing is read before the person presses the start button, and the voice
/// never leaves this computer. The words are theirs to correct. They reach the
/// parent only through [VoiceNoteReview.onUse], never by themselves.
library;

import 'dart:async';

import 'package:crypto/crypto.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'draft.dart' show Ref;
import 'l10n/app_localizations.dart';
import 'ports.dart';
import 'question.dart' show questionButtonStyle;
import 'result.dart' show Paper, TearLine;
import 'theme.dart';
import 'transcript.dart';

/// What the Mac side takes: see `VoiceNote.init` and `decode` in VoiceNote.swift.
const _maxSeconds = 55;
const _maxMegabytes = 20;
const _maxBytes = _maxMegabytes * 1024 * 1024;

/// A little longer than the 75 seconds the Mac side waits.
const _patience = Duration(seconds: 90);

enum _Step { ready, working, review }

class VoiceNoteReview extends StatefulWidget {
  const VoiceNoteReview({
    super.key,
    required this.ref,
    required this.voice,
    required this.bytes,
    required this.onUse,
    required this.onRemove,
    required this.onClose,
    this.patience = _patience,
  });

  /// A local file or uploaded copy. Its ID, version and digest bind the words.
  final Ref ref;
  final Transcriber voice;

  /// The bytes of exactly this copy, read only after the person starts. Null
  /// when they are gone.
  final Future<Uint8List?> Function(Ref ref) bytes;

  /// The corrected words, for this copy. The parent decides what to do with them.
  final ValueChanged<Transcript> onUse;

  /// Take back the words this file had.
  final VoidCallback onRemove;

  /// Leave everything as it was.
  final VoidCallback onClose;
  final Duration patience;

  @override
  State<VoiceNoteReview> createState() => _VoiceNoteReviewState();
}

bool _same(Ref a, Ref b) =>
    a.id == b.id &&
    a.version == b.version &&
    a.digest == b.digest &&
    a.uploaded == b.uploaded &&
    a.handle == b.handle &&
    a.size == b.size &&
    a.transcript == b.transcript &&
    a.label == b.label;

class _VoiceNoteReviewState extends State<VoiceNoteReview> {
  final _words = TextEditingController();
  String? _language;
  String? _digest;
  _Step _step = _Step.ready;
  TranscribeProblem? _problem;

  /// Each start and each stop moves this on, so that an answer that arrives
  /// late, or for another file, finds it has moved and is ignored.
  int _run = 0;
  Timer? _timer;
  // The Mac cancels its current call. Do not cancel while still fetching
  // bytes, or a second time when the closed sheet is disposed.
  Transcriber? _active;

  @override
  void initState() {
    super.initState();
    _open();
    _words.addListener(() => setState(() {}));
  }

  /// A file that has words already starts at their review.
  void _open() {
    final note = widget.ref.reviewedWords;
    _digest = note?.digest;
    if (note == null) return;
    _language = note.language;
    _words.text = note.text;
    _step = _Step.review;
  }

  void _halt() {
    _run++;
    _timer?.cancel();
    final active = _active;
    _active = null;
    active?.cancel();
  }

  @override
  void didUpdateWidget(VoiceNoteReview old) {
    super.didUpdateWidget(old);
    if (_same(old.ref, widget.ref)) return;
    _halt();
    _language = null;
    _step = _Step.ready;
    _problem = null;
    _words.clear();
    _open();
  }

  @override
  void dispose() {
    _halt();
    _words.dispose();
    super.dispose();
  }

  bool get _canStart =>
      _language != null &&
      (widget.ref.uploaded || widget.ref.localRecording) &&
      isVoiceNote(widget.ref.label) &&
      _step == _Step.ready;

  Future<void> _start() async {
    final ref = widget.ref;
    final language = _language;
    if (!_canStart || language == null) return;
    final run = ++_run;
    setState(() {
      _step = _Step.working;
      _problem = null;
    });
    _timer = Timer(widget.patience, () {
      if (run != _run) return;
      final active = _active;
      _end(run, const Transcribed.failed(TranscribeProblem.unavailable));
      active?.cancel();
    });
    Transcribed answer;
    try {
      final bytes = await widget.bytes(ref);
      if (run != _run) return;
      if (bytes == null ||
          bytes.isEmpty ||
          bytes.length > _maxBytes ||
          (ref.localRecording && bytes.length != ref.size)) {
        answer = const Transcribed.failed(TranscribeProblem.invalid);
      } else {
        final digest = ref.digest ?? 'sha256:${sha256.convert(bytes)}';
        _digest = digest;
        final voice = _active = widget.voice;
        answer = await voice.transcribe(
          bytes: bytes,
          name: ref.label,
          itemId: ref.id,
          version: ref.version,
          digest: digest,
          language: language,
        );
      }
    } on Exception {
      answer = const Transcribed.failed(TranscribeProblem.unavailable);
    }
    _end(run, answer);
  }

  void _end(int run, Transcribed answer) {
    if (!mounted || run != _run) return;
    // This run is over: a second answer to it, or a late one, finds it moved.
    _run++;
    _timer?.cancel();
    _active = null;
    final ref = widget.ref;
    final words = answer.words;
    // Words for another copy, or another language, are not words for this one.
    final fits =
        words != null &&
        words.language == _language &&
        words.matches(
          itemId: ref.id,
          version: ref.version,
          digest: _digest ?? '',
          name: ref.label,
        );
    setState(() {
      if (fits) {
        _words.text = words.text;
        _step = _Step.review;
      } else {
        _step = _Step.ready;
        final problem = answer.problem;
        // A call that was cancelled by another one has nothing to tell.
        _problem = problem == TranscribeProblem.cancelled
            ? null
            : problem ?? TranscribeProblem.invalid;
      }
    });
  }

  void _stop() {
    _halt();
    setState(() => _step = _Step.ready);
  }

  void _close() {
    _halt();
    widget.onClose();
  }

  /// The words as they would be taken, or null while they would not be.
  Transcript? get _candidate {
    final ref = widget.ref;
    final language = _language;
    final digest = _digest;
    if (_step != _Step.review || language == null || digest == null) {
      return null;
    }
    final note = Transcript(
      itemId: ref.id,
      version: ref.version,
      digest: digest,
      language: language,
      text: _words.text,
    );
    return note.matches(
          itemId: ref.id,
          version: ref.version,
          digest: digest,
          name: ref.label,
        )
        ? note
        : null;
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final body = text.bodyMedium!.copyWith(color: c.ink2);
    final ref = widget.ref;
    final step = _step;
    final small = MediaQuery.textScalerOf(context).scale(10) < 15;

    Widget below(Widget child, [double gap = 12]) => Padding(
      padding: EdgeInsets.only(top: gap),
      child: child,
    );

    final style = questionButtonStyle(context);
    Widget choice(String code, String name) {
      final on = _language == code;
      return Semantics(
        selected: on,
        inMutuallyExclusiveGroup: true,
        child: TextButton(
          key: Key('voice-language-$code'),
          style: style.copyWith(
            side: WidgetStatePropertyAll(
              BorderSide(color: on ? c.accent : c.docket, width: 2),
            ),
          ),
          onPressed: step == _Step.ready
              ? () => setState(() => _language = code)
              : null,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (on) ...[Icon(Icons.check, size: 18, color: c.accent)],
              if (on) const SizedBox(width: 8),
              Flexible(child: Text(name, textAlign: TextAlign.center)),
            ],
          ),
        ),
      );
    }

    Widget button(String key, String word, VoidCallback? press) => TextButton(
      key: Key(key),
      style: style,
      onPressed: press,
      child: Text(word, textAlign: TextAlign.center),
    );

    final candidate = _candidate;
    final bytes = _words.text.runes.fold<int>(
      0,
      (n, r) => n + (r < 0x80 ? 1 : (r < 0x800 ? 2 : (r < 0x10000 ? 3 : 4))),
    );
    final hasWords = ref.transcript != null;

    final problem = switch (_problem) {
      null || TranscribeProblem.cancelled => null,
      TranscribeProblem.denied => t.voiceNoteDenied,
      TranscribeProblem.invalid => t.voiceNoteInvalid,
      TranscribeProblem.unavailable => t.voiceNoteUnavailable,
      TranscribeProblem.silent => t.voiceNoteSilent,
      TranscribeProblem.tooLong => t.voiceNoteTooLong,
    };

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
                        if (small)
                          Padding(
                            padding: const EdgeInsetsDirectional.only(end: 12),
                            child: Icon(
                              Icons.graphic_eq,
                              size: 24,
                              color: c.accent,
                            ),
                          ),
                        Expanded(
                          child: Semantics(
                            header: true,
                            child: Text(
                              t.voiceNoteTitle,
                              style: text.titleMedium,
                            ),
                          ),
                        ),
                      ],
                    ),
                    below(
                      Text(
                        ref.label,
                        style: body.copyWith(fontWeight: FontWeight.w600),
                      ),
                      8,
                    ),
                    if (step == _Step.ready)
                      below(
                        Container(
                          padding: const EdgeInsets.fromLTRB(12, 8, 12, 10),
                          decoration: BoxDecoration(
                            color: c.docket,
                            borderRadius: BorderRadius.circular(8),
                          ),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              Text(
                                t.voiceNoteOnDevice,
                                style: text.bodySmall!.copyWith(color: c.ink2),
                              ),
                              const SizedBox(height: 2),
                              Text(t.voiceNoteStays, style: text.bodyMedium),
                              const SizedBox(height: 8),
                              Text(
                                t.voiceNoteLimits(_maxSeconds, _maxMegabytes),
                                style: text.bodySmall!.copyWith(color: c.ink2),
                              ),
                            ],
                          ),
                        ),
                      ),
                    if (step == _Step.working)
                      below(
                        Semantics(
                          liveRegion: true,
                          child: Text(t.voiceNoteWorking, style: body),
                        ),
                      ),
                    if (step == _Step.review) ...[
                      below(Text(t.voiceNoteHint, style: body)),
                      below(
                        TextField(
                          key: const Key('voice-words'),
                          controller: _words,
                          minLines: small ? 4 : 2,
                          maxLines: 10,
                          keyboardType: TextInputType.multiline,
                          inputFormatters: [_ByteLimit()],
                          style: text.bodyLarge,
                          decoration: InputDecoration(
                            labelText: t.voiceNoteTextLabel,
                            filled: true,
                            fillColor: c.surface,
                            enabledBorder: OutlineInputBorder(
                              borderRadius: BorderRadius.circular(10),
                              borderSide: BorderSide(color: c.muted),
                            ),
                            focusedBorder: OutlineInputBorder(
                              borderRadius: BorderRadius.circular(10),
                              borderSide: BorderSide(color: c.accent, width: 2),
                            ),
                          ),
                        ),
                      ),
                      if (bytes > maxTranscriptBytes - 4)
                        below(
                          Text(
                            t.voiceNoteFull,
                            style: body.copyWith(color: c.attention),
                          ),
                          8,
                        ),
                    ],
                    if (step == _Step.ready) ...[
                      below(
                        Semantics(
                          header: true,
                          child: Text(
                            t.voiceNoteWhichLanguage,
                            style: text.labelLarge,
                          ),
                        ),
                      ),
                      below(
                        LayoutBuilder(
                          builder: (context, box) {
                            final english = choice('en', t.voiceNoteEnglish);
                            final indonesian = choice(
                              'id',
                              t.voiceNoteIndonesian,
                            );
                            return box.maxWidth <
                                    MediaQuery.textScalerOf(context).scale(440)
                                ? Column(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.stretch,
                                    children: [
                                      english,
                                      const SizedBox(height: 8),
                                      indonesian,
                                    ],
                                  )
                                : Row(
                                    children: [
                                      Expanded(child: english),
                                      const SizedBox(width: 8),
                                      Expanded(child: indonesian),
                                    ],
                                  );
                          },
                        ),
                        8,
                      ),
                      if (!ref.uploaded && !ref.localRecording)
                        below(
                          Text(
                            t.voiceNoteWaiting,
                            style: body.copyWith(color: c.attention),
                          ),
                          8,
                        ),
                    ],
                    if (problem != null)
                      below(
                        Semantics(
                          liveRegion: true,
                          child: Text(
                            problem,
                            style: body.copyWith(
                              color: c.error,
                              fontWeight: FontWeight.w600,
                            ),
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
                    if (step == _Step.ready)
                      button(
                        'voice-start',
                        t.voiceNoteStart,
                        _canStart ? _start : null,
                      ),
                    if (step == _Step.working)
                      button('voice-stop', t.voiceNoteStop, _stop),
                    if (step == _Step.review)
                      FilledButton(
                        key: const Key('voice-use'),
                        style: FilledButton.styleFrom(
                          minimumSize: const Size(64, 48),
                          tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                        ),
                        onPressed: candidate == null
                            ? null
                            : () => widget.onUse(candidate),
                        child: Text(
                          t.voiceNoteUse,
                          textAlign: TextAlign.center,
                        ),
                      ),
                    if (step == _Step.review && hasWords) ...[
                      const SizedBox(height: 8),
                      button(
                        'voice-remove',
                        t.voiceNoteRemove,
                        widget.onRemove,
                      ),
                    ],
                    const SizedBox(height: 8),
                    button('voice-close', t.voiceNoteClose, _close),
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

/// Keeps the words within what the host takes, cutting at a whole letter, and
/// leaves out characters it refuses.
class _ByteLimit extends TextInputFormatter {
  @override
  TextEditingValue formatEditUpdate(
    TextEditingValue old,
    TextEditingValue value,
  ) {
    final kept = <int>[];
    var size = 0;
    for (final r in value.text.runes) {
      if (r == 0) continue;
      final n = r < 0x80 ? 1 : (r < 0x800 ? 2 : (r < 0x10000 ? 3 : 4));
      if (size + n > maxTranscriptBytes) break;
      size += n;
      kept.add(r);
    }
    final text = String.fromCharCodes(kept);
    return text == value.text
        ? value
        : TextEditingValue(
            text: text,
            selection: TextSelection.collapsed(offset: text.length),
          );
  }
}
