/// Speaking instead of typing: who hears the voice, the words while they come,
/// and the press that puts them into the request.
library;

import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'ports.dart';
import 'theme.dart';
import 'work.dart';

enum Speaking {
  off,

  /// The person has not said yes to the company that gets the voice.
  asking,
  listening,

  /// The recording ended by itself. Its words wait for a press.
  heard,
  denied,

  /// It ended without a word.
  silent,

  /// This computer could not listen.
  unavailable,
}

/// A press this soon after [first] is still the same press: what stands under
/// the pointer, or has Enter, has only just changed. A clock that was set back
/// does not make it one.
bool samePress(DateTime? first) =>
    first != null &&
    workClock().difference(first).abs() < const Duration(milliseconds: 500);

/// What a device keeps of a yes: one company, one language. An older entry of
/// a company alone says nothing about any language.
String voiceKey(String company, String language) => '$company:$language';

/// One dictation at a time. It never sends anything.
class Dictation extends ChangeNotifier {
  Dictation(
    this.capture, {
    required this.agreed,
    required this.onAgreed,
    required this.onWords,
  }) {
    _subscriptions = [
      capture.states.listen(_heard),
      capture.levels.listen(_loud),
    ];
  }
  final Capture capture;

  /// Whether this device already said yes to a company for one language, and
  /// how it says it. A yes in one language is no yes in another.
  final bool Function(String company, String language) agreed;
  final void Function(String company, String language) onAgreed;

  /// The words the person took.
  final ValueChanged<String> onWords;
  late final List<StreamSubscription<Object?>> _subscriptions;

  var state = Speaking.off;

  /// Who gets the voice, while that is asked about.
  String? company;
  String words = '';

  /// How much of [words] will not change any more.
  int settled = 0;
  DateTime since = workClock();

  /// How loud it was, newest last. It has listeners of its own, as it changes
  /// many times a second.
  final loudness = ValueNotifier<List<double>>(const []);

  String _language = 'en';
  bool _taking = false;

  /// Asked of the computer and not over, also while macOS still asks the person.
  bool _open = false;

  /// The words were asked for and the last of them are on their way.
  bool get taking => _taking && state == Speaking.listening;

  /// Raised by each start and each end, so that a late answer changes nothing.
  int _turn = 0;
  bool _asked = false;
  bool _gone = false;

  Future<void> start(String language) async {
    // A second press while the first is still asked about is the same press.
    if (_gone || state == Speaking.asking || _open || _asked) return;
    final turn = ++_turn;
    _asked = true;
    String? listener;
    try {
      listener = await capture.listener(language);
    } on Object {
      if (turn != _turn) return;
      _asked = false;
      return _go(Speaking.unavailable);
    }
    if (turn != _turn) return;
    _asked = false;
    _language = language;
    if (listener != null && !agreed(listener, language)) {
      company = listener;
      since = workClock();
      return _go(Speaking.asking);
    }
    // Only a yes that was given for this company and language reaches it.
    _listen(sendAway: listener != null);
  }

  void agree() {
    // The second half of a double press on the microphone is no yes.
    if (state != Speaking.asking || _open || samePress(since)) return;
    onAgreed(company!, _language);
    _listen(sendAway: true);
  }

  void _listen({bool sendAway = false}) {
    words = '';
    settled = 0;
    _taking = false;
    loudness.value = const [];
    since = workClock();
    _open = true;
    if (sendAway) capture.allowListener(_language);
    capture.start(CaptureKind.dictation, language: _language);
  }

  /// Takes the words. What is still being said is waited for.
  void use() {
    if (state == Speaking.listening) {
      // "Use this text" stands where the microphone was pressed.
      if (_taking || samePress(since)) return;
      _taking = true;
      capture.finish();
      return notifyListeners();
    }
    final taken = words;
    _go(Speaking.off);
    if (taken.isNotEmpty) onWords(taken);
  }

  void cancel() {
    // An answer still on its way is no longer wanted.
    _turn++;
    _asked = false;
    final wasOpen = _open;
    _open = false;
    if (wasOpen) capture.cancel();
    _go(Speaking.off);
  }

