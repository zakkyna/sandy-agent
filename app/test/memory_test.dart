import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' show FilledButton;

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
  // Owner, 30 December: "tinggal button click import gitu, misal milih chatgpt dan
  // claude, langsung jalankan prompt ketika klik, loading dan success import".
  testWidgets('one press imports from the chosen programs', (tester) async {
    final (host, _) = await _open(tester);
    host.skills = const [];
    await _press(tester, 'guest-agree');
    void show(List<Object?> recalls, [List<Object?> memory = const []]) => host
      ..recalls = recalls
      ..memory = memory
      ..show(
        brain: {
          ...ready,
          'chosen': ['chatgpt', 'claude'],
          'assistants': [
            _claude,
            {..._claude, 'assistant': 'chatgpt'},
            {..._claude, 'assistant': 'gemini', 'state': 'missing'},
          ],
        },
      );
    show([]);
    await _wait(tester);
    // Owner, 30 December: "yang simple dong, yang orang awam langsung paham".
    // Nothing is chosen again: one thing to press, or not now.
    expect(find.textContaining('told ChatGPT and Claude'), findsOneWidget);
    expect(find.byType(FilledButton), findsOneWidget);
    expect(byKey('memory-sites'), findsNothing);
    expect(byKey('memory-copy'), findsNothing);
    await _press(tester, 'memory-import');
    final asked = [
      for (final request in host.asked)
        if (request['ask'] case final String ask) (request['source'], ask),
    ];
    expect(asked.map((one) => one.$1), ['chatgpt_app', 'claude_app']);
    expect(asked.first.$2, startsWith('I want to continue in a different AI'));
    show(host.recalls);
    await _wait(tester);
    expect(byKey('memory-import'), findsNothing);
    expect(find.text('Asking ChatGPT and Claude'), findsOneWidget);

    // Fault: the plan of the owner's ChatGPT was used up that week.
    show(
      [
        {'source': 'chatgpt_app', 'state': 'limit'},
      ],
      [
        {'source': 'claude_app', 'text': 'Lives in Bandung', 'at': 1},
      ],
    );
    await _wait(tester);
    expect(find.text('Sandy knows you now'), findsOneWidget);
    expect(find.text('Used up for now'), findsOneWidget);
    // It is not asked again by itself.
    expect(byKey('memory-import'), findsNothing);
    await _press(tester, 'memory-claudeApp');
    expect(find.text('Lives in Bandung'), findsOneWidget);
    await _press(tester, 'memory-back');
    await _press(tester, 'memory-done');
    expect(byKey('memory'), findsNothing);
  });

  // Fault: the notes of the owner's Gemini were empty, and an answer can fail.
  testWidgets('without an answer there is always a next step', (tester) async {
    final (host, _) = await _open(tester);
    host.skills = const [];
    await _press(tester, 'guest-agree');
    void show(String state) => host
      ..recalls = [
        {'source': 'claude_app', 'state': state},
      ]
      ..show(
        brain: {
          ...ready,
          'chosen': ['claude'],
          'assistants': [_claude],
        },
      );
    show('failed');
    await _wait(tester);
    expect(find.text('Nothing to bring yet'), findsOneWidget);
    await _press(tester, 'memory-import');
    expect(host.asked.last['source'], 'claude_app');
    show('nothing');
    await _wait(tester);
    expect(byKey('memory-import'), findsNothing);
    await _press(tester, 'memory-sites');
    expect(byKey('memory-put'), findsOneWidget);
    await _press(tester, 'memory-steps-back');
    await _press(tester, 'memory-done');
    expect(byKey('memory'), findsNothing);
  });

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
    expect(_copied, startsWith('I want to continue in a different AI'));
    // Fault: pasting before the answer was copied would keep the request.
    await _press(tester, 'memory-put');
    expect(find.text('Copy its answer first.'), findsOneWidget);
    expect(byKey('memory-words'), findsNothing);
    _copied = ' - Likes tea\n- Lives in Bandung\n';
    await _press(tester, 'memory-put');
    // The person reads it, and takes out what Sandy need not know.
    await tester.enterText(byKey('memory-words'), '- Likes tea');
    await tester.pump();
    expect(_kept(host), isEmpty);
    await _press(tester, 'memory-keep');
    expect(_kept(host), [('chatgpt', '- Likes tea')]);
    expect(byKey('memory-chatgpt'), findsOneWidget);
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
    expect(byKey('memory-chatgpt'), findsNothing);
  });

  // Owner, 30 December: "kok ga ada copy prompt nya? dan kok milih? kenapa ga bisa
  // semuanya?"
  testWidgets('one message is copied in sight and goes to all of them', (
    tester,
  ) async {
    final (host, opened) = await _open(tester);
    await _press(tester, 'guest-agree');
    expect(
      find.textContaining('I want to continue in a different AI'),
      findsOneWidget,
    );
    await _press(tester, 'memory-copy');
    expect(_copied, startsWith('I want to continue in a different AI'));
    expect(find.text('Copied'), findsOneWidget);
    await _press(tester, 'memory-go-chatgpt');
    _copied = '- Likes tea';
    await _press(tester, 'memory-put');
    await _press(tester, 'memory-keep');
    await _press(tester, 'memory-go-claude');
    expect(opened.pages, hasLength(2));
    _copied = '- Likes tea';
    // Fault: the answer of the other one is still in the clipboard.
    await _press(tester, 'memory-put');
    expect(find.text('Copy its answer first.'), findsOneWidget);
    _copied = '- Works on Thursdays';
    await _press(tester, 'memory-put');
    await _press(tester, 'memory-keep');
    expect(_kept(host), [
      ('chatgpt', '- Likes tea'),
      ('claude', '- Works on Thursdays'),
    ]);
    expect(byKey('memory-chatgpt'), findsOneWidget);
    expect(byKey('memory-claude'), findsOneWidget);
  });

  // Fault: the phone does not let Sandy read the clipboard. It can be typed.
  testWidgets('an answer can be written by hand', (tester) async {
    final (host, _) = await _open(tester);
    await _press(tester, 'guest-agree');
    await _press(tester, 'memory-put');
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
    await _press(tester, 'memory-put');
    expect(find.textContaining('8001'), findsOneWidget);
    await _press(tester, 'memory-keep');
    expect(_kept(host), isEmpty);
  });

  // Owner, 28 December: "bangun ingatan otomatis, supaya tidak perlu ganti sesi".
  // Owner, 30 December: "Tidak perlu ada tombol Forget" under an answer.
  testWidgets(
    'what Sandy noted is told under its answer and taken back on its page',
    (tester) async {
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
      expect(byKey('forget-n1'), findsNothing);

      await _press(tester, 'brain');
      await _press(tester, 'memory-open');
      expect(find.textContaining('Tinggal di Bandung'), findsOneWidget);
      await _press(tester, 'forget-n2');
      expect(host.asked.last['id'], 'n2');
      expect(host.asked.last['source'], 'chat');
      expect(host.asked.last['text'], '');
      expect(find.textContaining('Tinggal di Bandung'), findsNothing);
      await _press(tester, 'forget-n1');
      expect(host.asked.last['id'], 'n1');
      await _press(tester, 'memory-done');
      expect(find.textContaining('Rapat mingguan: Kamis'), findsNothing);
    },
  );
}
