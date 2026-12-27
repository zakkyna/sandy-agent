import 'dart:async';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/general.dart';
import 'package:sandy/l10n/app_localizations_en.dart';
import 'package:sandy/l10n/app_localizations_id.dart';
import 'package:sandy/ports.dart';

import 'support.dart';

const _macOS = TargetPlatformVariant({TargetPlatform.macOS});
final _en = AppLocalizationsEn();
final _id = AppLocalizationsId();

/// A program with [primary] connected and the second service as [second] says.
class _Host implements HostClient {
  _Host({this.automatic = false, Map<String, Object?>? second})
    : second = second ?? {'state': 'ready', 'with': 'openrouter'};

  bool offered = true;
  bool automatic;
  String primary = 'chatgpt';
  String generation = '1';
  Map<String, Object?> second;
  int _n = 1;
  String get revision => 'r$_n';
  List<Object?> turns = const [];
  final asked = <Map<String, Object?>>[];
  final news = StreamController<HostReply>.broadcast();

  /// Something else changed the setting, and nobody has said so yet.
  void quietly(void Function() change) {
    change();
    _n++;
  }

  void change(void Function() change) {
    quietly(change);
    news.add(view);
  }

  HostReply get view => decodeReply({
    'protocol': {'major': 1, 'minor': 0},
    'status': 'ok',
    'chat': {
      'channelId': 'general',
      'authorityGeneration': generation,
      'revision': 'c$_n',
      'brain': {'state': 'ready', 'with': primary},
      if (offered)
        'review': {
          'revision': revision,
          'automatic': automatic,
          'brain': second,
        },
      'turns': turns,
    },
  });

  @override
  Stream<HostReply> get updates => news.stream;

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    if (request['operation'] == 'GetChat') return view;
    if (request['operation'] != 'ControlReview') {
      return const RefusedReply('unavailable');
    }
    asked.add(request);
    if (request['seen'] != revision) return const RefusedReply('conflict');
    switch (request['control']) {
      case 'automatic':
        automatic = true;
      case 'off':
        automatic = false;
      case 'sign_in':
        second = {'state': 'signing_in', 'address': address};
    }
    _n++;
    return view;
  }

  String address = 'https://openrouter.ai/auth?state=example';
}

class _Seen {
  final pages = <Uri>[];
  final sent = <Map<String, Object?>>[];
  Ports get ports => Ports(browse: (address) async => pages.add(address));
}

Future<(GeneralScreenState, _Host, _Seen)> _start(
  WidgetTester tester, {
  _Host? host,
  DraftStore? store,
  String language = 'en-US',
}) async {
  host ??= _Host();
  final seen = _Seen();
  final state = await pumpApp(
    tester,
    store ?? DraftStore(tempDir()),
    host: host,
    languages: [language],
    ports: seen.ports,
    onSend: (frozen) async {
      seen.sent.add(frozen);
      return null;
    },
  );
  host.news.add(host.view);
  await tester.pumpAndSettle();
  return (state, host, seen);
}

Finder _key(String key) => find.byKey(Key(key));

Future<void> _openConnection(WidgetTester tester) async {
  await tester.tap(_key('brain'));
  await tester.pumpAndSettle();
}

Future<void> _press(WidgetTester tester, String key) async {
  await tester.ensureVisible(_key(key));
  await tester.pumpAndSettle();
  await tester.tap(_key(key));
  await tester.pumpAndSettle();
}

Future<void> _send(WidgetTester tester, String words) async {
  await tester.enterText(_key('composer'), words);
  await tester.pump();
  await tester.tap(_key('send'));
  await tester.pumpAndSettle();
}

bool _ticked() => find
    .descendant(
      of: _key('review-choice'),
      matching: find.byIcon(Icons.check_box),
    )
    .evaluate()
    .isNotEmpty;

Map<String, Object?> _turn(String id, String words, [String? status]) => {
  'messageId': id,
  'parts': [
    {'kind': 'text', 'text': 'Question $id', 'marks': <Object?>[]},
  ],
  'work': {'workId': 'wrk_$id', 'state': 'finished', 'revision': '1'},
  'reply': {
    'text': words,
    'files': <Object?>[],
    'did': <Object?>[],
    if (status != null) 'review': {'with': 'openrouter', 'status': status},
  },
};

