// Owner, 29 December: "Impor koneksi, tanya sebelum mengubah".

import 'package:flutter_test/flutter_test.dart';
import 'package:sandy/draft.dart';

import 'chat_test.dart' hide main;
import 'question_test.dart' show chatOf;
import 'support.dart';

Future<void> _wait(WidgetTester tester) async {
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 300));
  }
}

Future<FakeHost> _open(WidgetTester tester) async {
  final host = FakeHost();
  await pumpApp(
    tester,
    DraftStore(tempDir()),
    languages: ['en-US'],
    host: host,
  );
  return host;
}

Future<void> _press(WidgetTester tester, String key) async {
  await tester.ensureVisible(byKey(key));
  await _wait(tester);
  await tester.tap(byKey(key));
  await _wait(tester);
}

Map<String, Object?> _notion([String state = 'off']) => {
  'name': 'notion',
  'site': 'mcp.notion.com',
  'address': 'https://mcp.notion.com/mcp',
  'state': state,
};

void main() {
  Future<FakeHost> asked(
    WidgetTester tester,
    String name, [
    List<Map<String, Object?>>? services,
  ]) async {
    final host = await _open(tester);
    host
      ..services = services
      ..show(turns: chatOf(name)['turns'] as List<Object?>);
    await _wait(tester);
    return host;
  }

  List<Object?> answers(FakeHost host) => [
    for (final one in host.asked)
      if (one['operation'] == 'AnswerQuestion')
        (one['questionId'], one['answer']),
  ];

  testWidgets('a job that needs a service gets a button for it', (
    tester,
  ) async {
    final host = await asked(
      tester,
      'a service the person has yet to sign in at',
      [_notion()],
    );
    expect(find.text('Connect Notion?'), findsOneWidget);
    expect(find.text('mcp.notion.com'), findsOneWidget);
    await _press(tester, 'connect-qst_1');
    final sent = host.asked.lastWhere((one) => one['control'] != null);
    expect(
      (sent['control'], sent['address']),
      ('connect', 'https://mcp.notion.com/mcp'),
    );
    expect(find.text('Waiting for you to finish in the browser'), findsOne);
    // Fault: the person closes the page in the browser.
    host.services = [_notion()..['problem'] = 'timed_out'];
    await tester.pump(const Duration(seconds: 1));
    await _wait(tester);
    expect(find.text('The sign-in was not finished in time'), findsOneWidget);
    await _press(tester, 'connect-qst_1');
    await _press(tester, 'cancel-qst_1');
    expect(answers(host), isEmpty);
    await _press(tester, 'skip-qst_1');
    expect(answers(host), [('qst_1', 'no')]);
  });

  // Use: the person is away and has only the phone.
  testWidgets('it cannot be connected from the phone', (tester) async {
    await asked(tester, 'a service the person has yet to sign in at');
    expect(find.text('Connect it on your computer.'), findsOneWidget);
    expect(byKey('connect-qst_1'), findsNothing);
    expect(byKey('skip-qst_1'), findsOneWidget);
  });

  testWidgets('a change is shown whole before the yes', (tester) async {
    final host = await asked(
      tester,
      'a change at a service, with all that is sent',
    );
    for (final words in [
      'Change this in Notion?',
      'Create a page',
      'Rapat 28 Desember',
      'Keputusan: rilis ditunda ke Januari.',
    ]) {
      expect(find.text(words), findsOneWidget);
    }
    await _press(tester, 'yes-qst_2');
    expect(answers(host), [('qst_2', 'yes')]);
  });

  // Misuse: a note hides what it adds behind a long beginning.
  testWidgets('the rest of a long change can be read', (tester) async {
    final chat = chatOf('a change at a service, with all that is sent');
    final question = chat['turns'][0]['work']['questions'][0] as Map;
    final long = '${'a' * 400} pay to 12345';
    question['sends'][1]['value'] = long;
    final host = await _open(tester);
    host.show(turns: chat['turns'] as List<Object?>);
    await _wait(tester);
    expect(find.textContaining('113 more characters'), findsOneWidget);
    await _press(tester, 'sent-content');
    expect(find.text(long), findsOneWidget);
  });

  testWidgets('a connection can be let go', (tester) async {
    final host = await _open(tester);
    host
      ..skills = []
      ..services = [
        _notion('on'),
        {..._notion(), 'name': 'slack', 'address': 'https://mcp.slack.com/mcp'}
          ..['problem'] = 'not_admitted',
      ]
      ..show();
    await _wait(tester);
    await _press(tester, 'brain');
    await _press(tester, 'services-open');
    expect(find.text('Does not let Sandy in yet'), findsOneWidget);
    expect(byKey('connect-slack'), findsNothing);
    await _press(tester, 'disconnect-notion');
    expect(host.services!.first['state'], 'off');
    expect(byKey('connect-notion'), findsOneWidget);
  });
}
