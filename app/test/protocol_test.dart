import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/guest.dart';

import 'support.dart';

void main() {
  String describe(HostReply reply) => switch (reply) {
    ChatReply() => 'ok',
    PhonesReply() => 'ok',
    FoundReply() => 'ok',
    SkillsReply() || ServicesReply() || ProjectsReply() => 'ok',
    BrainReply() => 'ok',
    ControlReply() => 'ok',
    AppliedReply() => 'ok',
    InputReply() => 'ok',
    ArtifactReply() => 'ok',
    SentReply() => 'ok',
    RefusedReply(:final code) => code,
    UpdateNeededReply() => 'update',
    UnreachableReply() => 'unreachable',
  };

  // Owner, U25: the same computer lists and removes a paired phone.
  test('the computer reads all phone command replies', () {
    final cases = (fixture('phone-exchanges.json')! as List).cast<Map>();
    final requests = [
      getPhones,
      controlPhones(authorityGeneration: '1', control: PhoneControl.openCode),
      getPhones,
      controlPhones(
        authorityGeneration: '1',
        control: PhoneControl.confirm,
        askingId: 'ask-1',
      ),
      controlPhones(
        authorityGeneration: '1',
        control: PhoneControl.disconnect,
        phoneId: 'phone-1',
      ),
      controlPhones(
        authorityGeneration: '1',
        control: PhoneControl.decline,
        askingId: 'ask-1',
      ),
      controlPhones(authorityGeneration: '1', control: PhoneControl.closeCode),
    ];
    expect(requests, cases.map((e) => e['request']));
    for (final example in cases) {
      final reply = example['reply'] as Map;
      expect(
        describe(decodeReply(reply)),
        reply['code'] ?? 'ok',
        reason: example['name'] as String,
      );
    }
    PhonesReply view(int at) => decodeReply(cases[at]['reply']) as PhonesReply;
    expect(view(1).code?.expires, 1700000300000);
    expect(view(2).asking?.number, '0061');
    expect(view(3).devices.single.connected, true);
    expect(view(4).gone.single.phoneId, 'phone-1');
  });

  // Misuse, U11: an answer must name exactly the phone on screen.
  test('a malformed or ambiguous phone choice never enables a press', () {
    expect(
      () => controlPhones(
        authorityGeneration: '1',
        control: PhoneControl.confirm,
      ),
      throwsArgumentError,
    );
    expect(
      () => controlPhones(
        authorityGeneration: '1',
        control: PhoneControl.disconnect,
        phoneId: 'phone-1',
        askingId: 'ask-1',
      ),
      throwsArgumentError,
    );
    final cases = (fixture('phone-exchanges.json')! as List).cast<Map>();
    final waiting = cases[2]['reply'] as Map;
    final asking = (waiting['phones'] as Map)['asking'] as Map;
    asking['name'] = 'Phone\n1234';
    expect(decodeReply(waiting), isA<UpdateNeededReply>());
    asking['name'] = 'Phone';
    asking['number'] = '61';
    expect(decodeReply(waiting), isA<UpdateNeededReply>());
    final connected = cases[3]['reply'] as Map;
    (connected['phones'] as Map)['gone'] = [
      {'phoneId': 'phone-1', 'name': 'My phone'},
    ];
    expect(decodeReply(connected), isA<UpdateNeededReply>());
  });

  // Fault: the app and the program must agree on the guest messages.
  test('guest replies are read and the grant is built as the program '
      'expects', () {
    final cases = (fixture('guest-exchanges.json')! as List<Object?>)
        .cast<Map<String, Object?>>();
    final replies = [
      for (final one in cases) decodeReply((one['reply']! as Map).cast()),
    ];
    final [offered, expired, answered] = replies;
    expect((offered as ChatReply).brain.guestOffer, startsWith('kilo-free-'));
    expect((expired as RefusedReply).code, 'expired');
    expect((answered as ChatReply).turns.single.work!.guest, isTrue);
    final sent = (cases[1]['request']! as Map).cast<String, Object?>();
    final frozen = {...sent}..remove('guest');
    final grant = sent['guest']! as Map;
    expect(
      guestSubmission(
        frozen,
        grant['offer']! as String,
        guestText(frozen)!,
      )['guest'],
      grant,
    );
  });

  test('control fixtures decode and build', () {
    final cases = (fixture('control-exchanges.json')! as List<Object?>)
        .cast<Map<String, Object?>>();
    expect(
      controlWork(
        commandId: 'pause',
        authorityGeneration: '1',
        workId: 'work',
        expectedRevision: 'revision',
        control: WorkControl.pause,
      ),
      cases[0]['request'],
    );
    expect((decodeReply(cases[0]['reply']) as ControlReply).state, 'paused');
    expect((decodeReply(cases[1]['reply']) as ControlReply).state, 'pending');
    expect((decodeReply(cases[2]['reply']) as RefusedReply).code, 'conflict');
    expect((decodeReply(cases[3]['reply']) as ControlReply).state, 'finished');
    final bad =
        jsonDecode(jsonEncode(cases[0]['reply'])) as Map<String, dynamic>;
    bad['receipt']['work'][0]['state'] = 'unknown';
    expect(decodeReply(bad), isA<UpdateNeededReply>());
    expect(decodeReply(bad).operationEnabled, false);
  });

  // Use: a person attaches a file to a request.
  test('input fixtures decode and build', () {
    final cases = (fixture('input-exchanges.json')! as List<Object?>)
        .cast<Map<String, Object?>>();
    final first = cases[0]['request']! as Map<String, Object?>;
    expect(
      putInput(
        authorityGeneration: '1',
        itemId: 'expenses',
        version: '1',
        name: 'expenses.csv',
        size: first['size']! as int,
        digest: first['digest']! as String,
        offset: 0,
        data: first['data']! as String,
      ),
      first,
    );
    (int, bool) state(int index) {
      final reply = decodeReply(cases[index]['reply']) as InputReply;
      expect((reply.itemId, reply.version), ('expenses', '1'));
      return (reply.received, reply.available);
    }

    expect(state(0), (24, false));
    expect(state(1), (24, false));
    expect(state(2), (first['size'], true));
    expect(
      [
        for (final refused in cases.skip(3))
          (decodeReply(refused['reply']) as RefusedReply).code,
      ],
      ['conflict', 'invalid_request', 'invalid_request', 'expired'],
    );
    for (final (field, value) in [
      ('received', -1),
      ('received', '24'),
      ('state', 'almost'),
      ('itemId', null),
    ]) {
      final bad =
          jsonDecode(jsonEncode(cases[0]['reply'])) as Map<String, dynamic>;
      bad['input'][field] = value;
      expect(decodeReply(bad), isA<UpdateNeededReply>(), reason: field);
    }
  });

  final chats = (fixture('chat-exchanges.json')! as List<Object?>)
      .cast<Map<String, Object?>>();
  Map<String, Object?> chat(String name) =>
      chats.firstWhere((e) => e['name'] == name);

  // Use: a person stops an answer and can still read what was there.
  test('a stopped job brings the words that were shown', () {
    final reply = decodeReply(
      chat('a stopped job keeps the words that were shown')['reply']!,
    ) as ChatReply;
    final turn = reply.turns.single;
    expect(turn.work!.writing, '1. Fix the leaking tap first.');
    expect(turn.reply, isNull);
  });

  // Use: a person connects an AI, cancels, signs out and opens a result.
  test('the app builds the chat requests of the contract', () {
    expect(getChat, chat('a new chat without a brain')['request']);
    for (final (name, control) in [
      ('start the sign-in', BrainControl.signIn),
      ('cancel the sign-in', BrainControl.cancel),
      ('sign out', BrainControl.signOut),
    ]) {
      expect(
        controlBrain(control, authorityGeneration: '1'),
        chat(name)['request'],
      );
    }
    expect(
      readFile(fileId: 'file_2', offset: 0, length: 32768),
      chat('part of a file')['request'],
    );
    expect(
      readFile(fileId: 'file_1', page: 1, offset: 0, length: 32768),
      chat('part of the picture of its first page')['request'],
    );
  });

  // Use: a person reads the answers, the work and the trouble Sandy shows.
  test('every chat reply of the contract is read', () {
    for (final exchange in chats) {
      final reply = decodeReply(exchange['reply']);
      if (reply is ChatReply) expect(reply.authorityGeneration, '1');
      final refused = (exchange['reply']! as Map)['status'] == 'refused';
      expect(
        describe(reply),
        refused ? 'unavailable' : 'ok',
        reason: '${exchange['name']}',
      );
    }
    final long = decodeReply(
      chat(
        'an answer with two files, a correction at work and a message '
        'that waits',
      )['reply'],
    ) as ChatReply;
    final [first, second, third] = long.turns;
    expect(first.reply!.files.first.pages, 1);
    expect(first.reply!.files.last.pages, isNull);
    expect(first.reply!.did.map((d) => d.kind), [
      ToolKind.read,
      ToolKind.write,
      ToolKind.run,
    ]);
    expect((second.work!.state, second.work!.doing), ('running', null));
    expect(third.work!.state, 'pending');
    final limit =
        decodeReply(chat('the limit is reached')['reply']) as ChatReply;
    expect(limit.turns.single.work!.trouble, Trouble.limit);
    expect(limit.turns.single.work!.until, isNotNull);
  });

  // Fault: an app older than the program it talks to.
  test(
    'a state, a tool or a trouble this app does not know is not guessed',
    () {
      final reply = chat('reading a file')['reply']!;
      Object? changed(void Function(Map<String, dynamic> work) change) {
        final copy = jsonDecode(jsonEncode(reply)) as Map<String, dynamic>;
        change(copy['chat']['turns'][0]['work'] as Map<String, dynamic>);
        return copy;
      }

      for (final change in <void Function(Map<String, dynamic>)>[
        (work) => work['state'] = 'needs_money',
        // A question that cannot be worded in full gets no yes and no.
        (work) => work['state'] = 'needs_permission',
        (work) => work
          ..['state'] = 'needs_permission'
          ..['questions'] = [
            {'questionId': 'q', 'kind': 'send', 'why': 'first'},
          ],
        (work) => work['doing'] = {'kind': 'send'},
        (work) => work['steps'] = [
          {'kind': 'send', 'millis': 900},
        ],
        (work) => work['trouble'] = {'code': 'moon'},
      ]) {
        expect(decodeReply(changed(change)), isA<UpdateNeededReply>());
      }
      expect(
        decodeReply({
          'protocol': {'major': 1, 'minor': 0},
          'status': 'ok',
          'data': 'not base64!',
        }),
        isA<UpdateNeededReply>(),
      );
    },
  );

  // Use: a person watches a job of several steps and reads along.
  test('the steps, the start and the words so far are read', () {
    final reply = jsonDecode(
      jsonEncode(chat('reading a file')['reply']),
    ) as Map<String, dynamic>;
    WorkItem work() => (decodeReply(reply) as ChatReply).turns.first.work!;
    // A program that knows none of them.
    expect((work().began, work().writing), (null, null));
    expect(work().steps, isEmpty);

    (reply['chat']['turns'][0]['work'] as Map<String, dynamic>).addAll({
      'began': 1766700000000,
      'steps': [
        {'kind': 'read', 'count': 3, 'millis': 1200},
        {'kind': 'write', 'file': 'jadwal.pdf', 'millis': 9000},
        {
          'kind': 'internet',
          'site': 'bmkg.go.id',
          'millis': 400,
          'failed': true,
        },
      ],
      'writing': 'Jadwal ronda sudah',
    });
    expect(work().began!.millisecondsSinceEpoch, 1766700000000);
    expect(work().writing, 'Jadwal ronda sudah');
    final [read, wrote, looked] = work().steps;
    expect((read.what!.kind, read.what!.count), (ToolKind.read, 3));
    expect(
      (read.took, read.failed),
      (const Duration(milliseconds: 1200), false),
    );
    expect(wrote.what!.file, 'jadwal.pdf');
    expect((looked.what!.site, looked.failed), ('bmkg.go.id', true));
  });

  final web = (fixture('web-exchanges.json')! as List<Object?>)
      .cast<Map<String, Object?>>();
  Map<String, Object?> exchange(String name) =>
      web.firstWhere((e) => e['name'] == name);

  // Use: a person is asked before words leave, and sees afterwards where they
  // went.
  test('every internet reply of the contract is read', () {
    for (final entry in web) {
      final reply = entry['reply']! as Map;
      expect(
        describe(decodeReply(reply)),
        reply['code'] ?? 'ok',
        reason: '${entry['name']}',
      );
    }
    ChatReply chat(String name) =>
        decodeReply(exchange(name)['reply']) as ChatReply;
    final first = chat('the first search asks');
    expect(first.search!.state, SearchState.ask);
    final search = first.turns.single.work!.questions.single as SearchQuestion;
    expect(
      (search.why, search.words, search.readers.join(',')),
      (Why.first, 'kurs dolar hari ini', 'Parallel,Exa'),
    );
    final [composed, file, unreadable] = chat(
      'three addresses at once, one of them unreadable',
    ).turns.single.work!.questions.cast<AddressQuestion>();
    expect(composed.carries, ['rate', 'from = USD', 'to = IDR']);
    expect((file.why, file.file), (Why.file, 'surat.pdf'));
    expect((composed.unreadable, unreadable.unreadable), (false, true));
    final [alone] = chat('an address nobody can read, in a chat without a file')
        .turns
        .single
        .work!
        .questions
        .cast<AddressQuestion>();
    expect(
      (composed.files, alone.files, alone.unreadable),
      (true, false, true),
    );
    final sources = chat('an answer with its sources').turns.single.reply!.web!;
    expect(sources.sources.map((s) => s.opened), [true, false]);
    expect(sources.declined, ['kurs.example.com']);
    final failed = chat('a failed search').turns.single.reply!.web!;
    expect(failed.searches.single.failed, isTrue);
    expect(failed.searches.single.companies, ['Parallel', 'Exa']);
    final reading = chat('reading a page').turns.single.work!;
    expect(reading.since!.millisecondsSinceEpoch, 1766700000000);
    final doing = reading.doing!;
    expect((doing.kind, doing.site), (ToolKind.internet, 'www.bank.example'));
  });

  // Use: a person answers a question, or turns search off.
  test('the app builds the internet requests of the contract', () {
    expect(
      answerQuestion(
        commandId: 'yes',
        authorityGeneration: '1',
        questionId: 'qst_1',
        expectedRevision: '1',
        yes: true,
      ),
      exchange('yes, and nothing else is asked')['request'],
    );
    for (final (name, allow) in [
      ('turn search off', false),
      ('turn search on', true),
    ]) {
      expect(
        controlSearch(authorityGeneration: '1', allow: allow),
        exchange(name)['request'],
      );
    }
    expect(
      decodeReply(exchange('no, while other questions are open')['reply']),
      isA<ControlReply>(),
    );
  });

  test('every refusal the host can send is read as a refusal', () {
    for (final code in [
      'invalid_request',
      'unsupported_operation',
      'upgrade_required',
      'unavailable',
      'conflict',
      'expired',
      'storage_unavailable',
    ]) {
      final reply = decodeReply({
        'protocol': {'major': 1, 'minor': 0},
        'status': 'refused',
        'code': code,
      });
      expect(describe(reply), code, reason: 'not a request to update the app');
    }
  });

  test('fixture client answers a fixture request', () async {
    final client = FixtureHostClient(chats);
    final reply = await client.exchange(getChat);
    expect(describe(reply), 'ok');
  });

  Map<String, Object?> okReply() =>
      jsonDecode(jsonEncode(chat('a new chat without a brain')['reply']))
          as Map<String, Object?>;

  test('an unknown informational field is ignored', () {
    final reply = okReply()..['hint'] = 'new in 1.1';
    (reply['chat']! as Map)['badge'] = 3;
    expect(describe(decodeReply(reply)), 'ok');
  });

  test('unknown safety states are refused, never read as success', () {
    for (final reply in [
      okReply()..['status'] = 'probably_ok',
      {...okReply(), 'status': 'refused', 'code': 'new_reason'},
      okReply()..['protocol'] = {'major': 2, 'minor': 0},
      okReply()..remove('chat'),
      <Object?>[],
      null,
    ]) {
      final decoded = decodeReply(reply);
      expect(describe(decoded), 'update', reason: '$reply');
      expect(decoded.operationEnabled, isFalse);
    }
  });

  testWidgets(
    'an incompatible write asks for an update and keeps the request',
    (tester) async {
      final dir = tempDir();
      await pumpApp(
        tester,
        DraftStore(dir),
        onSend: (frozen) async => decodeReply({
          'protocol': {'major': 1, 'minor': 0},
          'status': 'refused',
          'code': 'upgrade_required',
        }),
      );
      await tester.enterText(
        find.byKey(const Key('composer')),
        'Fix the price',
      );
      await tester.pump();
      await tester.tap(find.byKey(const Key('send')));
      await tester.pumpAndSettle();
      expect(find.textContaining('Update Sandy'), findsOneWidget);
      expect(
        find.text('Not sent. Sandy needs an update first'),
        findsOneWidget,
      );
      final state = await restart(tester, dir);
      expect(state.composer.text, isEmpty);
      expect(find.text('Fix the price'), findsOneWidget);
    },
  );
}
