import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'chat_test.dart' hide main;

final _offer = 'kilo-free-text-v1:${'0123456789abcdef' * 2}';
const _claude = {'assistant': 'claude', 'state': 'ready', 'cost': 'plan'};

/// What the person has in the clipboard.
String? _copied;

Future<(FakeHost, Opened)> _open(
  WidgetTester tester, {
  List<Object?>? memory = const [],
}) async {
  _copied = null;
  final messenger = tester.binding.defaultBinaryMessenger;
  messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
    if (call.method == 'Clipboard.setData') {
      _copied = (call.arguments as Map)['text'] as String;
    }
    if (call.method == 'Clipboard.getData' && _copied != null) {
      return {'text': _copied};
    }
    return null;
  });
  addTearDown(
    () => messenger.setMockMethodCallHandler(SystemChannels.platform, null),
  );
  final (host, opened) = await start(tester, brain: ready);
  host
    ..memory = memory
    ..programs = [_claude]
    ..show(
      brain: {
        'state': 'missing',
        'ways': offeredWays,
        'guestOffer': _offer,
        'assistants': <Object?>[],
      },
    );
  await _wait(tester);
  return (host, opened);
}

Future<void> _wait(WidgetTester tester) async {
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 300));
  }
}

Future<void> _press(WidgetTester tester, String key) async {
  await tester.ensureVisible(byKey(key));
  await tester.pump(const Duration(milliseconds: 300));
  await tester.tap(byKey(key));
  await _wait(tester);
}

Iterable<Object?> _kept(FakeHost host) => [
  for (final request in host.asked)
    if (request['operation'] == 'ControlMemory')
      (request['source'], request['text']),
];

