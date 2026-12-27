import 'dart:ui' show Size;

import 'package:flutter/widgets.dart' show Key;
import 'package:flutter_test/flutter_test.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/l10n/app_localizations.dart';

import 'question_test.dart' show WebHost, byKey, chatOf, press, settle, shown;
import 'support.dart';

void main() {
  // Use U16, U38. A lasting search permission and a separate question about
  // private words are both open. A language change must answer neither.
  testWidgets('changing language keeps each search and its scope at 200%', (
    tester,
  ) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    final chat = chatOf('the first search asks');
    final other = chatOf('the words hold a number the person did not write');
    final turn = chat['turns'][0];
    final private = other['turns'][0];
    turn['parts'].add(private['parts'][1]);
    final question = private['work']['questions'][0];
    question['questionId'] = 'qst_2';
    turn['work']['questions'].insert(0, question);
    final host = WebHost(chat);
    final answer = host.onAnswer;
    host.onAnswer = (request) {
      final reply = answer(request) as Map;
      reply['receipt']['work'][0]['state'] = 'needs_permission';
      // The host removes only the question that was answered.
      (turn['work']['questions'] as List).removeWhere(
        (q) => q['questionId'] == request['questionId'],
      );
      return reply;
    };
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      size: const Size(320, 640),
    );
    host.show(host.chat);
    await settle(tester);
    const draft = 'Kirim ke budi@example.com Rp 1.250.000 /tmp/harga.xlsx  ';
    await tester.enterText(byKey('composer'), draft);
    await settle(tester);
    await press(tester, 'show-question');

    for (final language in ['en', 'id', 'en']) {
      if (AppLocalizations.of(tester.element(byKey('language'))).localeName !=
          language) {
        await chooseLanguage(tester, language);
        await settle(tester);
      }
      final t = AppLocalizations.of(tester.element(byKey('language')));
      expect(t.localeName, language);
      expect(tester.takeException(), isNull);
      expect(shown('Berapa kurs dolar hari ini?'), findsOneWidget);
      expect(shown('kurs dolar hari ini'), findsWidgets);
      expect(shown('account 1234567890'), findsOneWidget);
      expect(shown(t.wordsGoTo('Parallel', 'Exa')), findsNWidgets(2));
      expect(shown(t.askedOnce), findsOneWidget);
      expect(shown(t.privateWhy), findsOneWidget);
      for (final id in ['qst_1', 'qst_2']) {
        expect(byKey('yes-$id'), findsOneWidget);
        expect(byKey('no-$id'), findsOneWidget);
      }
      expect(state.composer.content.text, draft);
      expect(host.answers, isEmpty);
    }

    // The chat can scroll back to the long draft after the first answer.
    // Tap the same spot twice before the second tap can target another card.
    final yes = byKey('yes-qst_1');
    await tester.ensureVisible(yes);
    await tester.pump();
    final spot = tester.getCenter(yes);
    await tester.tap(yes);
    await tester.pump();
    await tester.tapAt(spot);
    await settle(tester);
    expect(host.answers.single['questionId'], 'qst_1');
    expect(host.answers.single['answer'], 'yes');
    // The link scrolls with the draft on a short screen. Bring it into view
    // before tapping, even when the draft fills the entire viewport.
    final back = find.byKey(const Key('show-question'), skipOffstage: false);
    await tester.ensureVisible(back);
    await tester.pump();
    expect(byKey('show-question').hitTestable(), findsOneWidget);
    await tester.tap(byKey('show-question'));
    await settle(tester);
    expect(host.answers, hasLength(1));
    expect(byKey('yes-qst_1'), findsNothing);
    expect(byKey('yes-qst_2'), findsOneWidget);
    expect(byKey('no-qst_2'), findsOneWidget);
    await tester.ensureVisible(byKey('no-qst_2'));
    await tester.pump();
    expect(byKey('no-qst_2').hitTestable(), findsOneWidget);
    expect(state.composer.content.text, draft);
  });

  // Fault U16, U38. Changing the language can move an answer under a finger.
  testWidgets('a press held across the language switch cannot answer', (
    tester,
  ) async {
    final host = WebHost(chatOf('the first search asks'));
    await pumpApp(tester, DraftStore(tempDir()), host: host);
    host.show(host.chat);
    await settle(tester);
    final held = await tester.startGesture(
      tester.getCenter(byKey('yes-qst_1')),
    );
    await chooseLanguage(tester, 'id');
    await settle(tester);
    expect(shown('Ya, cari'), findsOneWidget);
    await held.up();
    await settle(tester);
    expect(host.answers, isEmpty);
    await press(tester, 'no-qst_1');
    expect(host.answers.single['answer'], 'no');
  });
}
