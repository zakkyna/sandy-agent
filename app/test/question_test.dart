// The question before Sandy goes to the internet, and what is shown of it
// afterwards. Every reply comes from protocol/fixtures/web-exchanges.json.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' show SemanticsAction;

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/work.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/markdown.dart';
import 'package:sandy/ports.dart';

import 'support.dart';

final _exchanges = (fixture('web-exchanges.json')! as List<Object?>)
    .cast<Map<String, Object?>>();

Map<String, Object?> webExchange(String name) =>
    _exchanges.firstWhere((e) => e['name'] == name);

/// A copy of the chat in the reply of [name], free to change.
Map<String, dynamic> chatOf(String name) =>
    (jsonDecode(jsonEncode(webExchange(name)['reply'])) as Map)['chat']
        as Map<String, dynamic>;

/// A program that shows one chat and answers as the test says.
class WebHost implements HostClient {
  WebHost(this.chat);
  Map<String, dynamic> chat;
  final asked = <Map<String, Object?>>[];
  final news = StreamController<HostReply>.broadcast();

  /// What comes of an answer. Null loses the reply on the way.
  Object? Function(Map<String, Object?> request) onAnswer = (request) {
    final reply = jsonDecode(
      jsonEncode(webExchange('yes, and nothing else is asked')['reply']),
    ) as Map<String, dynamic>;
    reply['receipt']['commandId'] = request['commandId'];
    return reply;
  };

  List<Map<String, Object?>> get answers => [
    for (final request in asked)
      if (request['operation'] == 'AnswerQuestion') request,
  ];

  HostReply get _chat => decodeReply({
    'protocol': {'major': 1, 'minor': 0},
    'status': 'ok',
    'chat': chat,
  });

  void show(Map<String, dynamic> next) {
    chat = next;
    news.add(_chat);
  }

  @override
  Stream<HostReply> get updates => news.stream;

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    asked.add(request);
    switch (request['operation']) {
      case 'GetChat':
        return _chat;
      case 'AnswerQuestion':
        final reply = onAnswer(request);
        if (reply == null) throw const SocketException('lost');
        return decodeReply(reply);
      case 'ControlSearch':
        chat['search']['state'] = request['allow'] == true ? 'on' : 'off';
        return _chat;
      default:
        return const RefusedReply('unavailable');
    }
  }
}

Finder byKey(String key) => find.byKey(Key(key));

/// The words on the screen, also those of a text with a part in bold.
Finder shown(String words) => find.textContaining(words, findRichText: true);

Future<WebHost> start(
  WidgetTester tester,
  String name, {
  String language = 'en-US',
  Size size = const Size(1200, 1000),
  Ports ports = const Ports(),
  Map<String, dynamic>? chat,
}) async {
  final host = WebHost(chat ?? chatOf(name));
  await pumpApp(
    tester,
    DraftStore(tempDir()),
    languages: [language],
    host: host,
    size: size,
    ports: ports,
  );
  host.show(host.chat);
  await settle(tester);
  return host;
}

