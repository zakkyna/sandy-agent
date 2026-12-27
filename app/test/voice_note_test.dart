// The review of a voice note's words. Every case is synthetic; each names its
// origin in docs/real-cases.md. No sound and no speech recogniser is involved.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/mac.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/theme.dart';
import 'package:sandy/transcript.dart';
import 'package:sandy/voice_note.dart';

import 'support.dart';

Ref _file({
  String digest = digestA,
  String state = 'available',
  String name = 'note.m4a',
  Transcript? transcript,
}) => Ref(
  kind: 'attachment',
  id: 'item-1',
  version: 'v1',
  label: name,
  digest: state == 'attached' ? null : digest,
  state: state,
  transcript: transcript,
);

Transcript _words(
  Ref ref,
  String text, {
  String language = 'en',
  String? digest,
}) => Transcript(
  itemId: ref.id,
  version: ref.version,
  digest: digest ?? ref.digest ?? '',
  language: language,
  text: text,
);

class _Voice implements Transcriber {
  final calls = <Map<String, Object?>>[];
  final pending = <Completer<Transcribed>>[];
  var cancels = 0;

  @override
  Future<Transcribed> transcribe({
    required Uint8List bytes,
    required String name,
    required String itemId,
    required String version,
    required String digest,
    required String language,
  }) {
    calls.add({
      'bytes': bytes,
      'name': name,
      'itemId': itemId,
      'version': version,
      'digest': digest,
      'language': language,
    });
    final done = Completer<Transcribed>();
    pending.add(done);
    return done.future;
  }

  @override
  void cancel() => cancels++;

  Future<void> reply(WidgetTester tester, Transcribed answer) async {
    pending.last.complete(answer);
    // With no frame pending, the first pump only delivers the future. Draw
    // the frame it schedules before inspecting the UI, without advancing time.
    await tester.pump();
    await tester.pump();
  }
}

class _Harness {
  _Harness(
    Ref ref, {
    this.scale = 1,
    this.patience = const Duration(minutes: 5),
  }) : ref = ValueNotifier(ref);
  final ValueNotifier<Ref> ref;
  final locale = ValueNotifier(const Locale('en'));
  final voice = _Voice();
  final used = <Transcript>[];
  final double scale;
  final Duration patience;
  var read = 0, removed = 0, closed = 0;
  Completer<Uint8List?>? reading;
  Uint8List? bytes = Uint8List.fromList([1, 2, 3]);
  Brightness brightness = Brightness.light;
}

Future<void> _show(
  WidgetTester tester,
  _Harness h, {
  Size size = const Size(900, 1400),
}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    ValueListenableBuilder<Locale>(
      valueListenable: h.locale,
      builder: (context, locale, child) => MaterialApp(
        locale: locale,
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        theme: sandyTheme(h.brightness),
        builder: (context, child) => MediaQuery(
          data: MediaQuery.of(context)
              .copyWith(textScaler: TextScaler.linear(h.scale)),
          child: child!,
        ),
        home: Scaffold(
          body: SingleChildScrollView(
            child: ValueListenableBuilder<Ref>(
              valueListenable: h.ref,
              builder: (context, ref, child) => VoiceNoteReview(
                ref: ref,
                voice: h.voice,
                bytes: (ref) async {
                  h.read++;
                  if (h.reading case final reading?) return reading.future;
                  return h.bytes;
                },
                onUse: h.used.add,
                onRemove: () => h.removed++,
                onClose: () => h.closed++,
                patience: h.patience,
              ),
            ),
          ),
        ),
      ),
    ),
  );
}

Future<void> _press(WidgetTester tester, String key) async {
  final finder = find.byKey(Key(key));
  await tester.ensureVisible(finder);
  await tester.tap(finder);
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 300));
}

Future<void> _transcribe(
  WidgetTester tester,
  _Harness h,
  String language,
) async {
  await _press(tester, 'voice-language-$language');
  await _press(tester, 'voice-start');
}