void main() {
  // Owner, 28 December: "impor memory dulu, taruh setelah pilih AI".
  testWidgets('what another AI knows comes in after the AI is chosen', (
    tester,
  ) async {
    final (host, opened) = await _open(tester);
    await _press(tester, 'guest-agree');
    expect(byKey('memory'), findsOneWidget);
    // Opening one copies the request as well, to be pasted there.
    await _press(tester, 'memory-go-chatgpt');
    expect(opened.pages, [Uri.parse('https://chatgpt.com/')]);
    expect(_copied, startsWith('Help me continue my work'));
    // Fault: pasting before the answer was copied would keep the request.
    await _press(tester, 'memory-put-chatgpt');
    expect(find.text('Copy its answer first.'), findsOneWidget);
    expect(byKey('memory-words'), findsNothing);
    _copied = ' - Likes tea\n- Lives in Bandung\n';
    await _press(tester, 'memory-put-chatgpt');
    // The person reads it, and takes out what Sandy need not know.
    await tester.enterText(byKey('memory-words'), '- Likes tea');
    await tester.pump();
    expect(_kept(host), isEmpty);
    await _press(tester, 'memory-keep');
    expect(_kept(host), [('chatgpt', '- Likes tea')]);
    expect(find.text('Saved'), findsOneWidget);
    await _press(tester, 'memory-done');
    expect(byKey('memory'), findsNothing);
    expect(byKey('composer'), findsOneWidget);
    // Later it can be read again, and forgotten.
    await _press(tester, 'brain');
    await _press(tester, 'memory-open');
    await _press(tester, 'memory-chatgpt');
    expect(opened.pages, hasLength(1));
    expect(find.text('- Likes tea'), findsOneWidget);
    await _press(tester, 'memory-forget');
    expect(_kept(host).last, ('chatgpt', ''));
    expect(find.text('Saved'), findsNothing);
  });

  // Owner, 30 December: "kok ga ada copy prompt nya? dan kok milih? kenapa ga bisa
  // semuanya?"
  testWidgets('one message is copied in sight and goes to all of them', (
    tester,
  ) async {
    final (host, opened) = await _open(tester);
    await _press(tester, 'guest-agree');
    expect(find.textContaining('Help me continue my work'), findsOneWidget);
    await _press(tester, 'memory-copy');
    expect(_copied, startsWith('Help me continue my work'));
    expect(find.text('Copied'), findsOneWidget);
    await _press(tester, 'memory-go-chatgpt');
    await _press(tester, 'memory-go-claude');
    expect(opened.pages, hasLength(2));
    _copied = '- Likes tea';
    await _press(tester, 'memory-put-chatgpt');
    await _press(tester, 'memory-keep');
    // Fault: the answer of the other one is still in the clipboard.
    await _press(tester, 'memory-put-claude');
    expect(find.text('Copy its answer first.'), findsOneWidget);
    _copied = '- Works on Thursdays';
    await _press(tester, 'memory-put-claude');
    await _press(tester, 'memory-keep');
    expect(_kept(host), [
      ('chatgpt', '- Likes tea'),
      ('claude', '- Works on Thursdays'),
    ]);
    expect(find.text('Saved'), findsNWidgets(2));
  });

  // Fault: the phone does not let Sandy read the clipboard. It can be typed.
  testWidgets('an answer can be written by hand', (tester) async {
    final (host, _) = await _open(tester);
    await _press(tester, 'guest-agree');
    await _press(tester, 'memory-put-other');
    await tester.enterText(byKey('memory-words'), '- Likes tea');
    await tester.pump();
    await _press(tester, 'memory-keep');
    expect(_kept(host), [('other', '- Likes tea')]);
  });

  // Owner: it can be skipped. An older program that cannot remember never asks.
  testWidgets('it can be skipped, and is not asked for in vain', (
    tester,
  ) async {
    final (host, _) = await _open(tester);
    await _press(tester, 'guest-agree');
    await _press(tester, 'memory-done');
    expect(byKey('composer'), findsOneWidget);
    expect(_kept(host), isEmpty);
  });
  testWidgets('a program that cannot remember is not asked to', (tester) async {
    await _open(tester, memory: null);
    await _press(tester, 'guest-agree');
    expect(byKey('memory'), findsNothing);
    await _press(tester, 'brain');
    expect(byKey('memory-open'), findsNothing);
  });

  // Misuse: a whole export of all chats is pasted. It says how much is too much,
  // and nothing is cut without the person seeing it.
  testWidgets('too much is said and not kept', (tester) async {
    final (host, _) = await _open(tester);
    await _press(tester, 'guest-agree');
    _copied = 'a' * 8001;
    await _press(tester, 'memory-put-other');
    expect(find.textContaining('8001'), findsOneWidget);
    await _press(tester, 'memory-keep');
    expect(_kept(host), isEmpty);
  });

  // Owner, 28 December: "bangun ingatan otomatis, supaya tidak perlu ganti sesi".
  testWidgets('what Sandy noted stands under its answer and can be forgotten', (
    tester,
  ) async {
    final (host, _) = await start(
      tester,
      brain: ready,
      turns: [
        turn(
          'm1',
          'Rapat kami tiap Kamis.',
          work: work('finished'),
          reply: answer('Baik.'),
        ),
      ],
    );
    Map<String, Object?> note(String id, String? of, String text) => {
      'source': 'chat',
      'id': id,
      'messageId': ?of,
      'text': text,
      'at': 1,
    };
    host
      ..memory = [
        note('n1', 'm1', 'Rapat mingguan: Kamis'),
        // Its request is not in this chat any more.
        note('n2', null, 'Tinggal di Bandung'),
      ]
      ..show();
    await _wait(tester);
    expect(find.textContaining('Rapat mingguan: Kamis'), findsOneWidget);
    expect(find.textContaining('Tinggal di Bandung'), findsNothing);

    await _press(tester, 'brain');
    await _press(tester, 'memory-open');
    expect(find.textContaining('Tinggal di Bandung'), findsOneWidget);
    await _press(tester, 'forget-n2');
    expect(host.asked.last['id'], 'n2');
    expect(host.asked.last['source'], 'chat');
    expect(host.asked.last['text'], '');
    expect(find.textContaining('Tinggal di Bandung'), findsNothing);
    await _press(tester, 'memory-done');

    await _press(tester, 'forget-n1');
    expect(host.asked.last['id'], 'n1');
    expect(find.textContaining('Rapat mingguan: Kamis'), findsNothing);
  });
}