  void _heard(CaptureState news) {
    // A delayed platform event cannot start a new recording after cancel.
    if (!_open || _gone || news.kind != CaptureKind.dictation) return;
    switch (news.phase) {
      case CapturePhase.recording || CapturePhase.paused:
        // The seconds begin when listening does, not at what macOS asks first.
        if (state != Speaking.listening) since = workClock();
        words = news.transcript;
        settled = (news.settled ?? words.length).clamp(0, words.length);
        _go(Speaking.listening);
      case CapturePhase.finished:
        _open = false;
        // Words that were on the screen are not lost to an empty end.
        if (news.transcript.isNotEmpty) words = news.transcript;
        settled = words.length;
        _go(
          words.isNotEmpty
              ? Speaking.heard
              : news.failed
              ? Speaking.unavailable
              : Speaking.silent,
        );
        if (_taking && words.isNotEmpty) use();
      case CapturePhase.denied:
        _open = false;
        _go(Speaking.denied);
      case CapturePhase.cancelled || CapturePhase.idle:
        _open = false;
        _go(Speaking.off);
    }
  }

  void _loud(double level) {
    if (state != Speaking.listening) return;
    final all = loudness.value;
    // More than any window has room for.
    loudness.value = [...all.skip(math.max(0, all.length - 199)), level];
  }

  void _go(Speaking next) {
    if (_gone) return;
    state = next;
    notifyListeners();
  }

  @override
  void dispose() {
    _gone = true;
    _turn++;
    for (final subscription in _subscriptions) {
      subscription.cancel();
    }
    if (_open) capture.cancel();
    loudness.dispose();
    super.dispose();
  }
}

/// Stands in the box in the place of the text and its buttons.
class DictationView extends StatelessWidget {
  const DictationView(
    this.dictation, {
    super.key,
    required this.node,
    required this.before,
    required this.after,
  });
  final Dictation dictation;

  /// Has the keyboard while this is there.
  final FocusNode node;

  /// What is written on both sides of the caret.
  final String before, after;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final state = dictation.state;
    final (VoidCallback? go, String? word) = switch (state) {
      Speaking.asking => (dictation.agree, t.startDictation),
      Speaking.listening || Speaking.heard => (dictation.use, t.useWords),
      _ => (null, null),
    };
    final cancel = TextButton(
      key: const Key('dictation-cancel'),
      style: TextButton.styleFrom(foregroundColor: c.ink2),
      onPressed: dictation.cancel,
      child: Text(go == null ? t.dismiss : t.cancel),
    );
    final use = go == null
        ? null
        : FilledButton(
            key: const Key('dictation-use'),
            style: FilledButton.styleFrom(
              padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 8),
            ),
            onPressed: dictation.taking ? null : go,
            child: Text(word!),
          );
    final speaking = state == Speaking.listening || state == Speaking.heard;

    final Widget words = speaking
        ? _Words(dictation, before: before, after: after)
        : Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisSize: MainAxisSize.min,
            children: [
              Semantics(
                liveRegion: true,
                child: Text(switch (state) {
                  Speaking.asking => t.voiceGoesTo(dictation.company ?? ''),
                  Speaking.denied => t.microphoneDenied,
                  Speaking.unavailable => t.cannotListen,
                  _ => t.heardNothing,
                }, style: text.bodyLarge),
              ),
              if (state == Speaking.asking)
                Text(
                  t.voiceAskedOnce,
                  style: text.bodySmall!.copyWith(color: c.muted),
                ),
            ],
          );

    final meter = [
      Expanded(child: _Wave(dictation.loudness)),
      if (state == Speaking.listening)
        Padding(
          padding: const EdgeInsetsDirectional.only(start: 16),
          child: Elapsed(
            dictation.since,
            (time) => Text(
              lasted(t, time),
              style: text.bodyLarge!.copyWith(color: c.ink2),
            ),
          ),
        ),
    ];
    final bar = LayoutBuilder(
      builder: (context, room) {
        final wide =
            room.maxWidth > MediaQuery.textScalerOf(context).scale(440);
        final ends = [cancel, ?use];
        return Padding(
          padding: const EdgeInsets.all(8),
          child: speaking && wide
              ? Row(
                  children: [
                    cancel,
                    const SizedBox(width: 16),
                    ...meter,
                    const SizedBox(width: 20),
                    ?use,
                  ],
                )
              : Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (speaking)
                      Padding(
                        padding: const EdgeInsets.fromLTRB(8, 0, 8, 8),
                        child: Row(children: meter),
                      ),
                    OverflowBar(
                      alignment: speaking
                          ? MainAxisAlignment.spaceBetween
                          : MainAxisAlignment.end,
                      overflowAlignment: OverflowBarAlignment.end,
                      spacing: 8,
                      children: ends,
                    ),
                  ],
                ),
        );
      },
    );

    final view = Focus(
      focusNode: node,
      onKeyEvent: (node, event) {
        if (event is! KeyDownEvent) return KeyEventResult.ignored;
        if (event.logicalKey == LogicalKeyboardKey.escape) {
          dictation.cancel();
        } else if (node.hasPrimaryFocus &&
            event.logicalKey == LogicalKeyboardKey.enter) {
          (go ?? dictation.cancel)();
        } else {
          return KeyEventResult.ignored;
        }
        return KeyEventResult.handled;
      },
      child: Column(
        key: const Key('dictation'),
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Flexible(
            child: SingleChildScrollView(
              // The newest words are at the end.
              reverse: speaking && after.isEmpty,
              padding: const EdgeInsets.fromLTRB(16, 14, 16, 4),
              child: ConstrainedBox(
                // Two lines, as the editor, so nothing jumps.
                constraints: BoxConstraints(
                  minHeight: MediaQuery.textScalerOf(context).scale(42),
                ),
                child: words,
              ),
            ),
          ),
          bar,
        ],
      ),
    );
    // A screen reader calls what has the keyboard by more than the seconds.
    return Semantics(label: speaking ? t.listening : null, child: view);
  }
}