/// The text field's words, when it is there.
String? _field(WidgetTester tester) {
  final finder = find.byKey(const Key('voice-words'));
  return finder.evaluate().isEmpty
      ? null
      : tester.widget<TextField>(finder).controller!.text;
}

void main() {
  // Use, U35, and Misuse, U09: no other file is read, and nothing before a press.
  testWidgets('nothing is read or sent before the person presses start', (
    tester,
  ) async {
    final h = _Harness(_file());
    await _show(tester, h);
    expect(h.read, 0);
    expect(h.voice.calls, isEmpty);
    expect(
      tester.widget<TextButton>(find.byKey(const Key('voice-start'))).onPressed,
      isNull,
    );
    await _press(tester, 'voice-language-en');
    expect(h.read, 0);
    expect(h.voice.calls, isEmpty);
    await _press(tester, 'voice-start');
    expect(h.read, 1);
    expect(h.voice.calls, hasLength(1));
    expect(h.voice.calls.single, {
      'bytes': h.bytes,
      'name': 'note.m4a',
      'itemId': 'item-1',
      'version': 'v1',
      'digest': digestA,
      'language': 'en',
    });
    expect(h.used, isEmpty);
  });

  // Use, U35: the spoken language is chosen, whatever the app speaks.
  testWidgets('the spoken language is not the language of the screen', (
    tester,
  ) async {
    final h = _Harness(_file());
    h.locale.value = const Locale('id');
    await _show(tester, h);
    await _transcribe(tester, h, 'en');
    expect(h.voice.calls.single['language'], 'en');
    await _press(tester, 'voice-stop');
    h.locale.value = const Locale('en');
    await tester.pump();
    await _transcribe(tester, h, 'id');
    expect(h.voice.calls.last['language'], 'id');
  });

  // Misuse, U09: words that name another copy are not words for this one.
  testWidgets('words for another digest or language are refused', (
    tester,
  ) async {
    final ref = _file();
    final h = _Harness(ref);
    await _show(tester, h);
    await _transcribe(tester, h, 'en');
    await h.voice.reply(
      tester,
      Transcribed.words(_words(ref, 'hello', digest: digestB)),
    );
    expect(_field(tester), isNull);
    expect(find.textContaining('cannot read this recording'), findsOneWidget);

    await _transcribe(tester, h, 'en');
    await h.voice.reply(
      tester,
      Transcribed.words(_words(ref, 'halo', language: 'id')),
    );
    expect(_field(tester), isNull);
    expect(find.textContaining('cannot read this recording'), findsOneWidget);
    expect(h.used, isEmpty);
  });

  // Use, U34: Stop stops, and a reply that comes afterwards changes nothing.
  testWidgets('stopping ends the work and ignores a late reply', (
    tester,
  ) async {
    final ref = _file();
    final h = _Harness(ref);
    await _show(tester, h);
    await _transcribe(tester, h, 'en');
    expect(find.textContaining('Turning it into text'), findsOneWidget);
    await _press(tester, 'voice-stop');
    expect(h.voice.cancels, 1);
    expect(find.textContaining('Turning it into text'), findsNothing);
    await h.voice.reply(tester, Transcribed.words(_words(ref, 'late')));
    expect(_field(tester), isNull);
  });

  // Fault, U04: the file changes, or the work takes too long, while it runs.
  testWidgets('an answer for a replaced file or after the time is ignored', (
    tester,
  ) async {
    final ref = _file();
    final h = _Harness(ref, patience: const Duration(seconds: 1));
    await _show(tester, h);
    await _transcribe(tester, h, 'en');
    h.ref.value = Ref(
      kind: 'attachment',
      id: 'item-1',
      version: 'v2',
      label: 'note.m4a',
      digest: digestB,
      state: 'available',
    );
    await tester.pump();
    expect(h.voice.cancels, 1);
    await h.voice.reply(tester, Transcribed.words(_words(ref, 'old')));
    expect(_field(tester), isNull);
    expect(find.byKey(const Key('voice-start')), findsOneWidget);

    await _transcribe(tester, h, 'id');
    await tester.pump(const Duration(seconds: 2));
    expect(h.voice.cancels, 2);
    expect(find.textContaining('took too long'), findsOneWidget);
    await h.voice.reply(
      tester,
      Transcribed.words(_words(h.ref.value, 'late', language: 'id')),
    );
    expect(_field(tester), isNull);
  });

  // Fault, U09: the same copy is no longer available while it is being read.
  testWidgets('losing access to the same copy discards its answer', (
    tester,
  ) async {
    final ref = _file();
    final h = _Harness(ref);
    await _show(tester, h);
    await _transcribe(tester, h, 'en');
    h.ref.value = _file(state: 'unavailable');
    await tester.pump();
    expect(h.voice.cancels, 1);
    await h.voice.reply(tester, Transcribed.words(_words(ref, 'late')));
    expect(_field(tester), isNull);
    expect(find.byKey(const Key('voice-use')), findsNothing);
    expect(h.used, isEmpty);
  });

  // Fault, U34: the Mac has a single current call. Closing the sheet and then
  // disposing it must not cancel another call made in between.
  testWidgets('close and disposal cancel the same transcription once', (
    tester,
  ) async {
    final ref = _file();
    final h = _Harness(ref);
    await _show(tester, h);
    await _transcribe(tester, h, 'en');
    await _press(tester, 'voice-close');
    expect(h.closed, 1);
    expect(h.voice.cancels, 1);
    await tester.pumpWidget(const SizedBox());
    expect(h.voice.cancels, 1);
    await h.voice.reply(tester, Transcribed.words(_words(ref, 'late')));
    expect(h.used, isEmpty);
  });

  // Fault, U34: stopping while waiting for bytes has no recognizer to cancel.
  testWidgets('stop during a read never starts or cancels recognition', (
    tester,
  ) async {
    final h = _Harness(_file())..reading = Completer<Uint8List?>();
    await _show(tester, h);
    await _transcribe(tester, h, 'en');
    expect(h.read, 1);
    await _press(tester, 'voice-stop');
    h.reading!.complete(h.bytes);
    await tester.pumpAndSettle();
    expect(h.voice.calls, isEmpty);
    expect(h.voice.cancels, 0);
    expect(find.byKey(const Key('voice-start')), findsOneWidget);
  });

  // Use, U35: the words can be corrected, and only a press uses them.
  testWidgets('words are corrected by hand and used only when pressed', (
    tester,
  ) async {
    final ref = _file();
    final h = _Harness(ref);
    await _show(tester, h);
    await _transcribe(tester, h, 'en');
    await h.voice.reply(tester, Transcribed.words(_words(ref, 'ten dollars')));
    expect(_field(tester), 'ten dollars');
    expect(h.used, isEmpty);

    await tester.enterText(find.byKey(const Key('voice-words')), '   ');
    await tester.pump();
    expect(
      tester.widget<FilledButton>(find.byKey(const Key('voice-use'))).onPressed,
      isNull,
    );
    await tester.enterText(find.byKey(const Key('voice-words')), 'ten euros');
    await tester.pump();
    await _press(tester, 'voice-use');
    expect(h.used, [_words(ref, 'ten euros')]);
    expect(h.closed, 0);
  });

  // Fault, U33: the Mac cannot do it, or the person did not allow it.
  testWidgets('each refusal is said plainly in both languages', (tester) async {
    final ref = _file();
    final h = _Harness(ref);
    await _show(tester, h);
    const english = {
      TranscribeProblem.denied: 'not allowed to recognise speech',
      TranscribeProblem.unavailable: 'without the internet',
      TranscribeProblem.invalid: 'cannot read this recording',
      TranscribeProblem.silent: 'No speech was heard',
      TranscribeProblem.tooLong: 'too long',
    };
    for (final MapEntry(:key, :value) in english.entries) {
      await _transcribe(tester, h, 'en');
      await h.voice.reply(tester, Transcribed.failed(key));
      expect(find.textContaining(value), findsOneWidget, reason: '$key');
      expect(find.byKey(const Key('voice-start')), findsOneWidget);
    }
    h.locale.value = const Locale('id');
    await tester.pump();
    expect(find.textContaining('terlalu panjang'), findsOneWidget);
    expect(h.used, isEmpty);
  });

  // Fault, U33: a cancelled call says nothing.
  testWidgets('a call ended by another one shows no trouble', (tester) async {
    final h = _Harness(_file());
    await _show(tester, h);
    await _transcribe(tester, h, 'en');
    await h.voice.reply(
      tester,
      const Transcribed.failed(TranscribeProblem.cancelled),
    );
    expect(find.textContaining('Nothing was sent'), findsNothing);
    expect(find.byKey(const Key('voice-start')), findsOneWidget);
  });

  // Use, U31: a file that already has words opens at them, and can be left.
  testWidgets('existing words can be edited, taken back or left unchanged', (
    tester,
  ) async {
    final bare = _file();
    final ref = _file(transcript: _words(bare, 'call mum', language: 'id'));
    final h = _Harness(ref);
    await _show(tester, h);
    expect(_field(tester), 'call mum');
    expect(h.read, 0);
    expect(h.voice.calls, isEmpty);
    await _press(tester, 'voice-use');
    expect(h.used, [_words(bare, 'call mum', language: 'id')]);
    await _press(tester, 'voice-remove');
    expect(h.removed, 1);
    await _press(tester, 'voice-close');
    expect(h.closed, 1);
    expect(h.used, hasLength(1));
  });

  // Use, U31: a change of language of the screen loses neither choice nor edit.
  testWidgets('a language change keeps the choice and the edited words', (
    tester,
  ) async {
    final ref = _file();
    final h = _Harness(ref);
    await _show(tester, h);
    await _press(tester, 'voice-language-id');
    h.locale.value = const Locale('id');
    await tester.pump();
    await _press(tester, 'voice-start');
    await h.voice.reply(
      tester,
      Transcribed.words(_words(ref, 'halo', language: 'id')),
    );
    await tester.enterText(find.byKey(const Key('voice-words')), 'halo dunia');
    h.locale.value = const Locale('en');
    await tester.pump();
    expect(_field(tester), 'halo dunia');
    await _press(tester, 'voice-use');
    expect(h.used.single.language, 'id');
    expect(h.used.single.text, 'halo dunia');
  });

  // Fault, U33: a copy that is not yet on the computer is not read.
  testWidgets('a file that is not uploaded cannot be started', (tester) async {
    final h = _Harness(_file(state: 'attached'));
    await _show(tester, h);
    await _press(tester, 'voice-language-en');
    expect(find.textContaining('finished copying'), findsOneWidget);
    expect(
      tester.widget<TextButton>(find.byKey(const Key('voice-start'))).onPressed,
      isNull,
    );
    expect(h.read, 0);
  });

  // Fault, U33: a recording that is gone, empty or too large is not passed on.
  testWidgets('missing or oversized bytes never reach the recogniser', (
    tester,
  ) async {
    final h = _Harness(_file());
    h.bytes = null;
    await _show(tester, h);
    await _transcribe(tester, h, 'en');
    expect(h.voice.calls, isEmpty);
    expect(find.textContaining('cannot read this recording'), findsOneWidget);
    h.bytes = Uint8List(20 * 1024 * 1024 + 1);
    await _press(tester, 'voice-start');
    expect(h.voice.calls, isEmpty);
  });

  // Fault, U33: a pasted wall of text is cut at a whole letter within the limit.
  testWidgets('the words cannot grow past what the host takes', (tester) async {
    final ref = _file();
    final h = _Harness(ref);
    await _show(tester, h);
    await _transcribe(tester, h, 'en');
    await h.voice.reply(tester, Transcribed.words(_words(ref, 'ok')));
    await tester.enterText(
      find.byKey(const Key('voice-words')),
      'é' * 9000 + '\u0000',
    );
    await tester.pump();
    final text = _field(tester)!;
    expect(utf8.encode(text).length, lessThanOrEqualTo(maxTranscriptBytes));
    expect(text.contains('\u0000'), isFalse);
    expect(text.runes.every((r) => r == 0xe9), isTrue);
    expect(find.textContaining('nearly as much text'), findsOneWidget);
    await _press(tester, 'voice-use');
    expect(
      h.used.single.matches(
        itemId: 'item-1',
        version: 'v1',
        digest: digestA,
        name: 'note.m4a',
      ),
      isTrue,
    );
  });

  // Use, U35: a phone at 360 px, large letters, both languages, both lights.
  for (final (locale, brightness) in [
    (const Locale('en'), Brightness.light),
    (const Locale('id'), Brightness.dark),
  ]) {
    testWidgets('fits 360 px at 200% in $locale, $brightness', (tester) async {
      final ref = _file();
      final h = _Harness(ref, scale: 2);
      h.locale.value = locale;
      h.brightness = brightness;
      await _show(tester, h, size: const Size(360, 780));
      for (final key in [
        'voice-language-en',
        'voice-language-id',
        'voice-start',
        'voice-close',
      ]) {
        await tester.ensureVisible(find.byKey(Key(key)));
        expect(
          tester.getSize(find.byKey(Key(key))).width,
          greaterThan(100),
          reason: key,
        );
      }
      await _transcribe(tester, h, 'en');
      await h.voice.reply(tester, Transcribed.words(_words(ref, 'a ' * 200)));
      for (final key in ['voice-words', 'voice-use', 'voice-close']) {
        await tester.ensureVisible(find.byKey(Key(key)));
        expect(
          tester.getRect(find.byKey(Key(key))).right,
          lessThanOrEqualTo(360),
        );
      }
      expect(tester.takeException(), isNull);
    });
  }

  // Fault, U33: the Mac side's answers are read strictly.
  group('MacTranscriber', () {
    const channel = MethodChannel('sandy/mac');
    final calls = <MethodCall>[];

    void reply(Object? Function(MethodCall call) answer) {
      TestWidgetsFlutterBinding.ensureInitialized();
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (call) async {
            calls.add(call);
            return answer(call);
          });
      addTearDown(
        () => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(channel, null),
      );
    }

    Future<Transcribed> run() => const MacTranscriber().transcribe(
      bytes: Uint8List.fromList([1]),
      name: 'note.m4a',
      itemId: 'item-1',
      version: 'v1',
      digest: digestA,
      language: 'id',
    );

    setUp(calls.clear);

    test('sends exactly the file and the language, and takes words', () async {
      reply(
        (call) => {
          'status': 'ok',
          'transcript': {
            'itemId': 'item-1',
            'version': 'v1',
            'digest': digestA,
            'language': 'id',
            'text': 'halo',
          },
        },
      );
      final answer = await run();
      expect(calls.single.method, 'transcribe');
      expect((calls.single.arguments as Map).keys.toSet(), {
        'bytes',
        'name',
        'itemId',
        'version',
        'digest',
        'language',
      });
      expect(answer.words?.text, 'halo');
    });

    test('names a problem, and treats anything else as unavailable', () async {
      reply((call) => {'status': 'denied'});
      expect((await run()).problem, TranscribeProblem.denied);
      reply((call) => {'status': 'something new'});
      expect((await run()).problem, TranscribeProblem.unavailable);
      reply(
        (call) => {
          'status': 'ok',
          'transcript': {'text': 'x'},
        },
      );
      expect((await run()).problem, TranscribeProblem.unavailable);
      reply((call) => throw PlatformException(code: 'x'));
      expect((await run()).problem, TranscribeProblem.unavailable);
    });
  });
}
