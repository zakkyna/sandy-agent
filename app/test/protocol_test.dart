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
    RefusedReply(:final code) => code,
    UpdateNeededReply() => 'update',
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
    final reply = cases.single['reply'];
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

  testWidgets('an incompatible write asks for an update and keeps the draft', (
    tester,
  ) async {
    final dir = tempDir();
    await pumpApp(
      tester,
      DraftStore(dir),
      onSend: (frozen) async =>
          decodeReply(named('incompatible write')['reply']),
    );
    await tester.enterText(find.byKey(const Key('composer')), 'Fix the price');
    await tester.pump();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    expect(find.textContaining('Update Sandy'), findsOneWidget);
    final state = await restart(tester, dir);
    expect(state.composer.text, 'Fix the price');
  });
}
