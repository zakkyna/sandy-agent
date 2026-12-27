import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:sandy/client.dart';

import 'support.dart';

List<Map<String, Object?>> cases() => [
  for (final c in fixture('review-exchanges.json')! as List)
    (c as Map).cast<String, Object?>(),
];

Map<String, Object?> copy(Object? json) =>
    (jsonDecode(jsonEncode(json)) as Map).cast();

/// The chat of a recorded case, changed by [edit] before it is read.
HostReply read(int index, void Function(Map<String, Object?> chat) edit) {
  final reply = copy(cases()[index]['reply']);
  edit((reply['chat']! as Map).cast());
  return decodeReply(reply);
}

ChatReply chat(int index) => decodeReply(cases()[index]['reply']) as ChatReply;

void main() {
  // Owner, U13: the app asks exactly what the host accepted.
  test('every recorded request is built by the helpers', () {
    final all = cases();
    expect(
      controlReview(
        ReviewControl.signIn,
        authorityGeneration: '1',
        seen: 'r1',
        with_: BrainMaker.openrouter,
      ),
      all[0]['request'],
    );
    expect(getChat, all[1]['request']);
    final submit = copy(all[2]['request'])..remove('review');
    expect(withReview(submit, const ReviewOnce('r3')), all[2]['request']);
    expect(
      controlReview(
        ReviewControl.automatic,
        authorityGeneration: '1',
        seen: 'r3',
      ),
      all[3]['request'],
    );
    expect(
      controlReview(ReviewControl.off, authorityGeneration: '1', seen: 'r4'),
      all[4]['request'],
    );
  });

  // Owner, U13: the same recorded requests find their recorded replies.
  test(
    'the fixture host answers the built requests with typed replies',
    () async {
      final host = FixtureHostClient(cases());
      final sent = await host.exchange(
        withReview(
          copy(cases()[2]['request'])..remove('review'),
          const ReviewOnce('r3'),
        ),
      );
      expect(sent, isA<SentReply>());
      // A request that names another service is not the recorded one.
      await expectLater(
        host.exchange(
          controlReview(
            ReviewControl.signIn,
            authorityGeneration: '1',
            seen: 'r1',
            with_: BrainMaker.chatgpt,
          ),
        ),
        throwsStateError,
      );
    },
  );

  // Misuse: the host takes only these controls; each is spelled as it expects.
  test('every control is sent with a name only when it signs in', () {
    const names = {
      ReviewControl.signIn: 'sign_in',
      ReviewControl.cancel: 'cancel',
      ReviewControl.signOut: 'sign_out',
      ReviewControl.automatic: 'automatic',
      ReviewControl.off: 'off',
    };
    expect(names.keys, ReviewControl.values);
    for (final MapEntry(:key, :value) in names.entries) {
      final ask = controlReview(
        key,
        authorityGeneration: '2',
        seen: 'r9',
        with_: key == ReviewControl.signIn ? BrainMaker.chatgpt : null,
      );
      expect(ask['control'], value);
      expect(ask.containsKey('with'), key == ReviewControl.signIn);
      expect(ask['seen'], 'r9');
      expect(ask['authorityGeneration'], '2');
      expect(ask.keys.toSet(), {
        'protocol',
        'operation',
        'authorityGeneration',
        'seen',
        'control',
        if (key == ReviewControl.signIn) 'with',
      });
    }
  });

  // Misuse: a name with a control that is not a sign-in, or the test maker, is
  // refused by the host, so the app never builds it.
  test('a sign-in names one real service and others name none', () {
    expect(
      () => controlReview(
        ReviewControl.signIn,
        authorityGeneration: '1',
        seen: 'r1',
        with_: BrainMaker.test,
      ),
      throwsA(isA<AssertionError>()),
    );
    expect(
      () => controlReview(
        ReviewControl.signIn,
        authorityGeneration: '1',
        seen: 'r1',
      ),
      throwsA(isA<AssertionError>()),
    );
    expect(
      () => controlReview(
        ReviewControl.off,
        authorityGeneration: '1',
        seen: 'r1',
        with_: BrainMaker.openrouter,
      ),
      throwsA(isA<AssertionError>()),
    );
  });

  // Owner, U13: one message goes to one service, to both, or follows the
  // setting. The host has no `automatic` mode on a message.
  test('a message names single, once with what was seen, or nothing', () {
    final frozen = <String, Object?>{'operation': 'SubmitMessage', 'x': 1};
    expect(withReview(frozen, null), frozen);
    expect(withReview(frozen, null).containsKey('review'), isFalse);
    expect(withReview(frozen, const ReviewSingle())['review'], {
      'mode': 'single',
    });
    expect(withReview(frozen, const ReviewOnce('r7'))['review'], {
      'mode': 'once',
      'seen': 'r7',
    });
    // The request that was frozen is not changed.
    expect(frozen.containsKey('review'), isFalse);
  });

  // Owner, U13: connecting a second service shows its own state beside the first.
  test('the second sign-in is its own brain, not the first one', () {
    final reply = chat(0);
    expect(reply.brain.status, BrainStatus.ready);
    expect(reply.brain.maker, BrainMaker.chatgpt);
    final review = reply.review!;
    expect(review.revision, 'r2');
    expect(review.automatic, isFalse);
    expect(review.brain.status, BrainStatus.signingIn);
    expect(review.brain.address, 'https://openrouter.ai/auth?state=example');
    expect(review.ready, isFalse);
  });

  // Owner, U13: signing in alone does not authorize sharing.
  test('two ready accounts are still off until the person allows it', () {
    final review = chat(1).review!;
    expect(review.ready, isTrue);
    expect(review.brain.maker, BrainMaker.openrouter);
    expect(chat(1).brain.maker, BrainMaker.chatgpt);
    expect(review.automatic, isFalse);
  });

  // Owner, U13: the result names the second service and whether words changed.
  test('an answer names who read it and what came of it', () {
    final on = chat(3);
    expect(on.review!.automatic, isTrue);
    final done = on.turns.single.reply!.review!;
    expect(done.by, BrainMaker.openrouter);
    expect(done.status, ReviewStatus.revised);
    // Turning it off leaves the answer and says it was not read.
    final off = chat(4);
    expect(off.review!.automatic, isFalse);
    expect(off.turns.single.reply!.review!.status, ReviewStatus.skipped);
    expect(off.turns.single.reply!.text, 'Lunch is at noon.');
  });

  // Owner, U13: every status the host can say is readable, and `unchanged` too.
  test('all three outcomes are read', () {
    for (final MapEntry(:key, :value) in {
      'skipped': ReviewStatus.skipped,
      'unchanged': ReviewStatus.unchanged,
      'revised': ReviewStatus.revised,
    }.entries) {
      final reply = read(3, (chat) {
        ((chat['turns']! as List).single as Map)['reply']['review']['status'] =
            key;
      }) as ChatReply;
      expect(reply.turns.single.reply!.review!.status, value);
    }
    expect(ReviewStatus.values, hasLength(3));
  });

  // Fault: a host that cannot review sends no review, and nothing changes.
  test('a chat without a second service reads as before', () {
    final reply = read(3, (chat) {
      chat.remove('review');
      ((chat['turns']! as List).single as Map)['reply'].remove('review');
    }) as ChatReply;
    expect(reply.review, isNull);
    expect(reply.turns.single.reply!.review, isNull);
    expect(reply.turns.single.reply!.text, 'Two plus two is four.');
    expect(reply.brain.maker, BrainMaker.chatgpt);
  });

  // Fault: an unreadable review is not shown as part of it, and not as none.
  test('an unreadable review needs an update, never success', () {
    final broken = <void Function(Map<String, Object?>)>[
      (c) => (c['review']! as Map)['revision'] = 3,
      (c) => (c['review']! as Map).remove('automatic'),
      (c) => (c['review']! as Map)['automatic'] = 'yes',
      (c) => (c['review']! as Map).remove('brain'),
      (c) => (c['review']! as Map)['brain'] = {'state': 'waiting'},
      (c) => (c['review']! as Map)['brain'] = {'state': 'signing_in'},
      // A service that is not known is not taken for ChatGPT.
      (c) => (c['review']! as Map)['brain'] = {'state': 'ready', 'with': 'x'},
      (c) => (c['review']! as Map)['brain'] = {'state': 'ready'},
      (c) => c['review'] = 'on',
    ];
    for (final edit in broken) {
      expect(read(3, edit), isA<UpdateNeededReply>());
    }
    final outcome = <void Function(Map)>[
      (r) => r['review'] = {'with': 'openrouter', 'status': 'agreed'},
      (r) => r['review'] = {'with': 'other', 'status': 'revised'},
      (r) => r['review'] = {'status': 'revised'},
      (r) => r['review'] = {'with': 'openrouter'},
      (r) => r['review'] = 'revised',
    ];
    for (final edit in outcome) {
      expect(
        read(3, (c) => edit(((c['turns']! as List).single as Map)['reply'])),
        isA<UpdateNeededReply>(),
      );
    }
  });

  // Fault: an old or newer host is not read as agreeing with this app.
  test('a newer protocol and unknown fields keep their old behavior', () {
    final newer = copy(cases()[3]['reply'])..['protocol'] = {'major': 2};
    expect(decodeReply(newer), isA<UpdateNeededReply>());
    final extra = copy(cases()[3]['reply']);
    ((extra['chat']! as Map)['review'] as Map)['note'] = 'new';
    expect(decodeReply(extra), isA<ChatReply>());
  });

  // Fault: an old view of the setting is refused, and the person sees the new one.
  test('a stale choice is a conflict, and a bad one an invalid request', () {
    for (final code in ['conflict', 'invalid_request', 'unavailable']) {
      final refused = decodeReply({
        'protocol': {'major': 1, 'minor': 0},
        'status': 'refused',
        'code': code,
      });
      expect(refused, isA<RefusedReply>());
      expect((refused as RefusedReply).code, code);
    }
    expect(
      decodeReply({
        'protocol': {'major': 1, 'minor': 0},
        'status': 'refused',
        'code': 'review_gone',
      }),
      isA<UpdateNeededReply>(),
    );
  });
}
