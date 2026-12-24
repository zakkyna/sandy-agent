import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/question.dart';
import 'package:sandy/theme.dart';
import 'package:sandy/work.dart';

const date = QuestionView(
  id: 'q1',
  text: 'When is the launch?',
  choices: [
    Choice('feb', '26 February'),
    Choice('mar', '5 March'),
    Choice('apr', 'April'),
  ],
  members: [
    Member('shop', 'Shop promo'),
    Member('app', 'App release'),
    Member('book', 'Recipe book'),
  ],
);

void main() {
  Future<void> show(
    WidgetTester tester,
    Widget child, {
    String language = 'en',
    Size size = const Size(800, 900),
    double textScale = 1,
    bool still = false,
  }) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      MaterialApp(
        theme: sandyTheme(Brightness.light),
        locale: Locale(language),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        builder: (context, app) => MediaQuery(
          data: MediaQuery.of(context).copyWith(
            textScaler: TextScaler.linear(textScale),
            disableAnimations: still,
          ),
          child: app!,
        ),
        home: Scaffold(
          body: SingleChildScrollView(
            padding: const EdgeInsets.all(16),
            child: child,
          ),
        ),
      ),
    );
    await tester.pump();
  }

  Finder key(String name) => find.byKey(Key(name));
  Future<void> tap(WidgetTester tester, String name) async {
    await tester.tap(key(name));
    await tester.pumpAndSettle();
  }

  bool enabled(WidgetTester tester) =>
      tester.widget<FilledButton>(key('answer')).onPressed != null;

  testWidgets('one answer goes to every task, except the one set apart', (
    tester,
  ) async {
    Answer? sent;
    await show(tester, QuestionCard(question: date, onAnswer: (a) => sent = a));
    expect(enabled(tester), isFalse);
    await tap(tester, 'choice-feb');
    expect(find.text('Use for 3 tasks'), findsOneWidget);
    await tap(tester, 'make-apart');
    await tap(tester, 'member-book');
    await tap(tester, 'own-apr-book');
    expect(
      find.descendant(of: key('member-book'), matching: find.text('April')),
      findsOneWidget,
    );
    expect(find.text('Use for 2 tasks'), findsOneWidget);
    await tap(tester, 'member-app');
    await tap(tester, 'skip-app');
    expect(find.text('Use this answer'), findsOneWidget);
    expect(sent, isNull, reason: 'picking is not sending');
    await tap(tester, 'answer');
    expect(sent!.choice, 'feb');
    expect(sent!.apart, {'book': 'apr', 'app': null});
  });

  testWidgets('a question about one task takes one press', (tester) async {
    final sent = <String>[];
    Widget card({bool sending = false}) => QuestionCard(
      question: QuestionView(
        id: 'one',
        text: 'Which Ayu?',
        reason: 'There are two in your contacts.',
        choices: date.choices,
        members: [date.members.first],
      ),
      sending: sending,
      onAnswer: (a) => sent.add(a.choice),
    );
    await show(tester, card());
    expect(key('answer'), findsNothing);
    expect(find.text('There are two in your contacts.'), findsOneWidget);
    await tester.tap(key('choice-feb'));
    await tester.tap(key('choice-mar'));
    await tester.pump();
    expect(sent, ['feb'], reason: 'the first press already answered');
    // The answer did not reach the computer.
    await show(tester, card(sending: true));
    await show(tester, card());
    await tap(tester, 'choice-mar');
    expect(sent, ['feb', 'mar']);
  });

  testWidgets('an update keeps the pick by identity and never moves it', (
    tester,
  ) async {
    await show(tester, QuestionCard(question: date, onAnswer: (_) {}));
    await tap(tester, 'choice-mar');
    // The same choices arrive in another order.
    await show(
      tester,
      QuestionCard(
        question: QuestionView(
          id: 'q1',
          text: date.text,
          choices: date.choices.reversed.toList(),
          members: date.members,
        ),
        onAnswer: (_) {},
      ),
    );
    expect(enabled(tester), isTrue);
    Answer? sent;
    // The picked choice is withdrawn.
    await show(
      tester,
      QuestionCard(
        question: QuestionView(
          id: 'q1',
          text: date.text,
          choices: [date.choices.first, date.choices.last],
          members: date.members,
        ),
        onAnswer: (a) => sent = a,
      ),
    );
    expect(enabled(tester), isFalse);
    expect(sent, isNull);
  });

  testWidgets('nothing can be pressed twice while the answer is on its way', (
    tester,
  ) async {
    await show(
      tester,
      QuestionCard(
        question: date,
        sending: true,
        onAnswer: (_) => fail('sent'),
      ),
    );
    await tester.tap(key('choice-feb'));
    await tester.pump();
    expect(enabled(tester), isFalse);
  });

  testWidgets('works from the keyboard alone', (tester) async {
    Answer? sent;
    await show(tester, QuestionCard(question: date, onAnswer: (a) => sent = a));
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.sendKeyEvent(LogicalKeyboardKey.space);
    await tester.pump();
    expect(sent, isNull);
    // April, Make one different, the button.
    for (var i = 0; i < 3; i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    }
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(sent?.choice, 'mar');
  }, variant: const TargetPlatformVariant({TargetPlatform.macOS}));

  testWidgets('fits a narrow phone with doubled text in both languages', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    for (final language in ['en', 'id']) {
      await show(
        tester,
        Column(
          children: [
            QuestionCard(key: UniqueKey(), question: date, onAnswer: (_) {}),
            for (final state in WorkState.values)
              WorkLine(
                state: state,
                onPause: () {},
                onResume: () {},
                onStop: () {},
              ),
          ],
        ),
        language: language,
        size: const Size(320, 640),
        textScale: 2,
        still: true,
      );
      await tester.ensureVisible(key('make-apart'));
      await tap(tester, 'make-apart');
      expect(tester.takeException(), isNull, reason: language);
      await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
      await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
    }
    handle.dispose();
  }, variant: const TargetPlatformVariant({TargetPlatform.android}));

  test('a state this app does not know needs a look', () {
    expect(WorkState.of('running'), WorkState.running);
    expect(WorkState.of('teleporting'), WorkState.needsReview);
    expect(WorkState.of('teleporting').active, isFalse);
  });

  testWidgets('offers only the controls that fit the state', (tester) async {
    Future<List<String>> controls(WorkState state) async {
      await show(
        tester,
        WorkLine(state: state, onPause: () {}, onResume: () {}, onStop: () {}),
        still: true,
      );
      return [
        for (final name in ['pause', 'resume', 'stop'])
          if (key(name).evaluate().isNotEmpty) name,
      ];
    }

    expect(await controls(WorkState.running), ['pause', 'stop']);
    expect(await controls(WorkState.paused), ['resume', 'stop']);
    expect(await controls(WorkState.waiting), ['stop']);
    expect(await controls(WorkState.finished), isEmpty);
    expect(await controls(WorkState.stopped), isEmpty);
  });
}
