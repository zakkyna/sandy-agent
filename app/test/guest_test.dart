import 'dart:async';
import 'dart:convert';

import 'package:crypto/crypto.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/general.dart';

import 'chat_test.dart' hide main;

const _route = 'kilo-free-text-v1';
final _offer = '$_route:${'0123456789abcdef' * 2}';

const _companies = [
  'Kilo',
  'Upstage',
  'Prime Intellect',
  'Nvidia',
  'Parallel',
  'Exa',
];

Map<String, Object?> _brain(String status, [String? offer]) => {
  'state': status,
  'ways': offeredWays,
  'guestOffer': ?offer,
};

GeneralScreenState _screen(WidgetTester tester) =>
    tester.state<GeneralScreenState>(find.byType(GeneralScreen));

Future<void> _press(WidgetTester tester, String key) async {
  await tester.ensureVisible(byKey(key));
  await tester.pump(const Duration(milliseconds: 300));
  await tester.tap(byKey(key));
  await _wait(tester);
}

/// Not until all is still: a line that shows work never is.
Future<void> _wait(WidgetTester tester) async {
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 300));
  }
}

Future<void> _type(WidgetTester tester, String words) async {
  await tester.enterText(byKey('composer'), words);
  await tester.pump();
  await _press(tester, 'send');
}

/// The one yes at the start.
Future<void> _agree(WidgetTester tester) => _press(tester, 'guest-agree');

List<Map<String, Object?>> _sent(FakeHost host) => [
  for (final r in host.asked)
    if (r['operation'] == 'SubmitMessage') r,
];

List<Object?> _searches(FakeHost host) => [
  for (final r in host.asked)
    if (r['operation'] == 'ControlSearch') r['allow'],
];

Map<String, Object?> _grant(String words) => {
  'offer': _offer,
  'digest': 'sha256:${sha256.convert(utf8.encode(words))}',
};

/// Has the fake program take the request that waits.
void _take(FakeHost host) {
  host.receipt.complete(const SentReply('c', 'message'));
  host.receipt = Completer();
}

