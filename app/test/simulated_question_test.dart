// The question before a simulated send. Origins: Use U45 (check the words, edit
// them), Fault U04 (a press that was meant for something else, a yes that ran
// out), Use U38 (a no).
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/simulated_send.dart';
import 'package:sandy/theme.dart';

SendQuestion ask({
  String id = 'qst_1',
  String text = 'Catatan rapat\nRabu pukul 10.',
  Duration lasts = const Duration(minutes: 15),
  bool mayHaveSent = false,
}) => SendQuestion(
  id,
  SendDetails(
    account: 'sandy@example.invalid',
    recipients: const ['ayu@example.invalid', 'ari@example.invalid'],
    text: text,
    attachments: const [SendAttachment('catatan.txt', 5, 'sha256:aa')],
    expiresAt: DateTime.now().add(lasts),
    mayHaveSent: mayHaveSent,
  ),
);

class Seen {
  final answers = <bool>[];
  final revised = <String>[];
}

/// The question on a page of the given width, in the language [locale] holds.
Future<void> pumpQuestion(
  WidgetTester tester,
  Seen seen, {
  required ValueNotifier<Locale> locale,
  required ValueNotifier<SendQuestion> question,
  double width = 360,
  double scale = 1,
  bool resting = false,
}) async {
  tester.view.physicalSize = Size(width, 900);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    ValueListenableBuilder(
      valueListenable: locale,
      builder: (context, language, _) => MaterialApp(
        locale: language,
        supportedLocales: const [Locale('en'), Locale('id')],
        localizationsDelegates: const [
          AppLocalizations.delegate,
          ...GlobalMaterialLocalizations.delegates,
        ],
        theme: sandyTheme(Brightness.light),
        builder: (context, child) => MediaQuery(
          data: MediaQuery.of(context)
              .copyWith(textScaler: TextScaler.linear(scale)),
          child: child!,
        ),
        home: Scaffold(
          body: SingleChildScrollView(
            padding: const EdgeInsets.all(16),
            child: ValueListenableBuilder(
              valueListenable: question,
              builder: (context, asked, _) => SimulatedQuestion(
                question: asked,
                place: 'chat',
                resting: resting,
                lost: false,
                onAnswer: seen.answers.add,
                onRevise: seen.revised.add,
              ),
            ),
          ),
        ),
      ),
    ),
  );
  await tester.pump();
}

Future<void> leave(WidgetTester tester) => tester.pumpWidget(const SizedBox());

