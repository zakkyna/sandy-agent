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
    'read general': 'ok',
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
    OverviewReply() => 'ok',
    ControlReply() => 'ok',
    InputReply() => 'ok',
    ResultReply() => 'ok',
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
    final finished = decodeReply(cases[3]['reply']) as ControlReply;
    expect(
      (finished.state, finished.resultId, finished.resultVersion),
      ('finished', 'result', '1'),
    );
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

  test('replies decode, unknown code included', () {
    final cases = (fixture('reply-overview.json')! as List<Object?>)
        .cast<Map<String, Object?>>();
    final reply = cases[0]['reply'];
    final overview = decodeReply(reply) as OverviewReply;
    expect(
      [for (final r in overview.replies) (r.messageId, r.code, r.scripted)],
      [
        ('needs-file', SandyReplyCode.needsFile, true),
        ('weather', SandyReplyCode.cannotDoYet, true),
        ('two-files', SandyReplyCode.oneFileOnly, true),
        ('unclear', SandyReplyCode.fileUnclear, true),
      ],
    );
    expect(overview.replies[1].can, ['list_from_file', 'change_amount']);
    expect(
      (overview.replies[3].name, overview.replies[3].reason),
      ('notes.txt', 'unsupported_format'),
    );
    Map<String, dynamic> changed(String field, Object? value) {
      final copy = jsonDecode(jsonEncode(reply)) as Map<String, dynamic>;
      copy['view']['replies'][0][field] = value;
      return copy;
    }

    final newer = decodeReply(changed('code', 'sent_a_bill')) as OverviewReply;
    expect(newer.replies[0].code, SandyReplyCode.other);
    for (final (field, value) in [
      ('messageId', null),
      ('code', 3),
      ('scripted', 'yes'),
    ]) {
      expect(
        decodeReply(changed(field, value)),
        isA<UpdateNeededReply>(),
        reason: field,
      );
    }
  });

  test('a file without words is answered with its name', () {
    final overview = decodeReply({
      'protocol': {'major': 1, 'minor': 0},
      'status': 'ok',
      'view': {
        'viewRef': 'general',
        'revision': 'r',
        'results': <Object?>[],
        'questions': <Object?>[],
        'work': <Object?>[],
        'replies': [
          {
            'messageId': 'msg_1',
            'code': 'what_to_do',
            'name': 'warung.csv',
            'scripted': true,
          },
        ],
      },
    }) as OverviewReply;
    final reply = overview.replies.single;
    expect((reply.code, reply.name), (SandyReplyCode.whatToDo, 'warung.csv'));
  });

  test('which file and stopped decode', () {
    final cases = (fixture('reply-overview.json')! as List<Object?>)
        .cast<Map<String, Object?>>();
    final reply = cases[1]['reply'];
    final replies = (decodeReply(reply) as OverviewReply).replies;
    expect(
      [for (final r in replies) r.code],
      [SandyReplyCode.whichFile, SandyReplyCode.listStopped],
    );
    expect(
      [
        for (final c in replies.first.choices)
          (c.resultId, c.version, c.title, c.name),
      ],
      [
        ('res_1', '1', 'Cakes', 'cakes.csv'),
        ('res_2', '1', 'Bakery', 'bakery.csv'),
      ],
    );
    expect(replies.last.choices, isEmpty);
    for (final (field, value) in [
      ('resultId', null),
      ('version', 1),
      ('title', null),
      ('name', 3),
    ]) {
      final copy = jsonDecode(jsonEncode(reply)) as Map<String, dynamic>;
      copy['view']['replies'][0]['choices'][0][field] = value;
      expect(decodeReply(copy), isA<UpdateNeededReply>(), reason: field);
    }
  });

  test('questions and work decode, an answer builds', () {
    final cases = (fixture('question-overview.json')! as List<Object?>)
        .cast<Map<String, Object?>>();
    final reply = cases[0]['reply'];
    final overview = decodeReply(reply) as OverviewReply;
    final question = overview.questions.single;
    expect(
      (question.questionId, question.workId, question.messageId),
      ('question', 'work', 'message'),
    );
    expect((question.code, question.named), ('duplicate_name', 'bread'));
    expect(
      [
        for (final c in question.choices)
          (c.choiceId, c.name, c.row, c.amount, c.text),
      ],
      [
        ('row_1', 'bread', 1, 'Rp30.000', 'change bread #1 to 48,000'),
        ('row_2', 'bread', 2, 'Rp45.000', 'change bread #2 to 48,000'),
      ],
    );
    final work = overview.work.single;
    expect(
      (work.workId, work.state, work.revision, work.scopeRef, work.reason),
      ('work', 'waiting', 'revision', 'scope', null),
    );
    expect(
      answerQuestion(
        commandId: 'answer',
        authorityGeneration: '1',
        work: work,
        choice: question.choices[1],
      ),
      cases[1]['request'],
    );
    expect(
      () => answerQuestion(
        commandId: 'answer',
        authorityGeneration: '1',
        work: const WorkItem('work', 'message', 'waiting', 'revision'),
        choice: question.choices[1],
      ),
      throwsArgumentError,
    );

    Map<String, dynamic> copy() =>
        jsonDecode(jsonEncode(reply)) as Map<String, dynamic>;
    final shared = copy();
    shared['view']['questions'].add({'decisionId': 'launch', 'revision': '1'});
    expect((decodeReply(shared) as OverviewReply).questions, hasLength(1));
    final older = copy();
    older['view']['questions'][0]
      ..remove('detail')
      ..['body'] = 'which_one';
    final kept = (decodeReply(older) as OverviewReply).questions.single;
    expect((kept.code, kept.named), ('which_one', ''));
    expect(kept.choices, isEmpty);
    for (final (change, reason) in [
      ((Map<String, dynamic> v) => v['work'][0]['state'] = 'done', 'state'),
      ((Map<String, dynamic> v) => v['work'][0].remove('revision'), 'work'),
      (
        (Map<String, dynamic> v) => v['questions'][0].remove('workId'),
        'question',
      ),
      (
        (Map<String, dynamic> v) =>
            v['questions'][0]['detail']['choices'][0]['change']['text'] = 1,
        'choice',
      ),
    ]) {
      final bad = copy();
      change(bad['view'] as Map<String, dynamic>);
      expect(decodeReply(bad), isA<UpdateNeededReply>(), reason: reason);
    }
  });

  test('cards decode strictly', () {
    final cases = (fixture('card-exchanges.json')! as List<Object?>)
        .cast<Map<String, Object?>>();
    Map<String, Object?> request(int i) =>
        cases[i]['request']! as Map<String, Object?>;
    final id = request(0)['resultId']! as String;
    expect(openResult(resultId: id, version: '2'), request(0));
    expect(
      readArtifact(resultId: id, version: '2', offset: 0, length: 12, page: 1),
      request(2),
    );
    expect(
      readArtifact(resultId: id, version: '2', offset: 0, length: 12),
      Map.of(request(2))..remove('page'),
    );

    final opened = cases[0]['reply']! as Map<String, Object?>;
    final card = (decodeReply(opened) as ResultReply).card;
    expect(
      (card.id, card.version, card.state, card.current),
      (id, '2', CardState.checked, true),
    );
    expect(
      (card.title, card.items, card.sourceName, card.othersMatch),
      ('Bakery', 3, 'bakery.csv', false),
    );
    expect((card.olderVersions.single, card.scripted), ('1', true));
    expect((card.pageWidth! < card.pageHeight!, card.size > 0), (true, true));
    final change = card.changes.single;
    expect(
      (change.name, change.before, change.after, change.at!.length),
      ('brownies', 'Rp30.000', 'Rp35.000', 4),
    );
    final amounts = card.checks.firstWhere((c) => c.name == 'amounts');
    expect(
      (amounts.outcome, amounts.item, amounts.expected, amounts.found),
      (CheckOutcome.pass, 'brownies', 'Rp35.000', 'Rp35.000'),
    );
    expect(card.checks.last.outcome, CheckOutcome.stated);

    final changed = (decodeReply(cases[1]['reply']) as OverviewReply).results;
    expect(
      (changed.single.state, changed.single.title),
      (CardState.changedOutside, 'Bakery'),
    );
    expect((decodeReply(cases[2]['reply']) as ArtifactReply).bytes, [
      137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, //
    ]);
    expect((decodeReply(cases[3]['reply']) as RefusedReply).code, isNotEmpty);

    // What the host sends when it cannot describe a result at all.
    final bare = (decodeReply({
      'protocol': {'major': 1, 'minor': 0},
      'status': 'ok',
      'view': {
        'viewRef': 'general',
        'revision': 'r',
        'questions': <Object?>[],
        'work': <Object?>[],
        'results': [
          {
            'resultId': 'a',
            'version': '1',
            'status': 'unavailable',
            'state': 'changed_outside',
          },
        ],
      },
    }) as OverviewReply).results.single;
    expect((bare.state, bare.workId), (CardState.changedOutside, ''));

    void refused(String why, void Function(Map<String, dynamic>) change) {
      final copy = jsonDecode(jsonEncode(opened)) as Map<String, dynamic>;
      change(copy['result'] as Map<String, dynamic>);
      expect(decodeReply(copy), isA<UpdateNeededReply>(), reason: why);
    }

    refused('no state', (r) => r.remove('state'));
    refused('new state', (r) => r['state'] = 'mostly_checked');
    refused('new outcome', (r) => r['checks'][0]['outcome'] = 'probably');
    refused('no work', (r) => r.remove('outcomeId'));
    refused('items', (r) => r['items'] = '3');
    refused('at outside', (r) => r['changes'][0]['at'][2] = 1.5);
    refused('at short', (r) => r['changes'][0]['at'] = [0.1]);
    refused('older', (r) => r['olderVersions'] = [1]);
    expect(
      decodeReply({
        'protocol': {'major': 1, 'minor': 0},
        'status': 'ok',
        'data': 'not base64!',
      }),
      isA<UpdateNeededReply>(),
    );
  });

  test('a total decodes and a wrong type is refused', () {
    final cases = (fixture('card-exchanges.json')! as List<Object?>)
        .cast<Map<String, Object?>>();
    final reply = cases[4]['reply']! as Map<String, Object?>;
    expect((decodeReply(reply) as ResultReply).card.total, 'Rp715.000');
    final plain = cases[0]['reply'];
    expect((decodeReply(plain) as ResultReply).card.total, isNull);
    final copy = jsonDecode(jsonEncode(reply)) as Map<String, dynamic>;
    copy['result']['total'] = 715000;
    expect(decodeReply(copy), isA<UpdateNeededReply>());

    final unclear = (decodeReply({
      'protocol': {'major': 1, 'minor': 0},
      'status': 'ok',
      'view': {
        'viewRef': 'general',
        'revision': 'r',
        'results': <Object?>[],
        'questions': <Object?>[],
        'work': <Object?>[],
        'replies': [
          {
            'messageId': 'msg_1',
            'code': 'file_unclear',
            'name': 'december.csv',
            'reason': 'total_in_file',
            'stated': 'Rp800.000',
            'sum': 'Rp825.000',
            'scripted': true,
          },
        ],
      },
    }) as OverviewReply).replies.single;
    expect(
      (unclear.reason, unclear.stated, unclear.sum),
      ('total_in_file', 'Rp800.000', 'Rp825.000'),
    );
  });

  test('the table covers every fixture exchange', () {
    expect(expected.keys, exchanges.map((e) => e['name']));
  });

  for (final entry in expected.entries) {
    test('decodes "${entry.key}"', () {
      final reply = decodeReply(named(entry.key)['reply']);
      expect(describe(reply), entry.value);
      expect(reply.operationEnabled, entry.value == 'ok');
    });
  }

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
    final client = FixtureHostClient(exchanges);
    final reply = await client.exchange(
      (named('read general')['request']! as Map).cast(),
    );
    expect(describe(reply), 'ok');
  });

  Map<String, Object?> okReply() =>
      jsonDecode(jsonEncode(named('read general')['reply']))
          as Map<String, Object?>;

  test('an unknown informational field is ignored', () {
    final reply = okReply()..['hint'] = 'new in 1.1';
    (reply['view']! as Map)['badge'] = 3;
    expect(describe(decodeReply(reply)), 'ok');
  });

  test('unknown safety states are refused, never read as success', () {
    for (final reply in [
      okReply()..['status'] = 'probably_ok',
      {...okReply(), 'status': 'refused', 'code': 'new_reason'},
      okReply()..['protocol'] = {'major': 2, 'minor': 0},
      okReply()..remove('view'),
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
