import 'dart:ui' show PointerDeviceKind;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/general.dart';

import 'chat_test.dart' hide main;

final _offer = 'kilo-free-text-v1:${'0123456789abcdef' * 2}';

Map<String, Object?> _one(
  String name,
  String state, [
  String cost = 'unstated',
]) => {'assistant': name, 'state': state, 'cost': cost};

/// As on the owner's computer, with one that this app does not know yet.
final _programs = [
  _one('chatgpt', 'ready', 'plan'),
  _one('claude', 'ready', 'plan'),
  _one('gemini', 'ready'),
  _one('grok', 'signed_out'),
  _one('qwen', 'ready', 'per_use'),
  _one('kimi', 'missing'),
  _one('newer', 'ready', 'plan'),
];

/// Before anybody looked for programs.
Map<String, Object?> _brain({required bool computer}) => {
  'state': 'missing',
  'ways': offeredWays,
  'guestOffer': _offer,
  if (computer) 'assistants': <Object?>[],
};

Future<FakeHost> _open(WidgetTester tester, {bool computer = true}) async {
  final (host, _) = await start(tester, brain: ready);
  host
    ..programs = computer ? _programs : null
    ..show(brain: _brain(computer: computer));
  await _wait(tester);
  return host;
}

/// One program is still being asked.
Future<FakeHost> _search(WidgetTester tester) async {
  final (host, _) = await start(tester, brain: ready);
  host
    ..programs = [
      _programs.first,
      _one('claude', 'checking'),
      ..._programs.skip(2),
    ]
    ..show(brain: _brain(computer: true));
  await _wait(tester);
  return host;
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

String? _number(WidgetTester tester, String key) => tester
    .widgetList<Text>(
      find.descendant(of: byKey(key), matching: find.byType(Text)),
    )
    .map((text) => text.data)
    .where((words) => int.tryParse(words!) != null)
    .firstOrNull;

/// The rows from the top down.
List<String> _rows(WidgetTester tester) {
  final keys = [
    for (final one in [..._programs.map((one) => one['assistant']), 'free'])
      'ai-$one',
  ].where((key) => byKey(key).evaluate().isNotEmpty).toList();
  double top(String key) => tester.getTopLeft(byKey(key)).dy;
  keys.sort((a, b) => top(a).compareTo(top(b)));
  return [for (final key in keys) key.substring(3)];
}

Future<void> _drag(WidgetTester tester, String key, double rows) async {
  final height = tester.getSize(byKey(key)).height;
  final finger = await tester.startGesture(
    tester.getCenter(byKey(key)),
    kind: PointerDeviceKind.mouse,
  );
  for (var i = 0; i < 10; i++) {
    await finger.moveBy(Offset(0, rows * height / 10));
    await tester.pump(const Duration(milliseconds: 30));
  }
  await finger.up();
  await _wait(tester);
}

void _to(WidgetTester tester, AppLifecycleState state) =>
    tester.binding.handleAppLifecycleStateChanged(state);

List<Object?> _choices(FakeHost host) => [
  for (final r in host.asked)
    if (r['control'] == 'choose') r['assistants'],
];

String? _kept(WidgetTester tester) => tester
    .state<GeneralScreenState>(find.byType(GeneralScreen))
    .widget
    .store
    .settings()
    .freeAi;

void main() {
  // Owner: the first page asks which AI is used, several at once, with those on
  // the computer found by themselves. What costs extra is never chosen for them.
  testWidgets('the first page offers what is on the computer', (tester) async {
    final host = await _open(tester);
    expect(_number(tester, 'ai-chatgpt'), '1');
    expect(_number(tester, 'ai-claude'), '2');
    expect(_number(tester, 'ai-gemini'), null);
    expect(_number(tester, 'ai-qwen'), null);
    expect(_number(tester, 'ai-free'), '3');
    // The order is that of the presses.
    await _press(tester, 'ai-gemini');
    await _press(tester, 'ai-chatgpt');
    expect(_number(tester, 'ai-claude'), '1');
    expect(_number(tester, 'ai-gemini'), '2');
    expect(_choices(host), isEmpty);
    await _press(tester, 'guest-agree');
    expect(_choices(host), [
      ['claude', 'gemini'],
    ]);
    expect(_kept(tester), 'kilo-free-text-v1');
    expect(byKey('ai-choice'), findsNothing);
    expect(byKey('composer'), findsOneWidget);
    // They can be changed later, beginning with what is used now.
    await _press(tester, 'brain');
    expect(find.text('Claude, Gemini'), findsOneWidget);
    await _press(tester, 'ai-choose');
    expect(_number(tester, 'ai-claude'), '1');
    await _press(tester, 'ai-claude');
    await _press(tester, 'ai-free');
    await _press(tester, 'guest-agree');
    expect(_choices(host).last, ['gemini']);
    expect(_kept(tester), '');
  });

  // Owner: the free one alone is enough to start.
  testWidgets('the free AI alone needs no program', (tester) async {
    final host = await _open(tester);
    await _press(tester, 'ai-chatgpt');
    await _press(tester, 'ai-claude');
    // Owner: only then a window says what the free one does with the words.
    await _press(tester, 'guest-agree');
    expect(byKey('ai-free-ask'), findsOneWidget);
    await _press(tester, 'ai-free-no');
    expect(_kept(tester), null);
    expect(byKey('ai-choice'), findsOneWidget);
    await _press(tester, 'guest-agree');
    await _press(tester, 'ai-free-yes');
    expect(_choices(host), isEmpty);
    expect(_kept(tester), 'kilo-free-text-v1');
    expect(byKey('composer'), findsOneWidget);
  });

  // Use: the owner's own trial of 28 December 2026. "Not now" was pressed, the
  // app was opened again, and the choice was nowhere to be found.
  testWidgets('the choice is in the menu after "not now"', (tester) async {
    final host = await _open(tester);
    await _press(tester, 'guest-later');
    expect(byKey('ai-choice'), findsNothing);
    host.show(brain: _brain(computer: true));
    await _wait(tester);
    await _press(tester, 'agent-options');
    await _press(tester, 'ai-choose');
    expect(byKey('ai-choice'), findsOneWidget);
    await _press(tester, 'guest-later');
    expect(byKey('ai-choice'), findsNothing);
  });

  // Use: the owner's own trial of 28 December 2026. The list came first and
  // filled itself bit by bit. Until all is known there is only Sandy, looking.
  testWidgets('the list comes when the search is over', (tester) async {
    final host = await _search(tester);
    expect(byKey('ai-search'), findsOneWidget);
    expect(find.text('Please wait a moment'), findsOneWidget);
    for (final key in ['ai-choice', 'ai-chatgpt', 'ai-free', 'guest-agree']) {
      expect(byKey(key), findsNothing);
    }
    host.show(brain: {...host.brain, 'assistants': _programs});
    await _wait(tester);
    expect(byKey('ai-search'), findsNothing);
    expect(_number(tester, 'ai-claude'), '2');
  });

  // Fault: a program that does not answer must not keep the person out.
  testWidgets('one that never answers does not hold up the page', (
    tester,
  ) async {
    await _search(tester);
    await tester.pump(const Duration(seconds: 25));
    await _wait(tester);
    expect(byKey('ai-search'), findsNothing);
    expect(_number(tester, 'ai-chatgpt'), '1');
    expect(_number(tester, 'ai-claude'), null);
    expect(byKey('guest-later'), findsOneWidget);
  });

  // Owner, after the trial of 28 December 2026: the setup acts instead of giving
  // instructions. One press opens the sign-in; coming back is enough for the rest.
  testWidgets('a press opens the sign-in and coming back uses it', (
    tester,
  ) async {
    final host = await _open(tester);
    await _press(tester, 'ai-sign-in-grok');
    expect(host.asked.last['control'], 'open_sign_in');
    expect(host.asked.last['assistants'], ['grok']);
    expect(find.text('Waiting for your sign-in'), findsOneWidget);
    host.programs = [
      for (final one in _programs)
        one['assistant'] == 'grok' ? _one('grok', 'ready') : one,
    ];
    _to(tester, AppLifecycleState.inactive);
    await _wait(tester);
    expect(_number(tester, 'ai-grok'), null);
    _to(tester, AppLifecycleState.resumed);
    await _wait(tester);
    expect(find.text('Waiting for your sign-in'), findsNothing);
    expect(_number(tester, 'ai-grok'), '3');
    expect(_number(tester, 'ai-free'), '4');
  });

  // Fault: the program was removed since it was found.
  testWidgets('a sign-in that does not open is said', (tester) async {
    final host = await _open(tester);
    host.opensWindow = false;
    await _press(tester, 'ai-sign-in-grok');
    expect(find.textContaining('didn’t open'), findsOneWidget);
    expect(find.text('Waiting for your sign-in'), findsNothing);
  });

  // Owner, 28 December 2026: what is ticked goes up by itself, the top one is
  // number 1, and what is unticked goes back to where it was.
  testWidgets('a ticked one goes up and an unticked one goes back', (
    tester,
  ) async {
    await _open(tester);
    const before = [
      ...['chatgpt', 'claude', 'free', 'gemini', 'grok', 'qwen', 'kimi'],
    ];
    expect(_rows(tester), before);
    await _press(tester, 'ai-qwen');
    expect(_rows(tester).take(5), [
      ...['chatgpt', 'claude', 'qwen', 'free', 'gemini'],
    ]);
    expect(_number(tester, 'ai-qwen'), '3');
    await _press(tester, 'ai-qwen');
    expect(_rows(tester), before);
    await _press(tester, 'ai-chatgpt');
    expect(_rows(tester).take(4), ['claude', 'free', 'chatgpt', 'gemini']);
    // The free one stands in for those that are here, so it stays with them.
    await _press(tester, 'ai-free');
    expect(_rows(tester), [
      ...['claude', 'chatgpt', 'gemini', 'grok', 'qwen', 'free', 'kimi'],
    ]);
  });

  // Owner, 28 December 2026: the order is made by dragging.
  testWidgets('dragging changes who goes first', (tester) async {
    final host = await _open(tester);
    await _press(tester, 'ai-gemini');
    await _drag(tester, 'ai-gemini', -2.2);
    expect(_rows(tester).take(4), ['gemini', 'chatgpt', 'claude', 'free']);
    expect(_number(tester, 'ai-gemini'), '1');
    expect(_number(tester, 'ai-claude'), '3');
    // Misuse: dropped among those that are not in use, it is the last in use.
    await _drag(tester, 'ai-gemini', 5);
    expect(_rows(tester).take(4), ['chatgpt', 'claude', 'gemini', 'free']);
    // Misuse: one that is not in use cannot be dragged into a turn.
    await _drag(tester, 'ai-qwen', -5);
    expect(_number(tester, 'ai-qwen'), null);
    await _drag(tester, 'ai-claude', -1.2);
    await _press(tester, 'guest-agree');
    expect(_choices(host).last, ['claude', 'chatgpt', 'gemini']);
  });

  // Owner, 28 December 2026: there is a search box, also for the maker's name.
  testWidgets('the search box finds an AI by its name or maker', (
    tester,
  ) async {
    await _open(tester);
    Future<void> type(String words) async {
      await tester.enterText(byKey('ai-find'), words);
      await _wait(tester);
    }

    await type(' OpenAI ');
    expect(_rows(tester), ['chatgpt']);
    expect(_number(tester, 'ai-chatgpt'), '1');
    await type('moonshot');
    expect(_rows(tester), ['kimi']);
    await type('toaster');
    expect(find.text('No AI with that name'), findsOneWidget);
    await _press(tester, 'ai-find-clear');
    expect(_rows(tester).length, 7);
  });

  // Owner, 28 December 2026: "Install" opens Terminal and installs the AI, not
  // a website. Coming back is enough to use it.
  testWidgets('a press installs an AI and coming back uses it', (tester) async {
    final host = await _open(tester);
    await _press(tester, 'ai-get-kimi');
    expect(host.asked.last['control'], 'install');
    expect(host.asked.last['assistants'], ['kimi']);
    expect(find.text('Installing in Terminal'), findsOneWidget);
    // Fault: they come back and it is not there. The maker's page is the way on.
    _to(tester, AppLifecycleState.inactive);
    _to(tester, AppLifecycleState.resumed);
    host.show(
      brain: {
        ...host.brain,
        'assistants': [_programs.first, _one('kimi', 'checking')],
      },
    );
    await _wait(tester);
    host.show(brain: {...host.brain, 'assistants': _programs});
    await _wait(tester);
    expect(find.text('Not installed yet'), findsOneWidget);
    expect(byKey('ai-page-kimi'), findsOneWidget);
    host.programs = [
      for (final one in _programs)
        one['assistant'] == 'kimi' ? _one('kimi', 'ready') : one,
    ];
    _to(tester, AppLifecycleState.inactive);
    _to(tester, AppLifecycleState.resumed);
    await _wait(tester);
    expect(_number(tester, 'ai-kimi'), '3');
    expect(_rows(tester)[2], 'kimi');
  });

  // Owner: DeepSeek is an app to download, and Cursor's command is not known for
  // certain. The host opens no window for them, so the maker's page opens.
  testWidgets('an AI without a command is had from its maker', (tester) async {
    final (host, asked) = await start(tester, brain: ready);
    host
      ..programs = _programs
      ..opensWindow = false
      ..show(brain: _brain(computer: true));
    await _wait(tester);
    await _press(tester, 'ai-get-kimi');
    expect(asked.pages.single.host, 'www.kimi.com');
    expect(find.text('Installing in Terminal'), findsNothing);
    expect(byKey('ai-page-kimi'), findsOneWidget);
  });

  // Misuse: a yes to nothing.
  testWidgets('nothing chosen cannot be agreed to', (tester) async {
    await _open(tester);
    for (final key in ['ai-chatgpt', 'ai-claude', 'ai-free']) {
      await _press(tester, key);
    }
    final agree = tester.widget<FilledButton>(byKey('guest-agree'));
    expect(agree.onPressed, isNull);
  });

  // Owner: a phone does not choose the programs of the computer.
  testWidgets('a phone keeps the page without programs', (tester) async {
    await _open(tester, computer: false);
    expect(byKey('ai-choice'), findsNothing);
    expect(byKey('guest-onboarding'), findsOneWidget);
  });
}