void main() {
  // Fault U04. A change of language can move the controls under a finger.
  testWidgets('a held yes cannot cross a language change', (tester) async {
    final locale = ValueNotifier(const Locale('en'));
    final seen = Seen();
    await pumpQuestion(
      tester,
      seen,
      locale: locale,
      question: ValueNotifier(ask(id: 'qst_2', text: 'Kamis pukul 10.')),
    );
    final yes = find.byKey(const Key('sim-yes-qst_2'));
    await tester.ensureVisible(yes);
    await tester.pump(const Duration(seconds: 1));
    final previous = tester.widget<TextButton>(yes).onPressed!;
    final gesture = await tester.startGesture(tester.getCenter(yes));
    locale.value = const Locale('id');
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    await gesture.up();
    expect(seen.answers, isEmpty);
    previous();
    expect(seen.answers, isEmpty);
    expect(find.text('Kamis pukul 10.'), findsOneWidget);
    await tester.ensureVisible(yes);
    await tester.pump();
    await tester.tap(yes);
    expect(seen.answers, [true]);
    await leave(tester);
  });

  testWidgets('a yes before the delay is ignored, one after it counts', (
    tester,
  ) async {
    final seen = Seen();
    await pumpQuestion(
      tester,
      seen,
      locale: ValueNotifier(const Locale('en')),
      question: ValueNotifier(ask()),
    );
    expect(find.text('Simulate sending?'), findsOneWidget);
    expect(find.text('Simulate sending to 2 people'), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('sim-yes-qst_1')));
    await tester.tap(find.byKey(const Key('sim-yes-qst_1')));
    await tester.pump(const Duration(milliseconds: 600));
    await tester.tap(find.byKey(const Key('sim-yes-qst_1')));
    expect(seen.answers, isEmpty);
    await tester.pump(const Duration(milliseconds: 200));
    await tester.tap(find.byKey(const Key('sim-yes-qst_1')));
    expect(seen.answers, [true]);
    await leave(tester);
  });

  testWidgets('an edit is saved as new words and never sent', (tester) async {
    final seen = Seen();
    await pumpQuestion(
      tester,
      seen,
      locale: ValueNotifier(const Locale('en')),
      question: ValueNotifier(ask()),
    );
    await tester.pump(const Duration(seconds: 1));
    await tester.tap(find.byKey(const Key('sim-edit-qst_1')));
    await tester.pump();
    // No field has the keyboard until the person touches it.
    expect(
      tester
          .widget<TextField>(find.byKey(const Key('sim-field-qst_1')))
          .autofocus,
      isFalse,
    );
    // A blank text cannot be saved.
    await tester.enterText(find.byKey(const Key('sim-field-qst_1')), '   ');
    await tester.pump();
    expect(
      tester
          .widget<TextButton>(find.byKey(const Key('sim-save-qst_1')))
          .onPressed,
      isNull,
    );
    // One displayed character can have several code points on the host.
    await tester.enterText(
      find.byKey(const Key('sim-field-qst_1')),
      'a\u0301' * 4001,
    );
    await tester.pump();
    expect(
      tester
          .widget<TextButton>(find.byKey(const Key('sim-save-qst_1')))
          .onPressed,
      isNull,
    );
    expect(find.textContaining('Shorten'), findsOneWidget);
    await tester.enterText(
      find.byKey(const Key('sim-field-qst_1')),
      'Catatan rapat\nKamis pukul 10.',
    );
    await tester.pump();
    await tester.tap(find.byKey(const Key('sim-save-qst_1')));
    await tester.pump();
    expect(seen.revised, ['Catatan rapat\nKamis pukul 10.']);
    expect(seen.answers, isEmpty);
    await leave(tester);
  });

  // Misuse: pasted text hides characters, and a long paste is never cut.
  for (final (language, hidden, long) in [
    ('en', '2 hidden characters', 'Shorten the message to 8000'),
    ('id', '2 karakter tersembunyi', 'Persingkat pesan hingga 8000'),
  ]) {
    testWidgets('$language: an invisible or too long text is said, not saved', (
      tester,
    ) async {
      final seen = Seen();
      await pumpQuestion(
        tester,
        seen,
        locale: ValueNotifier(Locale(language)),
        question: ValueNotifier(ask()),
      );
      await tester.pump(const Duration(seconds: 1));
      await tester.tap(find.byKey(const Key('sim-edit-qst_1')));
      await tester.pump();
      final field = find.byKey(const Key('sim-field-qst_1'));
      final save = find.byKey(const Key('sim-save-qst_1'));
      final note = find.byKey(const Key('sim-edit-note-qst_1'));
      bool saveable() => tester.widget<TextButton>(save).onPressed != null;
      Future<void> write(String text) async {
        await tester.enterText(field, text);
        await tester.pump();
      }

      // Nothing is removed from what the person pasted.
      await write('Halo\u200b ayu\u202e');
      expect(saveable(), isFalse);
      expect(find.textContaining(hidden), findsOneWidget);
      expect(tester.widget<TextField>(field).controller!.text, hasLength(10));
      // A new line, a tab and a blank of another width are text.
      await write('Halo\n\tayu Rabu');
      expect(saveable(), isTrue);
      expect(find.textContaining(hidden), findsNothing);
      // Neither does the field stop at the limit: one more is told.
      await write('a' * 8001);
      expect(saveable(), isFalse);
      expect(find.textContaining(long), findsOneWidget);
      expect(tester.widget<TextField>(field).controller!.text, hasLength(8001));
      await write('\u{1f600}' * 8000);
      expect(saveable(), isTrue);
      expect(note, findsOneWidget);
      await write('\n\t');
      expect(saveable(), isFalse);
      await write('\u{1f600}' * 8000);
      await tester.ensureVisible(save);
      await tester.tap(save);
      expect(seen.revised, ['\u{1f600}' * 8000]);
      await leave(tester);
    });
  }

  testWidgets(
    'what is typed stays when the language changes, not a new question',
    (tester) async {
      final seen = Seen();
      final locale = ValueNotifier(const Locale('en'));
      final question = ValueNotifier(ask());
      await pumpQuestion(tester, seen, locale: locale, question: question);
      await tester.tap(find.byKey(const Key('sim-edit-qst_1')));
      await tester.pump();
      await tester.enterText(
        find.byKey(const Key('sim-field-qst_1')),
        'Halo ayu',
      );
      locale.value = const Locale('id');
      await tester.pump();
      expect(find.text('Simpan teks baru'), findsOneWidget);
      expect(find.text('Halo ayu'), findsOneWidget);
      // A different question takes the edit away.
      question.value = ask(id: 'qst_2', text: 'Halo');
      await tester.pump();
      expect(find.byKey(const Key('sim-field-qst_1')), findsNothing);
      expect(find.byKey(const Key('sim-field-qst_2')), findsNothing);
      expect(find.text('Halo ayu'), findsNothing);
      expect(seen.revised, isEmpty);
      await leave(tester);
    },
  );

  for (final (language, title, yes) in [
    ('en', 'Simulate sending?', 'Simulate sending to 2 people'),
    ('id', 'Simulasikan pengiriman?', 'Simulasikan ke 2 orang'),
  ]) {
    testWidgets('$language at 360 wide and 200% text fits without overflow', (
      tester,
    ) async {
      await pumpQuestion(
        tester,
        Seen(),
        locale: ValueNotifier(Locale(language)),
        question: ValueNotifier(ask(mayHaveSent: true)),
        scale: 2,
      );
      expect(find.text(title), findsOneWidget);
      expect(find.text(yes), findsOneWidget);
      expect(find.text('catatan.txt'), findsOneWidget);
      expect(find.byKey(const Key('sim-may-qst_1')), findsOneWidget);
      expect(tester.takeException(), isNull);
      await leave(tester);
    });
  }

  testWidgets('after it ran out a yes is off, a no and a new text still work', (
    tester,
  ) async {
    final seen = Seen();
    await pumpQuestion(
      tester,
      seen,
      locale: ValueNotifier(const Locale('en')),
      question: ValueNotifier(ask(lasts: const Duration(seconds: -5))),
    );
    await tester.pump(const Duration(seconds: 1));
    expect(find.textContaining('Approval expired at'), findsOneWidget);
    expect(
      tester
          .widget<TextButton>(find.byKey(const Key('sim-yes-qst_1')))
          .onPressed,
      isNull,
    );
    await tester.tap(find.byKey(const Key('sim-no-qst_1')));
    expect(seen.answers, [false]);
    await tester.tap(find.byKey(const Key('sim-edit-qst_1')));
    await tester.pump();
    await tester.enterText(find.byKey(const Key('sim-field-qst_1')), 'Baru');
    await tester.pump();
    await tester.tap(find.byKey(const Key('sim-save-qst_1')));
    expect(seen.revised, ['Baru']);
    await leave(tester);
  });

  testWidgets('a yes that runs out while the card sits there is said so', (
    tester,
  ) async {
    await pumpQuestion(
      tester,
      Seen(),
      locale: ValueNotifier(const Locale('en')),
      question: ValueNotifier(ask(lasts: const Duration(seconds: 3))),
    );
    expect(find.textContaining('Approve by'), findsOneWidget);
    await tester.pump(const Duration(seconds: 4));
    expect(find.textContaining('Approval expired at'), findsOneWidget);
    await leave(tester);
  });
}
