import 'dart:async';
import 'dart:ui' show Size;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' show MenuItemButton;
import 'package:sandy/client.dart';

import 'chat_test.dart' hide main;

const _freeOnly = {'openrouter': <String, Object?>{}};

Map<String, Object?> _unavailable(Object? maker, Object? problem) => {
  'state': 'unavailable',
  'with': ?maker,
  'problem': ?problem,
  'ways': offeredWays,
};

HostReply _read(Map<String, Object?> brain) => decodeReply({
  'protocol': {'major': 1, 'minor': 0},
  'status': 'ok',
  'chat': {
    'channelId': 'general',
    'revision': '1',
    'authorityGeneration': '1',
    'brain': brain,
    'turns': <Object?>[],
    'ways': <Object?>[],
  },
});

void main() {
  // Owner: a person can always inspect AI options before the first connection.
  testWidgets('AI Agents opens only the offered facts before sign-in', (
    tester,
  ) async {
    for (final (language, label, status) in [
      ('en-US', 'AI Agents', 'missing'),
      ('id-ID', 'Agen AI', 'signed_out'),
    ]) {
      final (host, opened) = await start(
        tester,
        language: language,
        size: const Size(1280, 800),
        brain: {'state': status, 'with': 'chatgpt', 'ways': _freeOnly},
      );
      const draft = 'Rp75.000, 10.30 WIB';
      await tester.enterText(byKey('composer'), draft);
      await tester.pump();
      expect(byKey('agent-options'), findsOneWidget);
      expect(
        find.descendant(of: byKey('agent-options'), matching: find.text(label)),
        findsOneWidget,
      );
      expect(byKey('brain'), findsNothing);
      expect(byKey('sign-out'), findsNothing);
      await tester.tap(byKey('agent-options'));
      await tester.pumpAndSettle();
      expect(find.text('ChatGPT'), findsNothing);
      expect(byKey('open-browser'), findsNothing);
      await tester.tap(find.text('OpenRouter'));
      await tester.pumpAndSettle();
      expect(byKey('open-browser'), findsOneWidget);
      expect(opened.pages, isEmpty);
      expect(host.controls, isEmpty);
      expect(find.text(draft), findsWidgets);
      await tester.ensureVisible(byKey('back'));
      await tester.tap(byKey('back'));
      await tester.pumpAndSettle();
      expect(byKey('start-free'), findsOneWidget);
    }
  });

  // Fault. The full editor hides both the connection facts and the status.
  for (final (brain, item, control) in [
    (missing, 'agent-openrouter', 'open-browser'),
    (_unavailable('openrouter', 'offline'), 'agent-status', 'sign-out'),
  ]) {
    testWidgets('choosing $item leaves the full editor and keeps the draft', (
      tester,
    ) async {
      final largeText = item == 'agent-status';
      if (largeText) {
        tester.platformDispatcher.textScaleFactorTestValue = 2;
        addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
      }
      final (host, opened) = await start(
        tester,
        size: largeText ? const Size(360, 780) : const Size(1280, 800),
        brain: brain,
      );
      const draft = 'Tagihan\nTotal Rp1.250.000\nKirim 10.30 WIB';
      await tester.enterText(byKey('composer'), draft);
      await tester.pump();
      await tester.ensureVisible(byKey('expand'));
      await tester.pumpAndSettle();
      final height = tester.getSize(byKey('composer')).height;
      await tester.tap(byKey('expand'));
      await tester.pumpAndSettle();
      expect(tester.getSize(byKey('composer')).height, greaterThan(height));
      expect(byKey(control), findsNothing);
      await tester.tap(byKey('agent-options'));
      await tester.pumpAndSettle();
      await tester.tap(byKey(item));
      await tester.pumpAndSettle();
      expect(byKey(control), findsOneWidget);
      expect(
        tester.getTopLeft(byKey('connect')).dy,
        greaterThanOrEqualTo(tester.getBottomLeft(byKey('agent-options')).dy),
      );
      expect(tester.getSize(byKey('composer')).height, height);
      expect(find.text(draft), findsWidgets);
      expect(opened.pages, isEmpty);
      expect(host.controls, isEmpty);
    });
  }

  // Fault: a tap begun before a change cannot select a withdrawn provider.
  testWidgets('AI Agents rechecks an open menu when a plan disappears', (
    tester,
  ) async {
    final (host, opened) = await start(tester, brain: missing);
    await tester.tap(byKey('agent-options'));
    await tester.pumpAndSettle();
    final oldTap = tester
        .widget<MenuItemButton>(byKey('agent-chatgpt'))
        .onPressed!;
    host.show(brain: {'state': 'missing', 'ways': _freeOnly});
    await tester.pumpAndSettle();
    expect(byKey('agent-chatgpt'), findsNothing);
    expect(byKey('agent-openrouter'), findsOneWidget);
    oldTap();
    await tester.pumpAndSettle();
    host.show(brain: missing);
    await tester.pumpAndSettle();
    expect(byKey('open-browser'), findsNothing);
    expect(byKey('sign-in'), findsOneWidget);
    expect(opened.pages, isEmpty);
    expect(host.controls, isEmpty);
  });

  // Fault: the entry remains reachable with large text at phone width.
  testWidgets('AI Agents fits a narrow Indonesian header before sign-in', (
    tester,
  ) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
    final (host, opened) = await start(
      tester,
      language: 'id-ID',
      size: const Size(320, 640),
      brain: {'state': 'missing', 'ways': _freeOnly},
    );
    final rect = tester.getRect(byKey('agent-options'));
    expect(rect.left, greaterThanOrEqualTo(0));
    expect(rect.right, lessThanOrEqualTo(320));
    await tester.tap(byKey('agent-options'));
    await tester.pumpAndSettle();
    expect(find.text('OpenRouter'), findsOneWidget);
    expect(tester.takeException(), isNull);
    expect(host.controls, isEmpty);
    expect(opened.pages, isEmpty);
  });

  // Owner, U08: the host can withhold a plan even before the first sign-in.
  testWidgets('only the ways offered by the host can open a browser', (
    tester,
  ) async {
    for (final language in ['en-US', 'id-ID']) {
      final (host, opened) = await start(
        tester,
        language: language,
        size: const Size(390, 844),
        brain: {'state': 'missing', 'ways': _freeOnly},
      );
      expect(byKey('sign-in'), findsNothing);
      expect(byKey('start-free'), findsOneWidget);
      expect(tester.getRect(byKey('composer')).bottom, lessThanOrEqualTo(844));
      host.show(
        brain: {'state': 'signed_out', 'with': 'chatgpt', 'ways': _freeOnly},
      );
      await tester.pumpAndSettle();
      expect(byKey('sign-in'), findsNothing);
      expect(find.textContaining('ChatGPT'), findsNothing);
      host.signIn = {
        'state': 'signing_in',
        'address': 'https://openrouter.ai/auth?code_challenge=example',
        'ways': _freeOnly,
      };
      await open(tester, 'start-free');
      expect(opened.pages.single.host, 'openrouter.ai');
      expect(host.asked.last['with'], 'openrouter');
    }
  });

  // Fault: a choice that vanishes while its facts are open cannot be used.
  testWidgets('a withdrawn plan drops its button and keeps the draft', (
    tester,
  ) async {
    final (host, opened) = await start(
      tester,
      brain: {
        'state': 'missing',
        'ways': {..._freeOnly, 'chatgpt': <String, Object?>{}},
      },
    );
    await tester.enterText(byKey('composer'), 'Ringkas laporan');
    await tester.tap(byKey('sign-in'));
    await tester.pumpAndSettle();
    expect(byKey('open-browser'), findsOneWidget);
    host.show(brain: {'state': 'missing', 'ways': _freeOnly});
    await tester.pumpAndSettle();
    expect(byKey('open-browser'), findsNothing);
    expect(byKey('sign-in'), findsNothing);
    expect(byKey('start-free'), findsOneWidget);
    expect(find.text('Ringkas laporan'), findsOneWidget);
    expect(opened.pages, isEmpty);
    expect(host.controls, isEmpty);
  });

  // Fault: an old sign-in page is not permission to reopen a withdrawn plan.
  testWidgets('a sign-in reply cannot reopen a withdrawn plan', (tester) async {
    final (host, opened) = await start(
      tester,
      brain: {
        'state': 'missing',
        'ways': {'chatgpt': <String, Object?>{}},
      },
    );
    expect(byKey('start-free'), findsNothing);
    host.signIn = {...host.signIn, 'ways': _freeOnly};
    await open(tester, 'sign-in');
    expect(opened.pages, isEmpty);
    expect(byKey('sign-in'), findsNothing);
    await tester.tap(byKey('cancel-sign-in'));
    await tester.pumpAndSettle();
    expect(host.controls, ['sign_in', 'cancel']);
  });

  // Fault: an older or partial reply does not silently enable a sign-in.
  testWidgets('no known ways never falls back to a plan', (tester) async {
    for (final brain in [
      {'state': 'missing'},
      {
        'state': 'missing',
        'ways': {'other': <String, Object?>{}},
      },
    ]) {
      final (host, opened) = await start(tester, brain: brain);
      expect(byKey('sign-in'), findsNothing);
      expect(byKey('start-free'), findsNothing);
      expect(byKey('composer'), findsOneWidget);
      expect(opened.pages, isEmpty);
      expect(host.controls, isEmpty);
    }
  });

  // Fault: a late sign-in cannot displace an already usable connection.
  testWidgets('a newer connection takes precedence over a late page', (
    tester,
  ) async {
    final (host, opened) = await start(tester, brain: missing);
    final delay = host.delayedSignIn = Completer<HostReply>();
    await open(tester, 'sign-in');
    expect(host.controls, ['sign_in']);
    host.show(
      brain: {'state': 'ready', 'with': 'openrouter', 'ways': _freeOnly},
    );
    await tester.pumpAndSettle();
    final old = _read({...host.signIn, 'ways': offeredWays}) as ChatReply;
    delay.complete(BrainReply(old.brain));
    await tester.pumpAndSettle();
    expect(byKey('brain'), findsOneWidget);
    expect(byKey('connect'), findsNothing);
    expect(opened.pages, isEmpty);
    expect(host.controls, ['sign_in']);
  });

  // Fault: leaving the plan page withdraws the choice even if it is offered.
  testWidgets('a late page cannot undo Back', (tester) async {
    final (host, opened) = await start(tester, brain: missing);
    final delay = host.delayedSignIn = Completer<HostReply>();
    await open(tester, 'sign-in');
    await tester.tap(byKey('back'));
    await tester.pumpAndSettle();
    await tester.tap(byKey('start-free'));
    await tester.pumpAndSettle();
    final old = _read({...host.signIn, 'ways': offeredWays}) as ChatReply;
    delay.complete(BrainReply(old.brain));
    await tester.pumpAndSettle();
    expect(opened.pages, isEmpty);
    expect(find.text('Open OpenRouter in the browser'), findsOneWidget);
    expect(host.controls, ['sign_in']);
  });

  // Use: the host says a connected AI is not ready, for each way and reason.
  test('an unavailable brain is read with its way and its reason', () {
    for (final (maker, problem, way, why) in [
      ('chatgpt', 'offline', BrainMaker.chatgpt, Availability.offline),
      (
        'openrouter',
        'billing_unknown',
        BrainMaker.openrouter,
        Availability.billingUnknown,
      ),
    ]) {
      final reply = _read(_unavailable(maker, problem)) as ChatReply;
      expect(reply.brain.status, BrainStatus.unavailable);
      expect(reply.brain.maker, way);
      expect(reply.brain.availability, why);
      expect(reply.brain.problem, isNull);
    }
  });

  // Fault: a state with a missing, unknown or mismatched field is not guessed.
  test('an unavailable brain with either field wrong is unreadable', () {
    for (final brain in [
      _unavailable(null, 'offline'),
      _unavailable('chatgpt', null),
      _unavailable(null, null),
      _unavailable('test', 'offline'),
      _unavailable('somebody', 'offline'),
      _unavailable('chatgpt', 'charged'),
      _unavailable('chatgpt', 'failed'),
      _unavailable('chatgpt', 'Offline'),
      _unavailable(7, 'offline'),
      _unavailable('chatgpt', 3),
    ]) {
      expect(_read(brain), isA<UpdateNeededReply>(), reason: '$brain');
    }
  });

  // Fault: a ready or signed-out brain is never made unavailable by a reason.
  test('only the unavailable state carries an availability reason', () {
    for (final brain in [
      {'state': 'ready', 'with': 'chatgpt', 'problem': 'offline'},
      {'state': 'signed_out', 'with': 'chatgpt'},
    ]) {
      final reply = _read(brain) as ChatReply;
      expect(reply.brain.status, isNot(BrainStatus.unavailable));
      expect(reply.brain.availability, isNull);
    }
  });

  // Use: a connected AI that is not ready is told in words, never as ready.
  testWidgets('not ready is said plainly for both ways in both languages', (
    tester,
  ) async {
    for (final (language, maker, name, title) in [
      ('en-US', 'chatgpt', 'ChatGPT', 'ChatGPT is connected, but not ready'),
      (
        'en-US',
        'openrouter',
        'OpenRouter',
        'OpenRouter is connected, but not ready',
      ),
      ('id-ID', 'chatgpt', 'ChatGPT', 'ChatGPT terhubung, tetapi belum siap'),
      (
        'id-ID',
        'openrouter',
        'OpenRouter',
        'OpenRouter terhubung, tetapi belum siap',
      ),
    ]) {
      for (final problem in ['offline', 'billing_unknown']) {
        final (host, _) = await start(
          tester,
          language: language,
          brain: _unavailable(maker, problem),
        );
        final reason = '$language $maker $problem';
        expect(find.text(title), findsOneWidget, reason: reason);
        expect(find.textContaining(name), findsWidgets, reason: reason);
        // Never the signs of a ready agent.
        expect(byKey('brain'), findsNothing, reason: reason);
        expect(find.text('Sandy can work now'), findsNothing);
        expect(find.text('Sandy sudah bisa bekerja'), findsNothing);
        expect(find.textContaining('Connected to'), findsNothing);
        // The way out and the way to other options are on the card.
        expect(byKey('sign-out'), findsOneWidget, reason: reason);
        expect(byKey('other-ways'), findsOneWidget, reason: reason);
        // Nothing went to the AI, and nothing was asked of the host to retry.
        expect(host.controls, isEmpty, reason: reason);
      }
    }
  });

  // Use: no connection says when to try again and does not claim to do it.
  testWidgets('offline says to try again once the connection is back', (
    tester,
  ) async {
    for (final (language, words) in [
      ('en-US', 'Once your internet connection is back'),
      ('id-ID', 'Setelah koneksi internet Anda pulih'),
    ]) {
      await start(
        tester,
        language: language,
        brain: _unavailable('openrouter', 'offline'),
      );
      expect(find.textContaining(words), findsOneWidget);
      expect(find.textContaining('by itself'), findsNothing);
      expect(find.textContaining('sendiri'), findsNothing);
    }
  });

  // Owner, U08: unknown billing is no evidence of a cost, and nothing retries.
  testWidgets('unknown billing says charges cannot be ruled out', (
    tester,
  ) async {
    for (final (language, words, kept) in [
      ('en-US', 'could use credits you bought', 'won’t retry automatically'),
      (
        'id-ID',
        'bisa memakai kredit yang Anda beli',
        'tidak akan mencoba lagi secara otomatis',
      ),
    ]) {
      final (host, _) = await start(
        tester,
        language: language,
        brain: {
          ..._unavailable('chatgpt', 'billing_unknown'),
          'ways': _freeOnly,
        },
      );
      expect(find.textContaining(words), findsOneWidget);
      expect(find.textContaining(kept), findsOneWidget);
      // Said neither as a price that was paid nor as a bill.
      for (final claim in ['was charged', 'were charged', 'paid', 'dibebani']) {
        expect(find.textContaining(claim), findsNothing, reason: claim);
      }
      // A long wait changes nothing: no hidden loop, no fallback.
      await tester.pump(const Duration(minutes: 10));
      expect(host.controls, isEmpty);
      expect(
        host.asked.where((r) => r['operation'] == 'SubmitMessage'),
        isEmpty,
      );
    }
  });

  // Fault: the draft survives the brain becoming unavailable and recovering.
  testWidgets('a draft stays through not ready and back to ready', (
    tester,
  ) async {
    final (host, _) = await start(tester);
    await tester.enterText(byKey('composer'), 'Tidy my notes');
    await tester.pump();
    host.show(brain: _unavailable('chatgpt', 'billing_unknown'));
    await tester.pumpAndSettle();
    expect(find.text('Tidy my notes'), findsOneWidget);
    expect(
      find.textContaining('What you wrote and your work stay here'),
      findsOneWidget,
    );
    expect(byKey('brain'), findsNothing);
    host.show(brain: ready);
    await tester.pumpAndSettle();
    // Back on the existing path: the ready menu, no card, same draft.
    expect(byKey('brain'), findsOneWidget);
    expect(byKey('sign-out'), findsNothing);
    expect(find.textContaining('not ready'), findsNothing);
    expect(find.text('Tidy my notes'), findsOneWidget);
    expect(host.controls, isEmpty);
  });

  // Owner, U08: a refused plan stays paused until another AI can take the job.
  testWidgets('no retry into a withdrawn plan, no automatic switch', (
    tester,
  ) async {
    final (host, opened) = await start(
      tester,
      brain: {..._unavailable('chatgpt', 'billing_unknown'), 'ways': _freeOnly},
      turns: [
        turn(
          'm1',
          'Tidy my notes',
          work: work('needs_review', trouble: {'code': 'billing_unknown'}),
        ),
      ],
    );
    expect(byKey('retry'), findsNothing);
    expect(byKey('stop'), findsOneWidget);
    expect(byKey('sign-out'), findsOneWidget);
    host.show(
      brain: {'state': 'ready', 'with': 'openrouter', 'ways': _freeOnly},
    );
    await tester.pumpAndSettle();
    expect(byKey('retry'), findsOneWidget);
    expect(byKey('brain'), findsOneWidget);
    expect(byKey('start-free'), findsNothing);
    expect(byKey('sign-in'), findsNothing);
    expect(host.controls, isEmpty);
    expect(opened.pages, isEmpty);
    host.show(
      brain: {
        ..._unavailable('openrouter', 'billing_unknown'),
        'ways': _freeOnly,
      },
    );
    await tester.pumpAndSettle();
    expect(byKey('retry'), findsOneWidget);
    expect(host.controls, isEmpty);
  });

  // Use: the person disconnects from the card, which is the existing control.
  testWidgets('the card disconnects and offers the other ways', (tester) async {
    final (host, _) = await start(
      tester,
      brain: {..._unavailable('chatgpt', 'billing_unknown'), 'ways': _freeOnly},
    );
    await tester.ensureVisible(byKey('other-ways'));
    await tester.tap(byKey('other-ways'));
    await tester.pumpAndSettle();
    expect(byKey('start-free'), findsOneWidget);
    expect(byKey('sign-in'), findsNothing);
    await tester.tap(byKey('start-free'));
    await tester.pumpAndSettle();
    expect(find.textContaining('sign you out of ChatGPT'), findsOneWidget);
    await tester.tap(byKey('back'));
    await tester.pumpAndSettle();
    // Looking at the options sends nothing.
    expect(host.controls, isEmpty);
    await tester.ensureVisible(byKey('options-back'));
    await tester.tap(byKey('options-back'));
    await tester.pumpAndSettle();
    expect(byKey('start-free'), findsNothing);
    expect(byKey('sign-out'), findsOneWidget);
    await tester.ensureVisible(byKey('sign-out'));
    await tester.tap(byKey('sign-out'));
    await tester.pumpAndSettle();
    expect(host.controls.single, 'sign_out');
    expect(host.asked.last.containsKey('with'), isFalse);
    expect(byKey('start-free'), findsOneWidget);
    expect(byKey('sign-in'), findsNothing);
  });

  // Fault: a suspended connection cannot replace itself or hide the way out.
  testWidgets('an unavailable account with no alternatives can disconnect', (
    tester,
  ) async {
    for (final (language, words) in [
      ('en-US', 'no charges today'),
      ('id-ID', 'tidak ada tagihan hari ini'),
    ]) {
      final (host, opened) = await start(
        tester,
        language: language,
        brain: {
          ..._unavailable('openrouter', 'billing_unknown'),
          'ways': _freeOnly,
        },
      );
      expect(find.textContaining(words), findsOneWidget);
      expect(byKey('other-ways'), findsNothing);
      expect(byKey('sign-in'), findsNothing);
      await tester.tap(byKey('sign-out'));
      await tester.pumpAndSettle();
      expect(host.controls.single, 'sign_out');
      expect(opened.pages, isEmpty);
    }
  });

  // Use: a phone, one hand, large letters. Both buttons stay reachable.
  testWidgets('the card fits 360 pixels at 200 percent text', (tester) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
    for (final problem in ['offline', 'billing_unknown']) {
      await start(
        tester,
        size: const Size(360, 800),
        brain: _unavailable('openrouter', problem),
      );
      await tester.ensureVisible(byKey('sign-out'));
      await tester.ensureVisible(byKey('other-ways'));
      expect(tester.takeException(), isNull, reason: problem);
      for (final key in ['sign-out', 'other-ways']) {
        final box = tester.getRect(byKey(key));
        expect(box.left, greaterThanOrEqualTo(0), reason: key);
        expect(box.right, lessThanOrEqualTo(360), reason: key);
        expect(box.height, greaterThanOrEqualTo(40), reason: key);
      }
    }
  });
}
