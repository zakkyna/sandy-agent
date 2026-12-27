import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/computer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/general.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/offer.dart';
import 'package:sandy/phone.dart';
import 'package:sandy/phone_trial.dart';
import 'package:sandy/theme.dart';

import 'support.dart';

typedef Json = Map<String, Object?>;
Json example(int at, String what) =>
    ((fixture('web-exchanges.json') as List)[at] as Map)[what] as Json;

// Use, U25 / U28: check a scheduled report and its saved rules on a phone.
Json savedReport() {
  Json chat(String kind) =>
      (fixture('$kind-exchanges.json') as List).first['reply']['chat'] as Json;
  final report = chat('way');
  final schedules = chat('clock')['schedules'] as List;
  schedules.single['text'] = 'Write the client report.';
  report['schedules'] = schedules;
  report['brain'] = {'state': 'ready'};
  final turn = (report['turns'] as List).single as Json;
  turn['parts'] = [
    {'kind': 'text', 'text': 'Write a short daily client report.', 'marks': []},
  ];
  turn['reply'] = {
    'text': 'Here is the schedule and the format.',
    'files': [],
    'did': [],
  };
  return {...ok, 'chat': report};
}

const invitation = (
  ticket: '{"link":1,"host":"desk","port":1234,"code":"trial"}',
  expires: 300000,
);
const start = {'phoneId': 'phone-1', 'number': '0061'};
const accepted = {'phoneId': 'phone-1'};
const ok = {
  'status': 'ok',
  'protocol': {'major': 1, 'minor': 0},
};
const missing = {
  'status': 'refused',
  'protocol': {'major': 1, 'minor': 0},
  'code': 'unavailable',
};
Json message() =>
    ComposerDraft(draftId: 'd1', content: Content('Make a correction.')).freeze(
      commandId: 'request',
      clientMessageId: 'local',
      authorityGeneration: '1',
    );
Json sent([String id = 'request']) => {
  ...ok,
  'receipt': {
    'commandId': id,
    'message': {'messageId': 'answer'},
  },
};
Json stop() => controlWork(
  commandId: 'stop',
  authorityGeneration: '1',
  workId: 'wrk_1',
  expectedRevision: '1',
  control: WorkControl.stop,
);
Json stopped([String id = 'wrk_1']) => {
  ...ok,
  'receipt': {
    'commandId': 'stop',
    'work': [
      {'workId': id, 'state': 'stopped'},
    ],
  },
};

/// A synthetic transport. Sending a request records its actual encoded bytes
/// before a reply can be lost, delayed or replaced by removal.
class Peer implements PhoneLink {
  Peer({this.host = 'desk', this.port = 1234, this.reply});
  @override
  final String host;
  @override
  final int port;
  final FutureOr<Object?> Function(Json request)? reply;
  final greetings = <Json>[];
  final calls = <Json>[];
  List<Object?> get operations => calls.map((r) => r['operation']).toList();
  final lines = StreamController<Object?>();
  final ended = Completer<int>();
  @override
  Future<int> get closed => ended.future;
  @override
  void close() {
    if (!ended.isCompleted) ended.complete(4);
    if (!lines.isClosed) lines.close();
  }

  @override
  Stream<Object?> hello(Json request) {
    greetings.add(request);
    return lines.stream;
  }

  @override
  Future<Object?> request(Uint8List bytes) async {
    final command = jsonDecode(utf8.decode(bytes)) as Json;
    calls.add(command);
    if (reply != null) return reply!(command);
    if (command['operation'] == 'GetChat') return example(0, 'reply');
    return missing;
  }

  Future<void> pair(PhoneClient phone) async {
    lines
      ..add(start)
      ..add(accepted);
    await phone.connect(this, invitation: invitation, name: 'My phone');
    expect(phone.state, PhoneState.ready);
  }

  Future<void> reconnect(PhoneClient phone) async {
    lines.add(accepted);
    await phone.connect(this);
    expect(greetings, [
      {'link': 1, 'phoneId': 'phone-1'},
    ]);
  }

  Future<void> end(int reason) async {
    ended.complete(reason);
    await Future<void>.delayed(Duration.zero);
  }
}

