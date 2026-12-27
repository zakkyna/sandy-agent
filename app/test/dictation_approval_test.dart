import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:sandy/dictation.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/ports.dart' show CapturePhase;
import 'package:sandy/work.dart';

/// A capture whose answer about the listener can be held back or fail.
class _Capture extends FixtureCapture {
  Completer<String?>? hold;
  bool broken = false;
  int asked = 0;

  @override
  Future<String?> listener(String language) {
    asked++;
    if (broken) return Future.error(StateError('no bridge'));
    return hold?.future ?? super.listener(language);
  }
}

void main() {
  late DateTime now;
  late _Capture capture;
  late Set<String> kept;
  late Dictation dictation;

  setUp(() {
    now = DateTime.fromMillisecondsSinceEpoch(1766700000000);
    workClock = () => now;
    capture = _Capture();
    kept = {};
    dictation = Dictation(
      capture,
      agreed: (company, language) => kept.contains(voiceKey(company, language)),
      onAgreed: (company, language) => kept.add(voiceKey(company, language)),
      onWords: (_) {},
    );
  });
  var closed = false;
  tearDown(() {
    if (!closed) dictation.dispose();
    closed = false;
    workClock = DateTime.now;
  });

  void close() {
    dictation.dispose();
    closed = true;
  }

  void later() => now = now.add(const Duration(seconds: 1));

  // Owner: the voice goes to a company only after a yes for that language.
  test('a voice that stays on this computer is not asked about', () async {
    await dictation.start('id');
    // The fixture synchronously confirms that recording has started.
    expect(dictation.state, Speaking.listening);
    expect(kept, isEmpty);
    expect(capture.starts, [('id', false)]);
  });

  // Fault: the last words of a cancelled recording arrive after the UI closes.
  test('a late transcript cannot reopen a cancelled dictation', () async {
    await dictation.start('id');
    dictation.cancel();
    capture.hear('late words');
    expect(dictation.state, Speaking.off);
    expect(dictation.words, isEmpty);
  });

  // Owner: one yes holds for one company and one language on this device.
  test('a yes in one language is no yes in another', () async {
    capture.company = 'Apple';
    await dictation.start('id');
    expect(dictation.state, Speaking.asking);
    expect(capture.starts, isEmpty);
    later();
    dictation.agree();
    expect(kept, {'Apple:id'});
    expect(capture.starts, [('id', true)]);
    dictation.cancel();

    await dictation.start('id');
    expect(capture.starts.last, ('id', true));
    dictation.cancel();

    await dictation.start('en');
    expect(dictation.state, Speaking.asking);
    expect(dictation.company, 'Apple');
    expect(capture.starts, hasLength(2));
  });

  // Fault: a device that kept a yes for the company alone, before languages.
  test('an older yes for the company alone is asked again', () async {
    kept.add('Apple');
    capture.company = 'Apple';
    await dictation.start('en');
    expect(dictation.state, Speaking.asking);
    expect(capture.starts, isEmpty);
  });

  // Fault: the yes belongs to the question that was shown, not a later one.
  test('the approved language is the one that was asked', () async {
    capture.company = 'Apple';
    await dictation.start('id');
    later();
    dictation.agree();
    expect(kept, {'Apple:id'});
    expect(capture.starts.single, ('id', true));
  });

  // Fault: an approval is used by one start, not kept for the next.
  test(
    'a yes does not leak into a start that stays on this computer',
    () async {
      capture.company = 'Apple';
      await dictation.start('id');
      later();
      dictation.agree();
      dictation.cancel();
      capture.company = null;
      await dictation.start('id');
      expect(capture.starts, [('id', true), ('id', false)]);
    },
  );

  // Misuse: a double press on the microphone while the computer is asked.
  test('a second press while the answer is awaited starts nothing', () async {
    capture.hold = Completer();
    final first = dictation.start('en');
    final second = dictation.start('en');
    expect(capture.asked, 1);
    capture.hold!.complete(null);
    await Future.wait([first, second]);
    expect(capture.starts, [('en', false)]);
  });

  // Misuse: the second half of a double press on "Start" is no yes.
  test('a double press on the question says yes once', () async {
    capture.company = 'Apple';
    await dictation.start('en');
    later();
    dictation.agree();
    dictation.agree();
    expect(capture.starts, [('en', true)]);
  });

  // Fault: the person cancelled and the late answer arrives.
  test('an answer that comes after cancel changes nothing', () async {
    capture.hold = Completer();
    final started = dictation.start('en');
    dictation.cancel();
    capture.hold!.complete('Apple');
    await started;
    expect(dictation.state, Speaking.off);
    expect(dictation.company, isNull);
    expect(capture.starts, isEmpty);

    // The next press is a fresh one.
    capture.hold = null;
    capture.company = null;
    await dictation.start('en');
    expect(capture.starts, [('en', false)]);
  });

  // Fault: the answer of an earlier press arrives after a later one began.
  test('only the latest start is answered', () async {
    final old = Completer<String?>();
    capture.hold = old;
    final first = dictation.start('en');
    dictation.cancel();
    capture.hold = null;
    capture.company = 'Apple';
    await dictation.start('id');
    expect(dictation.state, Speaking.asking);
    old.complete(null);
    await first;
    expect(dictation.state, Speaking.asking);
    expect(capture.starts, isEmpty);
  });

  // Fault: the screen closes while the answer is on its way.
  test('an answer after dispose does not touch the closed screen', () async {
    capture.hold = Completer();
    final started = dictation.start('en');
    close();
    capture.hold!.complete('Apple');
    await started;
    expect(capture.starts, isEmpty);
  });

  // Fault: the screen closes while recording.
  test('closing the screen ends a recording', () async {
    final cancelled = <CapturePhase>[];
    capture.states.listen((s) => cancelled.add(s.phase));
    await dictation.start('en');
    close();
    expect(cancelled, contains(CapturePhase.cancelled));
  });

  // Fault: this computer has no listener to ask.
  test('a bridge that fails says this computer cannot listen', () async {
    capture.broken = true;
    await dictation.start('en');
    expect(dictation.state, Speaking.unavailable);
    expect(capture.starts, isEmpty);
    dictation.cancel();
    expect(dictation.state, Speaking.off);
  });
}