/// The request with the spoken words in their place. What may still change is
/// lighter.
class _Words extends StatelessWidget {
  const _Words(this.dictation, {required this.before, required this.after});
  final Dictation dictation;
  final String before, after;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final words = dictation.words;
    final light = TextStyle(color: c.muted);
    return Semantics(
      label: t.listening,
      // Read aloud while the person speaks, it would be heard as their words.
      liveRegion: dictation.state == Speaking.heard,
      container: true,
      child: Text.rich(
        TextSpan(
          children: [
            TextSpan(text: joined(before, words, after)[0]),
            TextSpan(text: words.substring(0, dictation.settled)),
            TextSpan(text: words.substring(dictation.settled), style: light),
            const WidgetSpan(
              alignment: PlaceholderAlignment.middle,
              child: TextCaret(),
            ),
            if (words.isEmpty && before.isEmpty && after.isEmpty)
              TextSpan(text: t.speakNow, style: light)
            else
              TextSpan(text: joined(before, words, after)[1]),
          ],
        ),
        style: Theme.of(context).textTheme.bodyLarge,
      ),
    );
  }
}

/// [before] and [after] with a space where spoken [words] would stick to them.
List<String> joined(String before, String words, String after) {
  final open = RegExp(r'\S$'), start = RegExp(r'^[\p{L}\p{N}]', unicode: true);
  return [
    open.hasMatch(before) && start.hasMatch(words) ? '$before ' : before,
    open.hasMatch(words) && start.hasMatch(after) ? ' $after' : after,
  ];
}

/// The voice as bars, the newest at the end. With reduced motion they rest.
class _Wave extends StatelessWidget {
  const _Wave(this.loudness);
  final ValueNotifier<List<double>> loudness;

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: CustomPaint(
      size: const Size.fromHeight(40),
      painter: _Bars(
        loudness,
        SandyColors.of(context).accent,
        MediaQuery.disableAnimationsOf(context),
      ),
    ),
  );
}

class _Bars extends CustomPainter {
  _Bars(this.loudness, this.color, this.still) : super(repaint: loudness);
  final ValueNotifier<List<double>> loudness;
  final Color color;
  final bool still;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()..color = color;
    final levels = loudness.value;
    final count = (size.width + 3) ~/ 6;
    for (var i = 0; i < count; i++) {
      final at = levels.length - count + i;
      final level = still || at < 0 ? 0.0 : levels[at].clamp(0.0, 1.0);
      final height = 4 + 32 * level;
      canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromLTWH(i * 6, (size.height - height) / 2, 3, height),
          const Radius.circular(1.5),
        ),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(_Bars old) =>
      old.loudness != loudness || old.color != color || old.still != still;
}