void main() {
  // Owner: one yes at the start, then a message goes at once.
  for (final (language, title) in [
    ('en-US', 'Write what you need. Sandy does it.'),
    ('id-ID', 'Tulis kebutuhan Anda. Sandy mengerjakannya.'),
  ]) {
    testWidgets('one yes at the start, then Send sends ($language)', (
      tester,
    ) async {
      final (host, opened) = await start(
        tester,
        language: language,
        brain: _brain('missing', _offer),
      );
      expect(find.text(title), findsOneWidget);
      expect(byKey('composer'), findsNothing);
      for (final name in _companies) {
        expect(find.textContaining(name), findsNothing, reason: name);
      }
      expect(_sent(host), isEmpty);
      expect(_searches(host), isEmpty);
      await _agree(tester);
      expect(_screen(tester).widget.store.settings().freeAi, _route);
      // Searching is allowed by the same yes, so it is not asked later.
      expect(_searches(host), [true]);
      expect(_sent(host), isEmpty);
      for (final words in ['hello', 'make it shorter']) {
        await _type(tester, words);
        expect(byKey('guest-onboarding'), findsNothing);
        expect(_sent(host).last['guest'], _grant(words));
        _take(host);
        await _wait(tester);
      }
      expect(_sent(host), hasLength(2));
      expect(opened.pages, isEmpty);
    });
  }

  // Owner. The companies are named only on the page that is asked for.
  testWidgets('which services names them and links the terms', (tester) async {
    final (host, opened) = await start(
      tester,
      brain: _brain('missing', _offer),
    );
    await _press(tester, 'guest-services');
    for (final name in _companies) {
      expect(find.textContaining(name), findsWidgets, reason: name);
    }
    await _press(tester, 'guest-terms');
    expect(opened.pages, [Uri.parse('https://kilo.ai/terms')]);
    await _press(tester, 'guest-close');
    expect(_sent(host), isEmpty);
    expect(_searches(host), isEmpty);
  });

  // Misuse. Nothing leaves on a no, and the words are kept.
  testWidgets('not now sends nothing until a yes at Send', (tester) async {
    final (host, _) = await start(tester, brain: _brain('missing', _offer));
    await _press(tester, 'guest-later');
    expect(byKey('guest-onboarding'), findsNothing);
    await _type(tester, 'Rp75.000, 10.30 WIB');
    expect(byKey('guest-onboarding'), findsOneWidget);
    await _press(tester, 'guest-later');
    expect(_screen(tester).composer.text, 'Rp75.000, 10.30 WIB');
    expect(_sent(host), isEmpty);
    expect(_searches(host), isEmpty);
    await _press(tester, 'send');
    await _agree(tester);
    expect(_sent(host).single['guest'], _grant('Rp75.000, 10.30 WIB'));
    expect(_searches(host), [true]);
  });

  // Owner. The yes outlives a run of the program. Another route asks again.
  testWidgets('a yes is for the route, not for one run', (tester) async {
    final (host, _) = await start(tester, brain: _brain('missing', _offer));
    await _agree(tester);
    host.show(brain: _brain('missing', '$_route:${'f' * 32}'));
    await _wait(tester);
    expect(byKey('guest-onboarding'), findsNothing);
    expect(_screen(tester).widget.store.settings().freeAi, _route);
    _screen(tester).widget.settings.freeAi = 'an-older-route';
    host.show();
    await _wait(tester);
    expect(byKey('guest-onboarding'), findsOneWidget);
    expect(_sent(host), isEmpty);
  });

  // Misuse. Turning it off takes the yes back.
  testWidgets('after Turn off nothing leaves without a new yes', (
    tester,
  ) async {
    final (host, _) = await start(tester, brain: _brain('missing', _offer));
    await _agree(tester);
    await _press(tester, 'agent-options');
    expect(find.text('The free AI is on'), findsOneWidget);
    await _press(tester, 'free-off');
    await _type(tester, 'hello');
    expect(byKey('guest-onboarding'), findsOneWidget);
    expect(_sent(host), isEmpty);
  });

  // Fault. With a connected service no grant is added.
  testWidgets('a connected service gets an ordinary request', (tester) async {
    final (host, _) = await start(tester, brain: _brain('missing', _offer));
    await _agree(tester);
    host.show(brain: ready);
    await _wait(tester);
    await tester.enterText(byKey('composer'), 'hello');
    await tester.pump();
    await tester.tap(byKey('send'));
    await tester.pump();
    expect(_sent(host).single.containsKey('guest'), isFalse);
  });

  // Fault. What this route cannot carry is explained and not sent.
  testWidgets('a formatted message is explained and stays', (tester) async {
    final (host, _) = await start(tester, brain: _brain('missing', _offer));
    await _agree(tester);
    _screen(tester).composer.load(const Content('hello', [Mark('bold', 0, 5)]));
    await tester.pump();
    await _press(tester, 'send');
    expect(find.text('Without an account'), findsOneWidget);
    await _press(tester, 'guest-close');
    expect(_screen(tester).composer.text, 'hello');
    expect(_sent(host), isEmpty);
  });

  // Fault. The program restarted before the message arrived. With the yes
  // still standing, Send asks nothing and signs anew.
  testWidgets('an expired message is signed again by Send', (tester) async {
    final (host, _) = await start(tester, brain: _brain('missing', _offer));
    await _agree(tester);
    await _type(tester, 'hello');
    final next = '$_route:${'f' * 32}';
    host.show(brain: _brain('missing', next));
    host.receipt.complete(const RefusedReply('expired'));
    host.receipt = Completer();
    await _wait(tester);
    expect(_sent(host), hasLength(1));
    await _press(tester, 'submit-0');
    final [first, again] = _sent(host);
    expect((again['guest']! as Map)['offer'], next);
    expect(again['commandId'], isNot(first['commandId']));
    expect(again['clientMessageId'], first['clientMessageId']);
  });

  // Misuse. Without the yes an expired message is never sent; the words go
  // back into the box.
  testWidgets('without a yes an expired message only goes back', (
    tester,
  ) async {
    final (host, _) = await start(tester, brain: _brain('missing', _offer));
    await _agree(tester);
    await _type(tester, 'hello');
    await _press(tester, 'agent-options');
    await _press(tester, 'free-off');
    host.receipt.complete(const RefusedReply('expired'));
    await _wait(tester);
    for (final key in ['submit-0', 'edit-0']) {
      expect(byKey(key), findsNothing, reason: key);
    }
    await _press(tester, 'putback-0');
    expect(_screen(tester).composer.text, 'hello');
    expect(_screen(tester).outbox.requests, isEmpty);
    expect(_sent(host), hasLength(1));
  });

  // Fault. The program refuses to resume a guest job and never sends it twice.
  // A running one can be stopped.
  testWidgets('a running guest job only offers Stop', (tester) async {
    await start(
      tester,
      brain: _brain('missing', _offer),
      turns: [
        turn('m1', 'hello', work: {...work('running'), 'guest': true}),
      ],
    );
    expect(byKey('stop'), findsOneWidget);
    expect(byKey('resume'), findsNothing);
    expect(byKey('retry'), findsNothing);
  });

  // Fault. Nothing runs any more: the words go back into the box, to be
  // checked and sent as a new message.
  for (final state in ['paused', 'needs_review']) {
    testWidgets('a $state guest job gives the words back', (tester) async {
      final (host, _) = await start(
        tester,
        brain: _brain('missing', _offer),
        turns: [
          turn('m1', 'hello', work: {...work(state), 'guest': true}),
        ],
      );
      for (final key in ['stop', 'resume', 'retry']) {
        expect(byKey(key), findsNothing, reason: key);
      }
      expect(
        find.textContaining('Sandy won’t send it again by itself'),
        findsOneWidget,
      );
      // A second press adds nothing.
      for (var press = 0; press < 2; press++) {
        await tester.tap(byKey('again'));
        await _wait(tester);
        expect(
          tester
              .state<GeneralScreenState>(find.byType(GeneralScreen))
              .composer
              .text,
          'hello',
        );
      }
      expect(_sent(host), isEmpty);
      expect(host.controls, isEmpty);
    });
  }

  // Owner. After an answer the chat goes on as a chat.
  testWidgets('a guest answer says who answered', (tester) async {
    final (host, _) = await start(tester, brain: _brain('missing', _offer));
    await _agree(tester);
    host.show(
      turns: [
        turn(
          'm1',
          'hello',
          work: {...work('finished'), 'guest': true},
          reply: answer('Hello to you.'),
        ),
      ],
    );
    await _wait(tester);
    expect(
      tester.widget<Text>(byKey('did')).data,
      'Answered by a free AI on the internet, without an account.',
    );
    expect(find.text('Write your next message'), findsOneWidget);
    expect(find.textContaining('Quick'), findsNothing);
  });

  // Fault. An offer this app does not know must fail closed.
  testWidgets('unsupported offer never offers the guest route', (tester) async {
    final (host, _) = await start(
      tester,
      brain: _brain('missing', 'other-offer-v2:${'0' * 32}'),
    );
    expect(byKey('guest-onboarding'), findsNothing);
    await tester.enterText(byKey('composer'), 'hello');
    await tester.pump();
    await tester.tap(byKey('send'));
    await tester.pump();
    expect(_sent(host).single.containsKey('guest'), isFalse);
  });

  // Owner. The yes stays reachable on a narrow screen with large text.
  testWidgets('narrow screen with large text keeps the yes reachable', (
    tester,
  ) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
    await start(
      tester,
      size: const Size(320, 640),
      brain: _brain('missing', _offer),
    );
    await tester.ensureVisible(byKey('guest-agree'));
    await _wait(tester);
    expect(byKey('guest-agree').hitTestable(), findsOneWidget);
    await _agree(tester);
    await _type(tester, 'hello');
    expect(tester.takeException(), isNull);
  });
}