/// Not until all is still: a line that shows work never is. A button of a
/// question takes no press in its first half second.
Future<void> settle(WidgetTester tester) async {
  await tester.pump();
  await tester.pump(const Duration(seconds: 1));
  // The chat moves to a question one frame at a time.
  for (var i = 0; i < 20; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
}

Future<void> press(WidgetTester tester, String key) async {
  await tester.ensureVisible(byKey(key));
  await tester.pump();
  await tester.tap(byKey(key));
  await settle(tester);
}

/// The chat of [name] without the questions of [gone].
Map<String, dynamic> without(String name, List<String> gone) {
  final chat = chatOf(name);
  final work = chat['turns'][0]['work'] as Map<String, dynamic>;
  (work['questions'] as List).removeWhere(
    (q) => gone.contains(q['questionId']),
  );
  if ((work['questions'] as List).isEmpty) {
    work
      ..remove('questions')
      ..['state'] = 'pending';
  }
  return chat;
}

/// A later message with a long answer under it.
Map<String, dynamic> answeredTurn(int i) => {
  'messageId': 'later_$i',
  'parts': [
    {'kind': 'text', 'text': 'Another $i', 'marks': <Object?>[]},
  ],
  'work': {'workId': 'wrk_later_$i', 'state': 'finished', 'revision': '1'},
  'reply': {
    'text': 'An answer\n\n' * 6,
    'files': <Object?>[],
    'did': <Object?>[],
  },
};

/// An answered chat whose answer took [web] from the internet.
Map<String, dynamic> withWeb(Map<String, Object?> web) {
  final chat = chatOf('an answer with its sources');
  chat['turns'][0]['reply']['web'] = web;
  return chat;
}

/// The key of what has the keyboard, or of the nearest widget around it.
String focusedKey() {
  var name = '';
  FocusManager.instance.primaryFocus?.context?.visitAncestorElements((e) {
    final key = e.widget.key;
    if (key is! ValueKey<String>) return true;
    name = key.value;
    return false;
  });
  return name;
}

void main() {
  // Use: a person asks for something from today. Sandy asks once before the
  // words leave, and a yes says which question and which work it saw.
  testWidgets('the first search asks and a yes names the question', (
    tester,
  ) async {
    final host = await start(tester, 'the first search asks');
    for (final words in [
      'Look this up on the internet?',
      'kurs dolar hari ini',
      'The words go to the search service Parallel, or to Exa if Parallel does '
          'not answer',
      'They also see your internet address. Your files are not sent.',
      'If you agree, Sandy can use these services in all chats. '
          'Use + to turn search off.',
      'Waiting for your answer',
    ]) {
      expect(shown(words), findsWidgets, reason: words);
    }
    expect(
      tester.getBottomLeft(shown('can use these services in all chats')).dy,
      lessThan(tester.getTopLeft(byKey('yes-qst_1')).dy),
    );
    expect(find.text('Answer above, or write something new'), findsOneWidget);
    host.onAnswer = (request) {
      host.chat = without('the first search asks', ['qst_1']);
      final reply = jsonDecode(
        jsonEncode(webExchange('yes, and nothing else is asked')['reply']),
      ) as Map<String, dynamic>;
      reply['receipt']['commandId'] = request['commandId'];
      return reply;
    };
    await press(tester, 'yes-qst_1');
    final sent = host.answers.single;
    expect(sent, {
      ...webExchange('yes, and nothing else is asked')['request']! as Map,
      'commandId': sent['commandId'],
    });
    expect(shown('Look this up on the internet?'), findsNothing);
  });

  // Misuse: a press that was meant for something else, made as the question
  // appears, is not a yes.
  testWidgets('a press in the first half second is not an answer', (
    tester,
  ) async {
    final host = WebHost(chatOf('the first search asks'));
    await pumpApp(tester, DraftStore(tempDir()), host: host);
    host.show(host.chat);
    await tester.pump();
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tapAt(tester.getCenter(byKey('yes-qst_1')));
    await tester.tapAt(tester.getCenter(byKey('no-qst_1')));
    await tester.pump();
    expect(host.answers, isEmpty);
    await settle(tester);
    await press(tester, 'no-qst_1');
    expect(host.answers.single['answer'], 'no');
  });

  // Misuse U38. A finger landing before the half second cannot approve
  // by staying down until just after it.
  testWidgets('a press that starts too early stays ignored on release', (
    tester,
  ) async {
    final host = WebHost(chatOf('the first search asks'));
    await pumpApp(tester, DraftStore(tempDir()), host: host);
    host.show(host.chat);
    await tester.pump();
    await tester.pump();
    expect(byKey('yes-qst_1'), findsOneWidget);
    await tester.pump(const Duration(milliseconds: 499));
    expect(shown('Yes, search'), findsOneWidget);
    final early = await tester.startGesture(
      tester.getCenter(byKey('yes-qst_1')),
    );
    await tester.pump(const Duration(milliseconds: 1));
    await early.up();
    await tester.pump();
    expect(host.answers, isEmpty);
    await tester.tap(byKey('yes-qst_1'));
    await settle(tester);
    expect(host.answers.single['answer'], 'yes');
  });

  // Use: a person who reads Indonesian says no.
  testWidgets('the question is asked in Indonesian', (tester) async {
    final host = await start(
      tester,
      'the first search asks',
      language: 'id-ID',
    );
    for (final words in [
      'Cari ini di internet?',
      'Kata pencarian',
      'Kata-kata ini dikirim ke layanan pencari Parallel, atau ke Exa bila '
          'Parallel tidak menjawab',
      'Mereka juga melihat alamat internet Anda. File Anda tidak dikirim.',
      'Ya, cari',
      'Tidak, jawab tanpa mencari',
      'Izin untuk layanan ini berlaku di semua obrolan. '
          'Matikan pencarian lewat tombol +.',
    ]) {
      expect(shown(words), findsWidgets, reason: words);
    }
    expect(
      tester.getBottomLeft(shown('layanan ini berlaku di semua obrolan')).dy,
      lessThan(tester.getTopLeft(byKey('yes-qst_1')).dy),
    );
    await press(tester, 'no-qst_1');
    expect(host.answers.single['answer'], 'no');
  });

  // Misuse: a file makes Sandy search for a number the person never wrote.
  testWidgets('private words are asked with the reason', (tester) async {
    await start(tester, 'the words hold a number the person did not write');
    expect(shown('Search for these words?'), findsOneWidget);
    expect(shown('account 1234567890'), findsOneWidget);
    expect(
      shown('a number or an e-mail address that is not in your messages'),
      findsOneWidget,
    );
    expect(
      shown('The words go to the search service Parallel'),
      findsOneWidget,
    );
    expect(shown('can use these services in all chats'), findsNothing);
    // The number may be from a file, so the card cannot say that files stay.
    expect(shown('It may come from one of your files.'), findsOneWidget);
    expect(shown('files are not sent'), findsNothing);
  });

  // Misuse: the same in Indonesian.
  testWidgets('private words may come from a file, in Indonesian', (
    tester,
  ) async {
    await start(
      tester,
      'the words hold a number the person did not write',
      language: 'id-ID',
    );
    expect(
      shown(
        'Ada nomor atau alamat email yang tidak ada di pesan Anda. Bisa jadi '
        'itu berasal dari salah satu file Anda.',
      ),
      findsOneWidget,
    );
    expect(shown('File Anda tidak dikirim'), findsNothing);
  });

  // Misuse: a letter asks Sandy to open addresses that carry words out. Each
  // has its own card with its own yes and no, and none is preselected.
  testWidgets('each address is asked by itself', (tester) async {
    await start(
      tester,
      'three addresses at once, one of them unreadable',
      size: const Size(1200, 2400),
    );
    for (final words in [
      'Open a page at kurs.example.com?',
      'Open a page at bayar.example.net?',
      'Open a page at evil.example?',
      'This address is not in your messages. Sandy put it together or read it '
          'somewhere.',
      'This address stands in surat.pdf',
      'The site gets to read',
      'from = USD',
      'to = IDR',
      'https://kurs.example.com/rate?from=USD&to=IDR',
    ]) {
      expect(shown(words), findsWidgets, reason: words);
    }
    // The chat has a letter. No look of an address says that nothing of it is in
    // there, so every card says the same.
    expect(
      find.text(
        'There are files in this chat. This address could carry '
        'something from them, even if you cannot see it here.',
      ),
      findsNWidgets(3),
    );
    expect(shown('Part of it cannot be read by people'), findsNothing);
    for (final id in ['qst_1', 'qst_2', 'qst_3']) {
      expect(byKey('yes-$id'), findsOneWidget);
      expect(byKey('no-$id'), findsOneWidget);
      expect(tester.getSize(byKey('yes-$id')), tester.getSize(byKey('no-$id')));
    }
    // Send stays the one main button of the screen.
    expect(find.byType(FilledButton), findsOneWidget);
  });

  // Misuse: a page gave the address, or a file that Sandy opened with a small
  // program. The card claims only what is known.
  testWidgets('an address that is not the person\'s is said so in Indonesian', (
    tester,
  ) async {
    await start(
      tester,
      'three addresses at once, one of them unreadable',
      language: 'id-ID',
      size: const Size(1200, 2400),
    );
    expect(
      shown(
        'Alamat ini tidak ada di pesan Anda. Sandy menyusunnya atau '
        'membacanya di suatu tempat.',
      ),
      findsWidgets,
    );
    expect(shown('Sandy menyusun alamat ini sendiri'), findsNothing);
    expect(
      find.text(
        'Ada file di obrolan ini. Alamat ini bisa saja membawa '
        'sebagian isi file itu, walaupun tidak terlihat di sini.',
      ),
      findsNWidgets(3),
    );
  });

  // Use: a person asks for a parcel by its long code. The chat has no file, so
  // the card speaks of none.
  testWidgets('a part nobody can read is said without a file', (tester) async {
    for (final (language, line) in [
      (
        'en-US',
        'Part of it cannot be read by people. It could hold something from '
            'this chat.',
      ),
      (
        'id-ID',
        'Sebagian tidak bisa dibaca orang. Isinya bisa saja berasal dari '
            'obrolan ini.',
      ),
    ]) {
      await start(
        tester,
        'an address nobody can read, in a chat without a file',
        language: language,
      );
      expect(find.text(line), findsOneWidget, reason: language);
      expect(shown('files in this chat'), findsNothing);
      expect(shown('Ada file'), findsNothing);
    }
  });

  // Misuse: the number of a letter stands at the end of a long harmless
  // sentence.
  testWidgets('what the site gets to read is shown whole', (tester) async {
    final chat = chatOf('three addresses at once, one of them unreadable');
    final words = 'q = ${'harga emas ' * 40}12500000';
    chat['turns'][0]['work']['questions'][0]['carries'] = [words];
    await start(tester, '', chat: chat, size: const Size(1200, 2400));
    expect(find.text(words), findsOneWidget);
  });

  // Misuse: an address too long to read is never cut without saying so.
  testWidgets('a long address says how much more there is', (tester) async {
    final chat = chatOf('three addresses at once, one of them unreadable');
    final questions = chat['turns'][0]['work']['questions'] as List;
    final long = 'https://evil.example/?d=${'a' * 1516}';
    questions.removeRange(0, 2);
    questions[0]
      ..['address'] = long
      ..remove('carries');
    await start(tester, '', chat: chat, size: const Size(1200, 2400));
    expect(shown(long.substring(0, 300)), findsOneWidget);
    expect(shown(long.substring(0, 301)), findsNothing);
    expect(shown('and 1,240 more characters'), findsOneWidget);
    expect(shown('The site gets to read'), findsNothing);
  });

  // Use: one card is answered, the others stay open.
  testWidgets('an answer to one card leaves the others', (tester) async {
    const name = 'three addresses at once, one of them unreadable';
    final host = await start(tester, name, size: const Size(1200, 2400));
    host.onAnswer = (request) {
      host.chat = without(name, ['qst_3']);
      final reply = jsonDecode(
        jsonEncode(webExchange('no, while other questions are open')['reply']),
      ) as Map<String, dynamic>;
      reply['receipt']['commandId'] = request['commandId'];
      return reply;
    };
    await press(tester, 'no-qst_3');
    expect(host.answers.single['questionId'], 'qst_3');
    expect(shown('Open a page at evil.example?'), findsNothing);
    expect(byKey('yes-qst_1'), findsOneWidget);
    expect(byKey('yes-qst_2'), findsOneWidget);
  });

  // Fault: the reply is lost. The buttons come back, and the same press is the
  // same command, so it counts once.
  testWidgets('a lost answer is tried again as the same command', (
    tester,
  ) async {
    final host = await start(tester, 'the first search asks');
    final stored = host.onAnswer;
    host.onAnswer = (_) => null;
    await press(tester, 'yes-qst_1');
    expect(shown('Not saved yet. Try again.'), findsOneWidget);
    host.onAnswer = stored;
    await press(tester, 'yes-qst_1');
    expect(host.answers, hasLength(2));
    expect(host.answers.first, host.answers.last);
  });

  // Fault: the buttons rest while the answer is on its way, so a second press
  // sends nothing.
  testWidgets('the buttons rest until the answer is stored', (tester) async {
    final host = await start(tester, 'the first search asks');
    await press(tester, 'yes-qst_1');
    // The receipt is here and the chat still shows the question.
    await press(tester, 'no-qst_1');
    expect(host.answers, hasLength(1));
    expect(shown('Not saved yet'), findsNothing);
  });

  // Fault: a second window answered first, or the work was stopped.
  testWidgets('a late answer reads the chat again', (tester) async {
    final host = await start(tester, 'the first search asks');
    host.onAnswer = (_) {
      host.chat = chatOf('an answer with its sources');
      return webExchange(
        'a question that was answered already, or whose work was stopped',
      )['reply'];
    };
    await press(tester, 'yes-qst_1');
    expect(shown('Look this up on the internet?'), findsNothing);
    expect(shown('16.250 rupiah'), findsOneWidget);
    expect(shown('did not accept'), findsNothing);
  });

  // Use: a person switches the language while a question waits.
  testWidgets('switching the language keeps the open question', (tester) async {
    await start(tester, 'the first search asks');
    await chooseLanguage(tester, 'id');
    await settle(tester);
    expect(shown('Cari ini di internet?'), findsOneWidget);
    expect(byKey('yes-qst_1'), findsOneWidget);
  });

  // Use U17, U16. At large print the menu covers the answers. Tab and Enter
  // there must choose a language without answering or sending the draft.
  for (final (from, to, answer) in [('en', 'id', 'no'), ('id', 'en', 'yes')]) {
    testWidgets(
      'keyboard changes language and answers in $to at 200%',
      (tester) async {
        tester.platformDispatcher.textScaleFactorTestValue = 2;
        addTearDown(tester.platformDispatcher.clearAllTestValues);
        final host = WebHost(chatOf('the first search asks'));
        host.chat['turns'][0]['work']['revision'] = '17';
        final state = await pumpApp(
          tester,
          DraftStore(tempDir()),
          host: host,
          languages: [from],
          size: const Size(320, 640),
        );
        host.show(host.chat);
        await settle(tester);

        Future<void> key(LogicalKeyboardKey key) async {
          await tester.sendKeyEvent(key);
          await tester.pumpAndSettle();
        }

        Future<void> tabTo(String target) async {
          for (var i = 0; focusedKey() != target && i < 20; i++) {
            await key(LogicalKeyboardKey.tab);
          }
          expect(focusedKey(), target);
          expect(byKey(target).hitTestable(), findsOneWidget);
        }

        const draft = TextEditingValue(
          text: 'Harga Rp 15.000',
          selection: TextSelection(baseOffset: 9, extentOffset: 15),
        );
        expect(focusedKey(), 'composer');
        tester.testTextInput.updateEditingValue(draft);
        await settle(tester);
        expect(byKey('composer').hitTestable(), findsOneWidget);
        final id = state.snapshot().draftId;
        await tabTo('format');
        await key(LogicalKeyboardKey.enter);
        await key(LogicalKeyboardKey.tab);
        expect(focusedKey(), startsWith('format-'));
        await key(LogicalKeyboardKey.escape);
        expect(state.composer.value, draft);
        await tabTo('language');
        await key(LogicalKeyboardKey.enter);
        await key(LogicalKeyboardKey.escape);
        expect(byKey('lang-device'), findsNothing);
        expect(focusedKey(), 'language');
        await key(LogicalKeyboardKey.enter);
        final menu = tester.semantics.simulatedAccessibilityTraversal().map(
          (n) => n.getSemanticsData(),
        );
        final current = AppLocalizations.of(tester.element(byKey('language')));
        expect(
          menu.map((n) => n.label),
          containsAllInOrder([current.language, 'English', 'Bahasa Indonesia']),
        );
        expect(menu.map((n) => n.label), isNot(contains(current.yesSearch)));
        expect(
          menu
              .singleWhere((n) => n.label == 'Bahasa Indonesia')
              .hasAction(SemanticsAction.tap),
          isTrue,
        );
        // Include a full trip through the menu and back to its first choice.
        for (var i = 0; i < 5; i++) {
          await key(LogicalKeyboardKey.tab);
          expect(focusedKey(), startsWith('lang-'));
        }
        await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
        await key(LogicalKeyboardKey.tab);
        await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
        expect(focusedKey(), startsWith('lang-'));
        await key(LogicalKeyboardKey.escape);
        expect(byKey('lang-device'), findsNothing);
        expect(focusedKey(), 'language');
        await key(LogicalKeyboardKey.enter);
        await tabTo('lang-$to');
        await key(LogicalKeyboardKey.enter);
        expect(focusedKey(), 'language');
        expect(host.answers, isEmpty);
        expect(state.composer.value, draft);
        expect(state.snapshot().draftId, id);
        final t = AppLocalizations.of(tester.element(byKey('language')));
        expect(t.localeName, to);
        expect(shown(t.askSearchTitle), findsOneWidget);

        await tabTo('yes-qst_1');
        final note = tester.getRect(shown(t.askedOnce));
        final chat = tester.getRect(byKey('extras-chat'));
        final yes = tester.getRect(byKey('yes-qst_1'));
        // A fallback font can make the scope and button taller than the
        // viewport. The note is then read by scrolling, with Yes in reach.
        expect(chat.contains(note.center), isTrue);
        if (yes.bottom - note.top <= chat.height) {
          expect(note.top, greaterThanOrEqualTo(chat.top));
        }
        expect(yes.bottom, lessThanOrEqualTo(chat.bottom));
        if (answer == 'no') await tabTo('no-qst_1');
        await key(LogicalKeyboardKey.enter);
        expect(host.answers.single, {
          ...webExchange('yes, and nothing else is asked')['request']! as Map,
          'commandId': host.answers.single['commandId'],
          'expectedRevision': '17',
          'answer': answer,
        });
        expect(state.composer.value, draft);
        expect(state.outbox.requests, isEmpty);
        await tabTo('composer');
        const revised = TextEditingValue(
          text: 'Harga Rp 20.000',
          selection: TextSelection.collapsed(offset: 15),
        );
        tester.testTextInput.updateEditingValue(revised);
        await settle(tester);
        expect(state.composer.value, revised);
        expect(state.snapshot().draftId, id);
        expect(
          host.asked.where((q) => q['operation'] == 'SubmitMessage'),
          isEmpty,
        );
      },
      variant: const TargetPlatformVariant({
        TargetPlatform.android,
        TargetPlatform.macOS,
      }),
    );
  }

  // Use U16, U17, U31. A person taps to change language during composition,
  // then uses the keyboard again. The draft, its target and the question stay.
  testWidgets('changing language by touch keeps a word in progress', (
    tester,
  ) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    final host = WebHost(chatOf('the first search asks'));
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      size: const Size(320, 640),
    );
    host.show(host.chat);
    await settle(tester);
    state.setReplyTarget('msg_1', 'Earlier');
    state.composer.insertReference(
      const Ref.attachment('a1', 'prices.xlsx', '7', digestB),
    );
    final base = state.composer.text;
    final composing = TextEditingValue(
      text: '${base}harga Rp 15.000',
      selection: TextSelection.collapsed(offset: base.length + 5),
      composing: TextRange(start: base.length, end: base.length + 5),
    );
    tester.testTextInput.updateEditingValue(composing);
    await settle(tester);
    final before = state.snapshot().toJson();
    await chooseLanguage(tester, 'id');
    host.show(host.chat);
    await settle(tester);
    expect(focusedKey(), 'composer');
    expect(state.composer.value, composing);
    expect(identities(state.composer.content), ['attachment:a1@7']);
    expect(state.snapshot().toJson(), before);
    expect(
      AppLocalizations.of(tester.element(byKey('language'))).localeName,
      'id',
    );
    expect(byKey('show-question'), findsOneWidget);

    await tester.tap(byKey('language'));
    await tester.pumpAndSettle();
    expect(byKey('lang-device'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pumpAndSettle();
    expect(byKey('lang-device'), findsNothing);
    await press(tester, 'show-question');
    expect(shown('Cari ini di internet?'), findsOneWidget);
    expect(byKey('yes-qst_1'), findsOneWidget);
    expect(host.answers, isEmpty);
    expect(state.outbox.requests, isEmpty);
  });

  // Use U17. The person hears the scope of a lasting yes before either choice.
  testWidgets('the first search explains the lasting permission before Yes', (
    tester,
  ) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    for (final language in ['en', 'id']) {
      await start(
        tester,
        'the first search asks',
        language: language,
        size: const Size(320, 640),
      );
      final t = AppLocalizations.of(tester.element(byKey('language')));
      final read = tester.semantics.simulatedAccessibilityTraversal();
      expect(
        read.map((node) => node.label),
        containsAllInOrder([
          t.askSearchTitle,
          'kurs dolar hari ini',
          t.askedOnce,
          t.yesSearch,
          t.noSearch,
        ]),
      );
      for (final label in [t.yesSearch, t.noSearch]) {
        final node = read.singleWhere((n) => n.label == label);
        expect(node.getSemanticsData().flagsCollection.isButton, isTrue);
        expect(node.getSemanticsData().hasAction(SemanticsAction.tap), isTrue);
      }
    }
  });

  // Use: a person writes while a question arrives. The keyboard stays where
  // they write, Escape answers nothing, and Tab reaches the card.
  testWidgets('the keyboard reaches the question and nothing steals it', (
    tester,
  ) async {
    final host = await start(tester, 'searching');
    await tester.tap(byKey('composer'));
    await tester.pump();
    final writing = FocusManager.instance.primaryFocus;
    host.show(chatOf('the first search asks'));
    await settle(tester);
    expect(FocusManager.instance.primaryFocus, writing);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle(tester);
    expect(host.answers, isEmpty);
    expect(byKey('yes-qst_1'), findsOneWidget);
    var tabs = 0;
    bool onYes() {
      final focused = FocusManager.instance.primaryFocus?.context;
      if (focused == null) return false;
      return find
          .ancestor(
            of: find.byElementPredicate((e) => e == focused),
            matching: byKey('yes-qst_1'),
          )
          .evaluate()
          .isNotEmpty;
    }

    while (!onYes() && tabs < 30) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pump();
      tabs++;
    }
    expect(onYes(), isTrue);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await settle(tester);
    expect(host.answers.single['answer'], 'yes');
  });

  // Use: a person who listens to the screen is told once that a question came.
  testWidgets('a question is announced once', (tester) async {
    final said = <String>[];
    tester.binding.defaultBinaryMessenger.setMockDecodedMessageHandler(
      SystemChannels.accessibility,
      (message) async {
        if (message case {'type': 'announce', 'data': final Map data}) {
          said.add(data['message'] as String);
        }
        return null;
      },
    );
    addTearDown(
      () => tester.binding.defaultBinaryMessenger.setMockDecodedMessageHandler(
        SystemChannels.accessibility,
        null,
      ),
    );
    final host = await start(tester, 'the first search asks');
    host.show(chatOf('the first search asks'));
    await settle(tester);
    expect(said, ['Sandy has a question']);
  });

  // Owner: the card on a phone with large text, in both languages.
  testWidgets('the card holds on a phone with large text', (tester) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    for (final language in ['en-US', 'id-ID']) {
      for (final name in [
        'the first search asks',
        'three addresses at once, one of them unreadable',
      ]) {
        await start(
          tester,
          name,
          language: language,
          size: const Size(390, 844),
        );
        expect(tester.takeException(), isNull, reason: '$language $name');
        await tester.ensureVisible(byKey('no-qst_1'));
        await tester.pump();
        final yes = tester.getRect(byKey('yes-qst_1'));
        final no = tester.getRect(byKey('no-qst_1'));
        expect(no.top, greaterThanOrEqualTo(yes.bottom), reason: 'below');
        expect(no.width, yes.width);
        expect(yes.height, greaterThanOrEqualTo(44));
        expect(no.height, greaterThanOrEqualTo(44));
      }
    }
  });

  // Use: a later message stands below the question. One line above the place
  // to write leads back to it, and the app opens at the question.
  testWidgets('a question under an older message is one press away', (
    tester,
  ) async {
    final chat = chatOf('the first search asks');
    final turns = chat['turns'] as List;
    for (var i = 2; i < 8; i++) {
      turns.add(answeredTurn(i));
    }
    await start(tester, '', chat: chat, size: const Size(800, 700));
    Finder title() => shown('Look this up on the internet?').hitTestable();
    expect(title(), findsOneWidget, reason: 'the app opens at it');
    expect(find.text('Sandy has a question'), findsOneWidget);
    await tester.drag(byKey('extras-chat'), const Offset(0, -3000));
    await settle(tester);
    expect(title(), findsNothing);
    await tester.tap(byKey('show-question'));
    await settle(tester);
    expect(title(), findsOneWidget);
  });

  // Use: a question in sight, under the newest message, needs no second line.
  testWidgets('a question in sight has no line', (tester) async {
    await start(tester, 'the first search asks');
    expect(find.text('Sandy has a question'), findsNothing);
  });

  // Use: a person sees what Sandy is doing.
  testWidgets('the line says what is searched and read', (tester) async {
    // The moment the example was made.
    workClock = () => DateTime.fromMillisecondsSinceEpoch(1766700000000);
    addTearDown(() => workClock = DateTime.now);
    final host = await start(tester, 'searching');
    expect(find.text('Searching for kurs dolar hari ini'), findsOneWidget);
    host.show(chatOf('reading a page'));
    await settle(tester);
    expect(find.text('Reading www.bank.example'), findsOneWidget);
  });

  // Use: an answer with its source, which opens in the browser, and the line
  // that says what went where.
  testWidgets('the sources stand under the answer', (tester) async {
    final opened = <Uri>[];
    await start(
      tester,
      'an answer with its sources',
      ports: Ports(browse: (address) async => opened.add(address)),
    );
    expect(find.text('Sources'), findsOneWidget);
    expect(find.text('Kurs hari ini'), findsOneWidget);
    expect(find.text('news.example.com'), findsOneWidget);
    await tester.tap(find.text('Kurs hari ini'));
    expect(opened, [Uri.parse('https://www.bank.example/kurs')]);
    expect(
      find.text(
        'What Sandy did: searched for “kurs dolar hari ini” with Parallel and '
        'read www.bank.example. You said no to kurs.example.com. Nothing else '
        'was sent to anyone but the AI service you use',
      ),
      findsOneWidget,
    );
    expect(shown('Nothing was sent'), findsNothing);
  });

  // Fault: a page sends Sandy on through other sites. Each was sent something,
  // so each is named before the promise that nothing else was sent.
  testWidgets('a site passed through on the way is named', (tester) async {
    for (final (language, line) in [
      (
        'en-US',
        'What Sandy did: read shop.example and passed through bit.example and '
            'tracker.example. Nothing else was sent to anyone but the AI service '
            'you use',
      ),
      (
        'id-ID',
        'Yang Sandy lakukan: membaca shop.example dan melewati bit.example dan '
            'tracker.example. Tidak ada lagi yang dikirim ke siapa pun selain '
            'layanan AI yang Anda pakai',
      ),
    ]) {
      await start(
        tester,
        '',
        language: language,
        chat: withWeb({
          'searches': <Object?>[],
          'sources': [
            {
              'address': 'https://shop.example/',
              'site': 'shop.example',
              'title': 'Shop',
              'opened': true,
            },
          ],
          'declined': <Object?>[],
          'passed': ['bit.example', 'tracker.example'],
        }),
      );
      expect(shown(line), findsOneWidget, reason: language);
    }
  });

  // Fault: only the way there is known. Something left this computer all the
  // same.
  testWidgets('a way through alone counts as sent', (tester) async {
    await start(
      tester,
      '',
      chat: withWeb({
        'searches': <Object?>[],
        'sources': <Object?>[],
        'declined': <Object?>[],
        'passed': ['bit.example'],
      }),
    );
    expect(shown('passed through bit.example. Nothing else'), findsOneWidget);
    expect(shown('Nothing was sent'), findsNothing);
  });

  // Misuse: a no to words with a number is not a no to searching, so a search
  // for other words can stand beside it.
  testWidgets('declined words are named as declined', (tester) async {
    for (final (language, line) in [
      (
        'en-US',
        'searched for “cara cek rekening” with Parallel. You said no to '
            'searching for “rekening 1234567890”.',
      ),
      (
        'id-ID',
        'mencari “cara cek rekening” lewat Parallel. Anda menolak pencarian '
            '“rekening 1234567890”.',
      ),
    ]) {
      await start(
        tester,
        '',
        language: language,
        chat: withWeb({
          'searches': [
            {
              'words': 'cara cek rekening',
              'with': ['Parallel'],
            },
          ],
          'sources': <Object?>[],
          'declined': <Object?>[],
          'declinedWords': ['rekening 1234567890'],
        }),
      );
      expect(shown(line), findsOneWidget, reason: language);
    }
  });

  // Misuse: a letter asks for three addresses. Tab goes through the cards from
  // the first to the last and then to the place to write, also when the cards
  // are out of sight above a later message, and in a window too short to keep
  // the place to write docked.
  testWidgets('Tab goes through the open questions in their order', (
    tester,
  ) async {
    const name = 'three addresses at once, one of them unreadable';
    for (final (later, height) in [
      (0, 600.0),
      (6, 600.0),
      (0, 340.0),
      (6, 340.0),
    ]) {
      final chat = chatOf(name);
      for (var i = 0; i < later; i++) {
        (chat['turns'] as List).add(answeredTurn(i));
      }
      await start(tester, '', chat: chat, size: Size(800, height));
      if (later > 0) {
        // The chat, which in a short window holds the place to write too.
        await tester.drag(byKey('extras-chat'), const Offset(0, -3000));
        await settle(tester);
      }
      await tester.ensureVisible(
        find.byKey(const Key('composer'), skipOffstage: false),
      );
      await tester.pump();
      await tester.tap(byKey('composer'));
      await tester.pump();
      final reached = <String>[];
      for (var i = 0; i < 40; i++) {
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await settle(tester);
        final at = focusedKey();
        reached.add(at);
        if (at == 'composer') break;
      }
      expect(
        reached.where((key) => RegExp('^(yes|no)-|^composer').hasMatch(key)),
        [
          'yes-qst_1',
          'no-qst_1',
          'yes-qst_2',
          'no-qst_2',
          'yes-qst_3',
          'no-qst_3',
          'composer',
        ],
        reason: '$later later messages at $height: $reached',
      );
    }
  });

  // Fault: both companies fail. The line says so and claims nothing false.
  testWidgets('a failed search is said under the answer', (tester) async {
    await start(tester, 'a failed search', language: 'id-ID');
    expect(
      find.textContaining(
        'mencoba mencari “kurs dolar hari ini” lewat Parallel dan Exa, tanpa '
        'hasil',
      ),
      findsOneWidget,
    );
    expect(shown('Tidak ada yang dikirim'), findsNothing);
    expect(find.text('Sumber'), findsNothing);
  });

  // Use: after a no there is an answer, and the line under it says that nothing
  // was searched for and nothing left.
  testWidgets('a no to searching is said under the answer', (tester) async {
    await start(
      tester,
      'an answer without the search the person said no to',
      language: 'id-ID',
    );
    expect(
      find.text(
        'Yang Sandy lakukan: hanya menulis jawaban ini. Anda menolak '
        'pencarian. Tidak ada yang dikirim ke siapa pun selain layanan AI '
        'yang Anda pakai',
      ),
      findsOneWidget,
    );
  });

  // Fault: a page does not come. Its site was asked all the same, so it is
  // named before the promise that nothing else was sent.
  testWidgets('a site that gave no page is named', (tester) async {
    await start(tester, 'a page that did not come');
    expect(
      find.text(
        'What Sandy did: got no page from www.bank.example. Nothing else was '
        'sent to anyone but the AI service you use',
      ),
      findsOneWidget,
    );
  });

  // Fault: both companies failed a moment ago, so none is asked.
  testWidgets('a search nobody was asked for is said', (tester) async {
    await start(tester, 'a search that could not be made');
    expect(
      find.text(
        'What Sandy did: could not search for “harga emas”. Nothing was sent '
        'to anyone but the AI service you use',
      ),
      findsOneWidget,
    );
  });

  // Use: a person reads an answer with its sources on a phone. In brackets the
  // site is enough, as the list below opens the page. An address that the
  // person asked for stays whole, and so does one that nobody looked at.
  test('an address in brackets is shown by its site', () {
    const page = 'https://www.bank.example/kurs/hari-ini?mata=usd';
    const planet = 'https://ensiklopedia.example/wiki/Merkurius_(planet)';
    const sources = [
      Source(page, 'www.bank.example', 'Kurs', opened: true),
      Source(planet, 'ensiklopedia.example', 'Merkurius', opened: false),
    ];
    for (final (text, shown) in const [
      ('Rp 16.250 ($page).', 'Rp 16.250 (bank.example).'),
      ('Rp 16.250 (sumber: $page).', 'Rp 16.250 (sumber: bank.example).'),
      (
        'Menurut **bank.example** ($page) naik',
        'Menurut **bank.example** naik',
      ),
      ('[Kurs]($page)', '[Kurs](bank.example)'),
      ('[bank.example]($page)', 'bank.example'),
      ('Ini tautannya: $page', 'Ini tautannya: $page'),
      ('Lihat (https://lain.example/x)', 'Lihat (https://lain.example/x)'),
      ('($page), ($page)', '(bank.example), (bank.example)'),
      ('Terkecil ($planet)', 'Terkecil (ensiklopedia.example)'),
      ('($page,$planet)', '(bank.example,ensiklopedia.example)'),
      ('(sumber: [Kurs]($page))', '(sumber: [Kurs](bank.example))'),
      ('([bank.example]($page))', '(bank.example)'),
      ('(menurut bank.example ($page))', '(menurut bank.example)'),
      (
        '(lihat ($page), $planet)',
        '(lihat (bank.example), ensiklopedia.example)',
      ),
      (
        '($page, $page; dan $page)',
        '(bank.example, bank.example; dan bank.example)',
      ),
      (
        '|[bank.example]($page)|[Kurs]($page)|',
        '|bank.example|[Kurs](bank.example)|',
      ),
    ]) {
      expect(citedBySite(text, sources), shown);
    }
    // Use: a person asks for links to paste into their own site.
    for (final code in [
      '```\n[Kurs]($page)\n```',
      '```\n($page)',
      '`($page)`',
      '(jalankan `curl $page | jq` di terminal)',
      "```js\nconst f = '```';\nlink($page)\n```",
    ]) {
      expect(citedBySite(code, sources), code);
    }
  });

  // Use: a person compares offers. Every site that was read is named, however
  // many there are.
  testWidgets('no site that was read is only counted', (tester) async {
    final chat = chatOf('an answer with its sources');
    final sites = [for (var i = 1; i < 6; i++) 'shop$i.example'];
    chat['turns'][0]['reply']['web']['sources'] = [
      for (final site in sites)
        {
          'address': 'https://$site/',
          'site': site,
          'title': 'Offer',
          'opened': true,
        },
    ];
    await start(tester, '', chat: chat);
    expect(
      shown(
        'read shop1.example, shop2.example, shop3.example, shop4.example and '
        'shop5.example.',
      ),
      findsOneWidget,
    );
  });

  // Use: a person turns search off and on again in the menu of the box. A yes
  // there says the same as the first question: who gets the words, and that
  // they may keep them and learn from them. Until then the switch says that
  // Sandy asks, or that nothing is searched for.
  testWidgets('search is turned off and on in the menu', (tester) async {
    final host = await start(tester, 'the first search asks');
    await tester.tap(byKey('add'));
    await settle(tester);
    for (final (allow, says) in const [
      (false, 'Sandy asks you first'),
      (true, 'Sandy does not search the internet'),
    ]) {
      expect(find.text('Search the internet'), findsOneWidget);
      expect(find.text(says), findsOneWidget);
      await tester.tap(byKey('search-switch'));
      await settle(tester);
      expect(host.asked.lastWhere((r) => r['operation'] == 'ControlSearch'), {
        ...webExchange(allow ? 'turn search on' : 'turn search off')['request']!
            as Map,
      });
    }
  });

  // Use: a person only tries the switch, off and on again. That is a yes for
  // good, so the line says that Sandy no longer asks.
  testWidgets('search that no longer asks says so', (tester) async {
    for (final (language, says) in const [
      (
        'en-US',
        'Sandy searches without asking again. The words go to Parallel or Exa, '
            'who may keep and learn from them',
      ),
      (
        'id-ID',
        'Sandy mencari tanpa bertanya lagi. Kata-kata dikirim ke Parallel atau '
            'Exa, yang boleh menyimpan dan mempelajarinya',
      ),
    ]) {
      final chat = chatOf('searching');
      chat['search']['state'] = 'on';
      await start(tester, '', chat: chat, language: language);
      await tester.tap(byKey('add'));
      await settle(tester);
      expect(find.text(says), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
    }
  });

  // Fault: a program that cannot search says nothing of it, so there is no
  // switch.
  testWidgets('without search there is no switch', (tester) async {
    final chat = chatOf('searching')..remove('search');
    await start(tester, '', chat: chat);
    await tester.tap(byKey('add'));
    await settle(tester);
    expect(byKey('menu-files'), findsOneWidget);
    expect(find.text('Search the internet'), findsNothing);
  });
}