void main() {
  // Fault U04. An old confirmation cannot accept terms for a newer account.
  testWidgets('stale review confirmation cannot use the latest revision', (
    tester,
  ) async {
    final (_, host, _) = await _start(tester);
    await _openConnection(tester);
    await _press(tester, 'review-ask');
    final yes = _key('review-confirm');
    await tester.ensureVisible(yes);
    await tester.pumpAndSettle();
    final old = tester.widget<TextButton>(yes).onPressed!;
    final gesture = await tester.startGesture(tester.getCenter(yes));
    host.change(() => host.second = {'state': 'ready', 'with': 'openrouter'});
    await tester.pumpAndSettle();
    await gesture.up();
    await tester.pumpAndSettle();
    expect(yes, findsNothing);
    expect(host.asked, isEmpty);
    old();
    await tester.pumpAndSettle();
    expect(host.asked, isEmpty);
    expect(host.automatic, isFalse);
  }, variant: _macOS);

  // Owner U13. A saved restriction is effective even while the other service
  // is absent. Looking at that draft never grants access to a different one.
  testWidgets('private draft excludes an unavailable reader after a restart', (
    tester,
  ) async {
    final dir = tempDir();
    final (first, _, _) = await _start(
      tester,
      store: DraftStore(dir),
      host: _Host(automatic: true),
    );
    await tester.enterText(_key('composer'), 'Only the first service.');
    first.flush();
    await _press(tester, 'review-choice');
    final saved = DraftStore(dir).load(const DraftScope()).draft!;
    expect(
      saved.freeze(
        commandId: 'one',
        authorityGeneration: '1',
        clientMessageId: 'm',
      )['review'],
      {'mode': 'single'},
    );
    await tester.pumpWidget(const SizedBox());
    final (_, host, seen) = await _start(
      tester,
      store: DraftStore(dir),
      host: _Host()..offered = false,
    );
    expect(_key('review-choice'), findsNothing);
    await _press(tester, 'send');
    expect(seen.sent.single['review'], {'mode': 'single'});
    host.change(() {
      host.offered = true;
      host.automatic = true;
    });
    await tester.pumpAndSettle();
    expect(seen.sent.last, seen.sent.first);
    expect(_ticked(), isFalse);
  }, variant: _macOS);

  // Owner U13. Explicitly clearing the restriction before restarting follows
  // the current default. A one-time grant is never saved with an unsent draft.
  for (final automatic in [true, false]) {
    testWidgets('no durable grant when automatic is $automatic', (
      tester,
    ) async {
      final dir = tempDir();
      final (state, _, _) = await _start(
        tester,
        store: DraftStore(dir),
        host: _Host(automatic: automatic),
      );
      await tester.enterText(_key('composer'), 'New question.');
      state.flush();
      await _press(tester, 'review-choice');
      if (automatic) await _press(tester, 'review-choice');
      await tester.pumpWidget(const SizedBox());
      final (_, _, seen) = await _start(
        tester,
        store: DraftStore(dir),
        host: _Host(automatic: automatic),
      );
      expect(_ticked(), isFalse);
      await _press(tester, 'send');
      expect(seen.sent.single.containsKey('review'), isFalse);
    }, variant: _macOS);
  }

  // Fault U04, Owner U13. The box can be the only copy of an unsent request.
  // A reader excluded there must stay excluded through a restart and a retry.
  testWidgets('private draft survives restart, language and reconnect', (
    tester,
  ) async {
    final dir = tempDir();
    final (state, _, _) = await _start(
      tester,
      store: DraftStore(dir),
      host: _Host(automatic: true),
    );
    await tester.enterText(_key('composer'), 'Keep these words private.');
    state.flush();
    final id = state.snapshot().draftId;
    await _press(tester, 'review-choice');
    await tester.pumpWidget(const SizedBox());
    final (again, host, seen) = await _start(
      tester,
      store: DraftStore(dir),
      host: _Host(automatic: true),
    );
    expect(again.snapshot().draftId, id);
    expect(again.composer.text, 'Keep these words private.');
    await chooseLanguage(tester, 'id');
    expect(_ticked(), isTrue);
    await _press(tester, 'send');
    final first = seen.sent.single;
    expect(first['review'], {'mode': 'single'});
    expect((first['draft'] as Map)['draftId'], id);
    expect(_ticked(), isFalse);
    host.news.add(const UnreachableReply());
    await tester.pumpAndSettle();
    host.change(() => host.automatic = true);
    await tester.pumpAndSettle();
    expect(seen.sent, [first, first]);
    await tester.pumpWidget(const SizedBox());
    final (restarted, _, replay) = await _start(
      tester,
      store: DraftStore(dir),
      host: _Host(automatic: true),
    );
    expect(replay.sent.single, first);
    await _send(tester, 'Next request');
    expect(
      restarted.outbox.requests.last.frozen.containsKey('review'),
      isFalse,
    );
  }, variant: _macOS);

  // Owner U13. A deliberate change to the edit wins over the saved original.
  testWidgets('clearing a private draft restriction survives editing restart', (
    tester,
  ) async {
    final dir = tempDir();
    await _start(tester, store: DraftStore(dir), host: _Host(automatic: true));
    await _press(tester, 'review-choice');
    await _send(tester, 'Review this after I change my mind.');
    await _press(tester, 'edit-0');
    expect(_ticked(), isTrue);
    await _press(tester, 'review-choice');
    await tester.pumpWidget(const SizedBox());
    final (_, _, seen) = await _start(
      tester,
      store: DraftStore(dir),
      host: _Host(automatic: true),
    );
    expect(seen.sent, isEmpty);
    expect(_ticked(), isFalse);
    await _press(tester, 'send');
    expect(seen.sent.single.containsKey('review'), isFalse);
  }, variant: _macOS);

  // Fault U04. The edited draft can disagree with the original in the list.
  for (final original in [true, false]) {
    testWidgets(
      'private draft resumes editing with original present $original',
      (tester) async {
        final dir = tempDir();
        final (state, _, _) = await _start(
          tester,
          store: DraftStore(dir),
          host: _Host(automatic: true),
        );
        await _send(tester, 'Before editing');
        await _press(tester, 'edit-0');
        await tester.enterText(_key('composer'), 'Keep the edit private.');
        state.flush();
        await _press(tester, 'review-choice');
        await tester.pumpWidget(const SizedBox());
        if (!original) {
          final store = DraftStore(dir);
          store.outbox();
          expect(store.saveOutbox([]), isTrue);
        }
        final (again, _, seen) = await _start(
          tester,
          store: DraftStore(dir),
          host: _Host(automatic: true),
        );
        expect(seen.sent, isEmpty);
        if (original) {
          expect(again.composer.text, 'Keep the edit private.');
          expect(_ticked(), isTrue);
          await _press(tester, 'send');
        } else {
          await _press(tester, 'submit-0');
        }
        expect(seen.sent.single['review'], {'mode': 'single'});
      },
      variant: _macOS,
    );
  }

  // Misuse U13. A reply has a different draft, with its own sharing choice.
  testWidgets('private draft stays private when returning from a reply', (
    tester,
  ) async {
    final (state, _, seen) = await _start(tester, host: _Host(automatic: true));
    await tester.enterText(_key('composer'), 'Private message');
    await _press(tester, 'review-choice');
    state.setReplyTarget('m9', 'Another message');
    await tester.pumpAndSettle();
    expect(_ticked(), isFalse);
    state.setReplyTarget(null);
    await tester.pumpAndSettle();
    expect(_ticked(), isTrue);
    await _press(tester, 'send');
    expect(seen.sent.single['review'], {'mode': 'single'});
  }, variant: _macOS);

  // Fault U04. The old option excluded a service. The new one adds it.
  testWidgets('a held review choice cannot switch from opt-out to sharing', (
    tester,
  ) async {
    final (_, host, seen) = await _start(tester, host: _Host(automatic: true));
    final choice = _key('review-choice');
    final old = tester.widget<InkWell>(choice).onTap!;
    final gesture = await tester.startGesture(tester.getCenter(choice));
    await tester.pump();
    host.change(() => host.automatic = false);
    await tester.pumpAndSettle();
    await gesture.up();
    await tester.pumpAndSettle();
    expect(_ticked(), isFalse);
    old();
    await tester.pumpAndSettle();
    expect(_ticked(), isFalse);
    await _send(tester, 'Do not add a second reader.');
    expect(seen.sent.single.containsKey('review'), isFalse);
  }, variant: _macOS);

  // Owner, U13: connecting the second service happens in the connection sheet,
  // names the other service and opens only that service's own page.
  testWidgets('connects the other service and opens only its page', (
    tester,
  ) async {
    final (_, host, seen) = await _start(
      tester,
      host: _Host(second: {'state': 'missing'}),
    );
    await _openConnection(tester);
    expect(find.text(_en.reviewTitle), findsOneWidget);
    await _press(tester, 'review-sign-in');
    final ask = host.asked.single;
    expect(
      (ask['control'], ask['with'], ask['seen']),
      ('sign_in', 'openrouter', 'r1'),
    );
    expect(seen.pages, [Uri.parse('https://openrouter.ai/auth?state=example')]);
    expect(find.text(_en.reviewWaiting('OpenRouter')), findsOneWidget);
    expect(find.textContaining('://'), findsNothing);
  }, variant: _macOS);

  // Misuse: an address that is not the service's own is never opened.
  testWidgets('a sign-in address elsewhere is not opened', (tester) async {
    final host = _Host(second: {'state': 'missing'})
      ..address = 'https://example.org/auth?state=x';
    final (_, _, seen) = await _start(tester, host: host);
    await _openConnection(tester);
    await _press(tester, 'review-sign-in');
    expect(host.asked, hasLength(1));
    expect(seen.pages, isEmpty);
  }, variant: _macOS);

  // Owner, U13: saying no to the terms changes nothing at the host; saying yes
  // names what the person saw.
  testWidgets('declining sends nothing, agreeing names the seen revision', (
    tester,
  ) async {
    final (_, host, _) = await _start(tester);
    await _openConnection(tester);
    await _press(tester, 'review-ask');
    expect(find.text(_en.reviewAskTitle('OpenRouter')), findsOneWidget);
    await _press(tester, 'review-not-now');
    expect(host.asked, isEmpty);
    expect(host.automatic, isFalse);
    await _press(tester, 'review-ask');
    await _press(tester, 'review-confirm');
    expect(host.asked.single['control'], 'automatic');
    expect(host.asked.single['seen'], 'r1');
    expect(host.automatic, isTrue);
    expect(find.byKey(const Key('review-off')), findsOneWidget);
  }, variant: _macOS);

  // Fault: the setting changed elsewhere. The press is refused, nothing is
  // switched on, and the card shows what is true now.
  testWidgets('a stale card is refused and then shows the host', (
    tester,
  ) async {
    final (_, host, _) = await _start(tester);
    await _openConnection(tester);
    await _press(tester, 'review-ask');
    host.quietly(() => host.automatic = true);
    await _press(tester, 'review-confirm');
    // It named what it had seen, and the host turned it down.
    expect(host.asked.single['seen'], 'r1');
    expect(host.revision, 'r2');
    expect(find.byKey(const Key('review-confirm')), findsNothing);
    expect(find.byKey(const Key('review-off')), findsOneWidget);
  }, variant: _macOS);

  // Owner, U13: with the setting off, one message can be read by both, said in
  // full first. The choice is frozen into that request and is for it alone.
  testWidgets('both services for one message, and not the next', (
    tester,
  ) async {
    final (state, _, _) = await _start(tester);
    // The first request is not answered, so the next ones wait in the outbox
    // with the words they were frozen with.
    Map<String, Object?> frozen(int n) => state.outbox.requests[n].frozen;
    expect(find.text(_en.reviewChoiceOnce('OpenRouter')), findsOneWidget);
    expect(_ticked(), isFalse);
    await _send(tester, 'Plain one');
    // Nothing is chosen, so nothing is added: the host follows the setting.
    expect(frozen(0).containsKey('review'), isFalse);
    await tester.tap(_key('review-choice'));
    await tester.pump();
    expect(_ticked(), isTrue);
    await _send(tester, 'Add two and two.');
    expect(frozen(1)['review'], {'mode': 'once', 'seen': 'r1'});
    expect(_ticked(), isFalse);
    await _send(tester, 'And the next');
    expect(frozen(2).containsKey('review'), isFalse);
  }, variant: _macOS);

  // Misuse: "do not share this message" is never turned into sharing by news
  // that arrives while it is written, before it is frozen, or by a new language.
  testWidgets('a single never becomes automatic or once', (tester) async {
    final (state, host, _) = await _start(tester, host: _Host(automatic: true));
    await tester.tap(_key('review-choice'));
    await tester.pump();
    // The setting is turned off elsewhere: still the first service alone.
    host.change(() => host.automatic = false);
    await tester.pumpAndSettle();
    expect(find.text(_en.reviewChoiceSingle('ChatGPT')), findsOneWidget);
    expect(_ticked(), isTrue);
    // And on again, then the language: the same.
    host.change(() => host.automatic = true);
    await tester.pumpAndSettle();
    await chooseLanguage(tester, 'id');
    expect(find.text(_id.reviewChoiceSingle('ChatGPT')), findsOneWidget);
    expect(_ticked(), isTrue);
    await _send(tester, 'Jangan dibagikan.');
    expect(state.outbox.requests.single.frozen['review'], {'mode': 'single'});
  }, variant: _macOS);

  // Fault U04. A restore leaves the frozen request alone. Editing its words
  // under the new authority can carry over a restriction, not a grant.
  for (final single in [true, false]) {
    testWidgets('edit after restore keeps only restrictions, single $single', (
      tester,
    ) async {
      final (state, host, seen) = await _start(
        tester,
        host: _Host(automatic: single),
      );
      await _press(tester, 'review-choice');
      await _send(tester, 'Before restore');
      final first = seen.sent.single;
      host.generation = '2';
      host.news.add(host.view);
      await tester.pumpAndSettle();
      expect(state.outbox.requests.single.frozen, first);
      await _press(tester, 'edit-0');
      expect(_ticked(), single);
      await _send(tester, 'After restore');
      expect(seen.sent.last['authorityGeneration'], '2');
      expect(seen.sent.last['review'], single ? {'mode': 'single'} : null);
    }, variant: _macOS);
  }

  // Misuse U13. A once cannot transfer to a different reader, even if a host
  // repeats the revision while switching the order of the two services.
  testWidgets('a once cannot follow a different reader on the same revision', (
    tester,
  ) async {
    final (_, host, seen) = await _start(tester);
    await _press(tester, 'review-choice');
    expect(_ticked(), isTrue);
    host.primary = 'openrouter';
    host.second = {'state': 'ready', 'with': 'chatgpt'};
    host.news.add(host.view);
    await tester.pumpAndSettle();
    expect(find.text(_en.reviewChoiceOnce('ChatGPT')), findsOneWidget);
    expect(_ticked(), isFalse);
    await _send(tester, 'Only the current primary.');
    expect(seen.sent.single.containsKey('review'), isFalse);
  }, variant: _macOS);

  // Misuse: a once made on one revision is not sent on another, even when only
  // the second service changed and the setting is the same.
  testWidgets('a once is not reused on another revision', (tester) async {
    final (state, host, _) = await _start(tester);
    await tester.tap(_key('review-choice'));
    await tester.pump();
    host.change(() => host.second = {'state': 'ready', 'with': 'openrouter'});
    await tester.pumpAndSettle();
    expect(_ticked(), isFalse);
    await _send(tester, 'After the news');
    expect(state.outbox.requests.single.frozen.containsKey('review'), isFalse);
  }, variant: _macOS);

  // Owner, U13: with the setting on, one message can go to the first service
  // alone.
  testWidgets('the first service alone for one message', (tester) async {
    final (_, _, seen) = await _start(tester, host: _Host(automatic: true));
    expect(find.text(_en.reviewChoiceSingle('ChatGPT')), findsOneWidget);
    await tester.tap(_key('review-choice'));
    await tester.pump();
    await _send(tester, 'Keep this private');
    expect(seen.sent.last['review'], {'mode': 'single'});
  }, variant: _macOS);

  // Fault: what was ticked on older words is not carried to newer ones. The box
  // shows it unticked, and the request that follows carries no choice.
  testWidgets('a choice does not survive a change of what was shown', (
    tester,
  ) async {
    final (_, host, seen) = await _start(tester);
    await tester.tap(_key('review-choice'));
    await tester.pump();
    expect(_ticked(), isTrue);
    host.change(() => host.automatic = true);
    await tester.pumpAndSettle();
    // The other sentence is on the screen, and it is not chosen.
    expect(find.text(_en.reviewChoiceSingle('ChatGPT')), findsOneWidget);
    expect(_ticked(), isFalse);
    await _send(tester, 'After the change');
    expect(seen.sent.last.containsKey('review'), isFalse);
  }, variant: _macOS);

  // Owner, U13: a change of language keeps what was chosen, says it in the new
  // language, and what left is not changed by later news.
  testWidgets('language and news do not change a frozen choice', (
    tester,
  ) async {
    final (state, host, seen) = await _start(tester);
    await tester.tap(_key('review-choice'));
    await tester.pump();
    await chooseLanguage(tester, 'id');
    expect(find.text(_id.reviewChoiceOnce('OpenRouter')), findsOneWidget);
    expect(_ticked(), isTrue);
    await _send(tester, 'Tambahkan dua dan dua.');
    expect(seen.sent.single['review'], {'mode': 'once', 'seen': 'r1'});
    host.change(() => host.automatic = true);
    await tester.pumpAndSettle();
    expect(state.outbox.requests.single.frozen['review'], {
      'mode': 'once',
      'seen': 'r1',
    });
  }, variant: _macOS);

  // Misuse: a second service that is not connected, or none, offers no choice.
  testWidgets('no choice without a connected second service', (tester) async {
    for (final host in [
      _Host(second: {'state': 'missing'}),
      _Host(second: {'state': 'signed_out', 'with': 'openrouter'}),
      _Host()..offered = false,
    ]) {
      await _start(tester, host: host);
      expect(_key('review-choice'), findsNothing);
      await tester.pumpWidget(const SizedBox());
    }
  }, variant: _macOS);

  // Misuse: on a phone nothing is offered, and nothing is added to a request.
  testWidgets('a phone offers neither the card nor the choice', (tester) async {
    final (_, _, seen) = await _start(tester);
    expect(_key('review-choice'), findsNothing);
    await _openConnection(tester);
    expect(_key('review'), findsNothing);
    await _send(tester, 'From the phone');
    expect(seen.sent.last.containsKey('review'), isFalse);
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  // Owner, U13: each answer says by itself what came of the second opinion; one
  // that had none says nothing.
  testWidgets('every answer states its own outcome', (tester) async {
    final host = _Host(automatic: true)
      ..turns = [
        _turn('m1', 'First answer', 'revised'),
        _turn('m2', 'Second answer', 'unchanged'),
        _turn('m3', 'Third answer', 'skipped'),
        _turn('m4', 'Fourth answer'),
      ];
    await _start(tester, host: host);
    // The chat opens on the newest message; the older ones above it are built
    // only once they come near the view.
    await tester.drag(_key('extras-chat'), const Offset(0, 1500));
    await tester.pumpAndSettle();
    expect(_key('reviewed'), findsNWidgets(3));
    for (final line in [
      _en.reviewedRevised('OpenRouter'),
      _en.reviewedUnchanged('OpenRouter'),
      _en.reviewedSkipped('OpenRouter'),
    ]) {
      expect(find.text(line), findsOneWidget);
    }
  }, variant: _macOS);
}