class Owner implements HostClient {
  Owner(this.steps);
  final List<int> steps;
  final records = fixture('phone-exchanges.json') as List;
  @override
  Stream<HostReply> get updates => const Stream.empty();
  @override
  Future<HostReply> exchange(Json request) async {
    final row = records[steps.removeAt(0)] as Json;
    expect(request, row['request']);
    return decodeReply(row['reply']);
  }
}

Widget ownerApp(
  Owner owner,
  ValueChanged<PhoneCode> offer,
  DateTime Function() now, {
  String language = 'en',
  Brightness brightness = Brightness.light,
}) => MaterialApp(
  debugShowCheckedModeBanner: false,
  localizationsDelegates: const [
    AppLocalizations.delegate,
    ...GlobalMaterialLocalizations.delegates,
  ],
  supportedLocales: AppLocalizations.supportedLocales,
  locale: Locale(language),
  theme: sandyTheme(brightness),
  home: PhoneOwnerTrial(host: owner, generation: '1', offer: offer, now: now),
);

void main() {
  late PhoneClient phone;
  late Directory temp;
  var clock = 0;
  setUp(() {
    temp = tempDir();
    clock = 0;
    phone = PhoneClient(
      temp,
      now: () => DateTime.fromMillisecondsSinceEpoch(clock),
    );
    addTearDown(phone.dispose);
  });

  // Owner, U25: the computer warns about full access before confirming.
  testWidgets('the owner compares the number and removes this phone', (
    tester,
  ) async {
    final owner = Owner([0, 1, 2, 3, 4]);
    PhoneCode? offered;
    await tester.pumpWidget(
      ownerApp(
        owner,
        (code) => offered = code,
        () => DateTime.fromMillisecondsSinceEpoch(1700000000000),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.text('Connect a phone'));
    await tester.pumpAndSettle();
    expect(offered?.ticket, 'example-only');
    expect(find.textContaining('example-only'), findsNothing);
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpAndSettle();
    expect(find.text('0061'), findsOneWidget);
    expect(find.text('My phone'), findsOneWidget);
    expect(find.textContaining('all messages and files'), findsOneWidget);
    await tester.tap(find.text('Digits match, allow access'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Remove access'));
    await tester.pumpAndSettle();
    expect(find.textContaining('Access removed'), findsOneWidget);
    expect(find.textContaining('files Sandy saved earlier'), findsOneWidget);
    expect(owner.steps, isEmpty);
  });

  // Misuse, U11: at the deadline, read the list again without approving.
  testWidgets('the computer refuses a late confirmation tap', (tester) async {
    final owner = Owner([2, 0]);
    await tester.pumpWidget(
      ownerApp(
        owner,
        (_) {},
        () => DateTime.fromMillisecondsSinceEpoch(1700000000000 + clock),
      ),
    );
    await tester.pumpAndSettle();
    clock = 120000;
    await tester.tap(find.text('Digits match, allow access'));
    await tester.pumpAndSettle();
    expect(find.text('0061'), findsNothing);
    expect(owner.steps, isEmpty);
  });

  // Misuse, U11: a second phone cannot inherit an earlier confirmation.
  testWidgets('a tap for an older waiting phone only refreshes the list', (
    tester,
  ) async {
    final owner = Owner([2, 2, 0]);
    await tester.pumpWidget(
      ownerApp(
        owner,
        (_) {},
        () => DateTime.fromMillisecondsSinceEpoch(1700000000000),
      ),
    );
    await tester.pumpAndSettle();
    final previous = tester
        .widget<FilledButton>(find.byType(FilledButton))
        .onPressed!;
    final reply = (owner.records[2] as Map)['reply'] as Map;
    final asking = (reply['phones'] as Map)['asking'] as Map;
    asking['askingId'] = 'different';
    asking['number'] = '1123';
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpAndSettle();
    expect(find.text('1123'), findsOneWidget);
    previous();
    await tester.pumpAndSettle();
    expect(owner.steps, isEmpty);
    expect(find.text('1123'), findsNothing);
  });

  // Use, U16: General and the unsent draft survive a temporary disconnection.
  testWidgets(
    'continue General in Indonesian and erase the entire view on removal',
    (tester) async {
      tester.view.physicalSize = const Size(360, 780);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final peer = Peer();
      final next = Peer()..lines.add(accepted);
      await tester.pumpWidget(
        PhoneTrial(
          phone: phone,
          languages: const ['id'],
          connect: () => phone.chat == null
              ? phone.connect(peer, invitation: invitation, name: 'HP')
              : phone.connect(next),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.widgetWithText(FilledButton, 'Hubungkan HP'));
      peer.lines.add(start);
      await tester.pumpAndSettle();
      expect(find.text('0061'), findsOneWidget);
      expect(find.byType(GeneralScreen), findsNothing);
      peer.lines.add(accepted);
      await tester.pumpAndSettle();
      final composer = find.byKey(const Key('composer'));
      expect(composer, findsOneWidget);
      expect(
        find.textContaining('kurs dolar', findRichText: true),
        findsWidgets,
      );
      peer.ended.complete(4);
      await tester.pumpAndSettle();
      expect(find.textContaining('Terputus.'), findsOneWidget);
      final approve = find.byKey(const Key('yes-qst_1'));
      await tester.ensureVisible(approve);
      await tester.pumpAndSettle();
      await tester.tap(approve.hitTestable());
      await tester.pumpAndSettle();
      await tester.enterText(composer, 'Tolong revisi');
      await tester.pump(saveDelay);
      await tester.tap(find.text('Sambungkan lagi'));
      await tester.pumpAndSettle();
      expect(find.text('Tolong revisi'), findsOneWidget);
      expect(next.operations, isNot(contains('AnswerQuestion')));
      expect(phone.drafts.outbox(), isEmpty);
      final context = tester.element(composer);
      unawaited(
        showDialog<void>(
          context: context,
          builder: (_) => const AlertDialog(title: Text('Old preview')),
        ),
      );
      await tester.pumpAndSettle();
      expect(find.text('Old preview'), findsOneWidget);
      next.ended.complete(1);
      await tester.pumpAndSettle();
      expect(find.textContaining('Akses dicabut.'), findsOneWidget);
      expect(find.text('Old preview'), findsNothing);
      expect(find.byType(GeneralScreen, skipOffstage: false), findsNothing);
      expect(temp.listSync(), isEmpty);
    },
  );

  // Owner, U25 / Misuse, U11: the phone can read, but only the computer
  // can change a schedule or a saved way, in General or in their lists.
  testWidgets('only the computer shows schedule and way controls', (
    tester,
  ) async {
    final report = savedReport();
    final desktop = await pumpApp(tester, DraftStore(tempDir()));
    desktop.receive(decodeReply(report));
    await tester.pumpAndSettle();
    const controls = [
      'schedule-off-sch_1',
      'schedule-delete-sch_1',
      'way-edit-way_1',
      'way-delete-way_1',
    ];
    for (final id in controls) {
      expect(
        tester.widget<TextButton>(find.byKey(Key(id))).onPressed,
        isNotNull,
      );
    }
    final peer = Peer(reply: (_) => report);
    unawaited(peer.pair(phone));
    await tester.pump();
    expect(phone.state, PhoneState.ready);
    tester.view.physicalSize = const Size(360, 780);
    await tester.pumpWidget(
      PhoneTrial(phone: phone, languages: const ['id'], connect: () {}),
    );
    await tester.pumpAndSettle();
    void readOnly() {
      expect(find.text('Atur di komputer Anda.'), findsWidgets);
      expect(
        find.descendant(
          of: find.byType(OfferCard),
          matching: find.byType(TextButton),
        ),
        findsNothing,
      );
    }

    readOnly();
    for (final (page, words) in [
      ('schedules-open', 'Write the client report.'),
      ('ways-open', 'At most five lines.'),
    ]) {
      expect(find.text(words), findsOneWidget);
      await tester.tap(find.byKey(Key(page)));
      await tester.pumpAndSettle();
      expect(
        find.descendant(of: find.byType(Dialog), matching: find.text(words)),
        findsOneWidget,
      );
      readOnly();
      await tester.tap(find.byIcon(Icons.arrow_back));
      await tester.pumpAndSettle();
    }
    expect(peer.operations.toSet(), {'GetChat'});
    await tester.pumpWidget(const SizedBox());
  });

  // Fault, U16: a missing message reply in General resumes via its receipt.
  testWidgets('the outbox asks for proof after losing a revision reply', (
    tester,
  ) async {
    final peer =
        Peer(
            reply: (r) {
              if (r['operation'] == 'GetChat') return example(0, 'reply');
              throw const SocketException('reply lost');
            },
          )
          ..lines.add(start)
          ..lines.add(accepted);
    var received = false;
    final next = Peer(
      reply: (r) {
        if (r['operation'] == 'GetReceipt') {
          received = true;
          return sent(r['commandId'] as String);
        }
        final reply = example(0, 'reply');
        if (received) {
          final chat = reply['chat'] as Map;
          chat['revision'] = 'a002';
          (chat['turns'] as List).add({
            'messageId': 'answer',
            'parts': [
              {'kind': 'text', 'text': 'Make a correction.', 'marks': []},
            ],
          });
        }
        return reply;
      },
    )..lines.add(accepted);
    unawaited(phone.connect(peer, invitation: invitation, name: 'Phone'));
    await tester.pumpWidget(
      PhoneTrial(
        phone: phone,
        languages: const ['en'],
        connect: () => phone.connect(next),
      ),
    );
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(const Key('composer')),
      'Make a correction.',
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('send')).hitTestable());
    await tester.pumpAndSettle();
    final request = peer.calls.singleWhere(
      (c) => c['operation'] == 'SubmitMessage',
    );
    expect(request['channelId'], 'general');
    expect(request['authorityGeneration'], '1');
    expect(phone.unconfirmed, isTrue);
    await tester.tap(find.text('Reconnect'));
    // A delivery indicator runs until the revised message appears in chat.
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(next.calls, [getChat, getReceipt(request['commandId'] as String)]);
    expect(phone.unconfirmed, isFalse);
    expect(
      phone.drafts.outbox().single['local'],
      containsPair('delivered', true),
    );
    await tester.pump(const Duration(seconds: 2));
    await tester.pumpAndSettle();
    expect(next.operations, ['GetChat', 'GetReceipt', 'GetChat']);
    expect(phone.drafts.outbox(), isEmpty);
    expect(
      find.textContaining('Make a correction.', findRichText: true),
      findsWidgets,
    );
    await tester.pumpWidget(const SizedBox());
  });

  // Owner, U25: no content before the exact waiting phone is confirmed.
  test('four digits, matching grant, then the existing chat', () async {
    final peer = Peer();
    final pairing = phone.connect(
      peer,
      invitation: invitation,
      name: 'My phone',
    );
    peer.lines.add(start);
    await Future<void>.delayed(Duration.zero);
    expect(peer.greetings, [
      {'link': 1, 'code': 'trial', 'name': 'My phone'},
    ]);
    expect(phone.number, '0061');
    expect(phone.state, PhoneState.compare);
    await expectLater(
      phone.exchange(example(4, 'request')),
      throwsA(isA<NotSent>()),
    );
    expect(peer.calls, isEmpty);
    peer.lines.add(accepted);
    await pairing;
    expect(phone.state, PhoneState.ready);
    expect(peer.calls, [getChat]);
    expect(phone.chat!.turns.single.work!.workId, 'wrk_1');
    expect(phone.number, isNull);
    expect(phone.lastContact, isNotNull);
  });

  // Misuse, U11: a ticket for another peer, a stale code or a switched grant.
  test('a stale ticket or different computer gets no greeting', () async {
    final stranger = Peer(host: 'other');
    await phone.connect(stranger, invitation: invitation, name: 'Phone');
    expect(stranger.greetings, isEmpty);
    clock = invitation.expires;
    final late = Peer();
    await phone.connect(late, invitation: invitation, name: 'Phone');
    expect(late.greetings, isEmpty);
    expect(phone.state, PhoneState.expired);
  });

  // Misuse, U11: reconnect cannot pair again or name a different computer.
  test('a returning phone checks both the computer and grant', () async {
    final first = Peer();
    await first.pair(phone);
    await first.end(4);
    for (final other in [Peer(host: 'wrong'), Peer(port: 2345)]) {
      await phone.connect(other);
      expect(other.greetings, isEmpty);
    }
    final wrongGrant = Peer()..lines.add({'phoneId': 'wrong'});
    await phone.connect(wrongGrant);
    expect(wrongGrant.calls, isEmpty);
    expect(phone.state, PhoneState.offline);
    final next = Peer();
    await next.reconnect(phone);
    expect(next.calls, [getChat]);
    expect(phone.state, PhoneState.ready);
  });

  // Misuse, U11: never show a desktop sign-in, unscoped or foreign chat.
  test('only an explicitly scoped chat may enable the phone', () async {
    final peer = Peer();
    await peer.pair(phone);
    final original = phone.chat!;
    await peer.end(4);
    for (final bad in ['generation', 'channel', 'sign-in']) {
      final reply = example(0, 'reply');
      final chat = reply['chat'] as Map;
      if (bad == 'generation') chat.remove('authorityGeneration');
      if (bad == 'channel') chat['channelId'] = 'other';
      if (bad == 'sign-in') {
        chat['brain'] = {'state': 'signing_in', 'address': 'example-only'};
      }
      final next = Peer(reply: (_) => reply);
      await next.reconnect(phone);
      expect(phone.state, PhoneState.offline);
      expect(phone.chat, same(original));
      await expectLater(
        phone.exchange(example(4, 'request')),
        throwsA(isA<NotSent>()),
      );
      expect(next.calls, [getChat]);
    }
  });

  // Fault, U25: a confirmation arrives late or for another waiting phone.
  test('late confirmation and wrong phone ID never unlock the chat', () async {
    for (final late in [false, true]) {
      final peer = Peer();
      final pairing = phone.connect(
        peer,
        invitation: (
          ticket: invitation.ticket.replaceFirst('trial', 'trial-$late'),
          expires: invitation.expires,
        ),
        name: 'Phone',
      );
      peer.lines.add(start);
      await Future<void>.delayed(Duration.zero);
      if (late) clock += 120000;
      peer.lines.add(late ? accepted : {'phoneId': 'other'});
      await pairing;
      expect(phone.state, late ? PhoneState.expired : PhoneState.declined);
      expect(peer.calls, isEmpty);
    }
  });

  // Misuse, U25: declining a request consumes that one invitation.
  test('another try needs a new invitation', () async {
    final peer = Peer()..lines.add(start);
    final pairing = phone.connect(peer, invitation: invitation, name: 'Phone');
    await Future<void>.delayed(Duration.zero);
    await peer.end(3);
    await pairing;
    expect(phone.state, PhoneState.declined);
    final retry = Peer();
    await phone.connect(retry, invitation: invitation, name: 'Phone');
    expect(retry.greetings, isEmpty);
    expect(phone.state, PhoneState.expired);
  });

  // Misuse, U11: a phone cannot operate computer controls or another chat.
  test(
    'scope, generation, revision and request size are checked before sending',
    () async {
      final peer = Peer();
      await peer.pair(phone);
      for (final command in [
        getPhones,
        controlSearch(authorityGeneration: '1', allow: true),
        controlSchedule(
          authorityGeneration: '1',
          scheduleId: 'sch_1',
          control: 'on',
        ),
        controlWay(
          authorityGeneration: '1',
          wayId: 'way_1',
          control: 'keep',
          seen: 'r1',
        ),
        {...getChat, 'channelId': 'elsewhere'},
        {...example(4, 'request'), 'authorityGeneration': 'old'},
        {...example(4, 'request'), 'expectedRevision': 'old'},
        {
          ...message(),
          'parts': ['x' * 65536],
        },
      ]) {
        expect(await phone.exchange(command), isA<RefusedReply>());
      }
      expect(peer.calls, [getChat]);
    },
  );

  // Fault, U16: a yes while away never reaches a queue or a later connection.
  test('offline approval cannot be replayed on reconnect', () async {
    final peer = Peer();
    await peer.pair(phone);
    await peer.end(4);
    expect(phone.state, PhoneState.offline);
    await expectLater(
      phone.exchange(example(4, 'request')),
      throwsA(isA<NotSent>()),
    );
    expect(phone.unconfirmed, isFalse);
    expect(phone.drafts.outbox(), isEmpty);
    final next = Peer();
    await next.reconnect(phone);
    expect(next.calls, [getChat]);
    expect(phone.state, PhoneState.ready);
  });

  // Fault, U16: the host applied a revision but the response was interrupted.
  test(
    'a lost message receipt is checked after a fresh chat, never repeated',
    () async {
      final peer = Peer(
        reply: (r) {
          if (r['operation'] == 'GetChat') return example(0, 'reply');
          throw const SocketException('reply lost');
        },
      );
      await peer.pair(phone);
      final request = message();
      await expectLater(
        submit(phone, request),
        throwsA(isA<SocketException>()),
      );
      expect(peer.operations, ['GetChat', 'SubmitMessage']);
      expect(phone.unconfirmed, isTrue);
      final next = Peer(
        reply: (r) =>
            r['operation'] == 'GetChat' ? example(0, 'reply') : sent(),
      );
      await next.reconnect(phone);
      expect(next.calls, [getChat, getReceipt('request')]);
      final response = await submit(phone, request) as SentReply;
      expect(response.messageId, 'answer');
      expect(next.calls, [getChat, getReceipt('request')]);
      expect(phone.unconfirmed, isFalse);
    },
  );

  // Fault, U16: a yes may have arrived. On reconnect ask only for its proof.
  test('only a receipt lookup follows a lost approval', () async {
    final peer = Peer(
      reply: (r) {
        if (r['operation'] == 'GetChat') return example(0, 'reply');
        throw const SocketException('reply lost');
      },
    );
    await peer.pair(phone);
    final yes = example(4, 'request');
    await expectLater(phone.exchange(yes), throwsA(isA<SocketException>()));
    final next = Peer(
      reply: (r) => r['operation'] == 'GetChat'
          ? example(0, 'reply')
          : example(4, 'reply'),
    );
    await next.reconnect(phone);
    expect(peer.operations, ['GetChat', 'AnswerQuestion']);
    expect(next.calls, [getChat, getReceipt('yes')]);
    expect(phone.unconfirmed, isFalse);
    expect(await phone.exchange(yes), isA<ControlReply>());
    expect(next.calls, [getChat, getReceipt('yes')]);
  });

  // Fault, U16: missing proof is not a reason to resubmit or lose the chat.
  test('an unanswered receipt lookup does not disconnect the phone', () async {
    final peer = Peer(
      reply: (r) {
        if (r['operation'] == 'GetChat') return example(0, 'reply');
        throw const SocketException('reply lost');
      },
    );
    await peer.pair(phone);
    final yes = example(4, 'request');
    await expectLater(phone.exchange(yes), throwsA(isA<SocketException>()));
    var available = false;
    final next = Peer(
      reply: (r) => r['operation'] == 'GetChat'
          ? example(0, 'reply')
          : available
          ? example(4, 'reply')
          : missing,
    );
    await next.reconnect(phone);
    await expectLater(phone.exchange(yes), throwsA(isA<ReceiptPending>()));
    expect(phone.state, PhoneState.ready);
    expect(phone.unconfirmed, isTrue);
    available = true;
    expect(await phone.exchange(yes), isA<ControlReply>());
    expect(next.calls, [getChat, ...List.filled(3, getReceipt('yes'))]);
    expect(phone.unconfirmed, isFalse);
  });

  // Owner, U11: removal while offline takes effect on the next contact.
  test(
    'reconnecting a removed phone erases data without a new grant',
    () async {
      final peer = Peer();
      await peer.pair(phone);
      await peer.end(4);
      expect(phone.drafts.saveOutbox([message()]), isTrue);
      final next = Peer();
      final connecting = phone.connect(next);
      await next.end(1);
      await connecting;
      expect(phone.state, PhoneState.removed);
      expect(temp.listSync(), isEmpty);
      expect(next.calls, isEmpty);
    },
  );

  // Fault, U16: a receipt for another job and no receipt both leave Stop pending.
  test(
    'Stop stays unconfirmed until a receipt for that same work arrives',
    () async {
      final peer = Peer(
        reply: (r) => r['operation'] == 'GetChat'
            ? example(0, 'reply')
            : stopped('other'),
      );
      await peer.pair(phone);
      await expectLater(phone.exchange(stop()), throwsFormatException);
      for (final reply in [missing, stopped('other'), stopped()]) {
        final next = Peer(
          reply: (r) =>
              r['operation'] == 'GetChat' ? example(0, 'reply') : reply,
        );
        await next.reconnect(phone);
        expect(next.calls, [getChat, getReceipt('stop')]);
        expect(phone.waitingForStop, reply.toString() != stopped().toString());
        await next.end(4);
      }
    },
  );

  // Fault, U16: a late receipt ends the warning without another Stop.
  testWidgets('the phone keeps checking an outstanding Stop during chat', (
    tester,
  ) async {
    final first = Peer(
      reply: (r) {
        if (r['operation'] == 'GetChat') return example(0, 'reply');
        throw const SocketException('reply lost');
      },
    );
    unawaited(first.pair(phone));
    await tester.pump();
    expect(phone.state, PhoneState.ready);
    final lost = expectLater(
      phone.exchange(stop()),
      throwsA(isA<SocketException>()),
    );
    await tester.pump();
    await lost;
    var ready = false;
    final second = Peer(
      reply: (r) => r['operation'] == 'GetChat'
          ? example(0, 'reply')
          : ready
          ? stopped()
          : missing,
    );
    unawaited(second.reconnect(phone));
    await tester.pump();
    expect(phone.state, PhoneState.ready);
    expect(phone.waitingForStop, isTrue);
    final listening = phone.updates.listen((_) {});
    await tester.pump();
    ready = true;
    await tester.pump(const Duration(seconds: 2));
    expect(phone.waitingForStop, isFalse);
    expect(second.calls, [
      getChat,
      getReceipt('stop'),
      getChat,
      getReceipt('stop'),
    ]);
    unawaited(listening.cancel());
    await tester.pump();
  });

  // Fault, U16: Stop uses its own stream while a file transfer is held up.
  test('Stop does not wait for a chunk and its acknowledgment', () async {
    final held = Completer<Object?>();
    final peer = Peer(
      reply: (r) => switch (r['operation']) {
        'GetChat' => example(0, 'reply'),
        'PutInput' => held.future,
        'ControlWork' => stopped(),
        _ => missing,
      },
    );
    await peer.pair(phone);
    final put = (fixture('input-exchanges.json') as List).first as Json;
    final copying = phone.exchange(put['request'] as Json);
    final result = await phone.exchange(stop()) as ControlReply;
    expect(result.state, 'stopped');
    expect(held.isCompleted, isFalse);
    held.complete(put['reply']);
    expect(await copying, isA<InputReply>());
  });

  // Misuse, U11: removal blocks a late read and clears only managed data.
  test(
    'removal clears managed copies and stops old writes and stale replies',
    () async {
      final late = Completer<Object?>();
      final peer = Peer(
        reply: (r) => switch (r['operation']) {
          'GetChat' => example(0, 'reply'),
          'ReadFile' when r['fileId'] == 'old' => {
            ...ok,
            'data': base64Encode([1, 2, 3]),
          },
          'ReadFile' => late.future,
          _ => missing,
        },
      );
      await peer.pair(phone);
      final own = File('${temp.path}/original')..writeAsStringSync('keep');
      final copy = await phone.copy('old', version: '2');
      expect(peer.calls.last['version'], '2');
      expect(copy!.readAsBytesSync(), [1, 2, 3]);
      final drafts = phone.drafts;
      expect(drafts.saveOutbox([message()]), isTrue);
      final reading = phone.copy('later');
      await peer.end(1);
      late.complete({
        ...ok,
        'data': base64Encode([4]),
      });
      await expectLater(reading, throwsA(isA<SocketException>()));
      expect(phone.state, PhoneState.removed);
      expect(phone.chat, isNull);
      expect(copy.existsSync(), isFalse);
      expect(drafts.saveOutbox([message()]), isFalse);
      expect(temp.listSync().map((item) => item.path), [own.path]);
      final replacement = Peer();
      await phone.connect(replacement, invitation: invitation, name: 'Phone');
      expect(replacement.greetings, isEmpty);
    },
  );

  // Fault, U11: a restored computer does not inherit the old phone's access.
  test(
    'a different generation erases the old chat before any command resumes',
    () async {
      final peer = Peer();
      await peer.pair(phone);
      expect(phone.drafts.saveOutbox([message()]), isTrue);
      await peer.end(4);
      expect(phone.drafts.outbox(), isNotEmpty);
      final newer = example(0, 'reply');
      (newer['chat'] as Map)['authorityGeneration'] = '2';
      final next = Peer(reply: (_) => newer);
      await next.reconnect(phone);
      expect(next.calls, [getChat]);
      expect(phone.state, PhoneState.removed);
      expect(temp.listSync(), isEmpty);
    },
  );
}
