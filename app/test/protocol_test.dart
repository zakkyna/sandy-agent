import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';

import 'support.dart';

void main() {
  final exchanges = (fixture('exchanges-1.0.json')! as List<Object?>)
      .cast<Map<String, Object?>>();
  Map<String, Object?> named(String name) =>
      exchanges.firstWhere((e) => e['name'] == name);

  const expected = {
    'actor claimed': 'invalid_request',
    'role claimed': 'invalid_request',
    'incompatible write': 'upgrade_required',
    'unknown operation': 'unsupported_operation',
    'unavailable view': 'unavailable',
    'missing viewRef': 'invalid_request',
    'array instead of object': 'invalid_request',
    'malformed JSON': 'invalid_request',
    'duplicate key': 'invalid_request',
    'submit missing parts': 'invalid_request',
    'submit extra actor': 'invalid_request',
    'receipt missing commandId': 'invalid_request',
    'receipt extra actor': 'invalid_request',
    'control unknown word': 'invalid_request',
    'control extra actor': 'invalid_request',
    'control hidden work': 'unavailable',
  };

  String describe(HostReply reply) => switch (reply) {
    ChatReply() => 'ok',
    BrainReply() => 'ok',
    ControlReply() => 'ok',
    InputReply() => 'ok',
    ArtifactReply() => 'ok',
    SentReply() => 'ok',
    RefusedReply(:final code) => code,
    UpdateNeededReply() => 'update',
    UnreachableReply() => 'unreachable',
  };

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

  test('every chat reply of the contract is read', () {
    for (final exchange in chats) {
      final reply = decodeReply(exchange['reply']);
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
    expect(first.reply!.did.map((d) => d.kind), ToolKind.values);
    expect((second.work!.state, second.work!.doing), ('running', null));
    expect((third.queued, third.work), (true, null));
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
        (work) => work['state'] = 'needs_permission',
        (work) => work['doing'] = {'kind': 'send'},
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

  test('the table covers every refusal fixture', () {
    // What answers with a view belongs to the operation that is going.
    for (final exchange in exchanges) {
      if ((exchange['reply'] as Map?)?.containsKey('view') ?? false) continue;
      final name = exchange['name']! as String;
      final reply = decodeReply(exchange['reply']);
      expect(describe(reply), expected[name], reason: name);
      expect(reply.operationEnabled, expected[name] == 'ok', reason: name);
    }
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
        onSend: (frozen) async =>
            decodeReply(named('incompatible write')['reply']),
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
