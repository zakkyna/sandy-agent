import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/computer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/ports.dart';

import 'chat_test.dart' hide main;

import 'package:sandy/client.dart';

import 'support.dart';

void main() {
  // Use U07: a person removes one request and receives the updated chat.
  test('forget request follows the recorded exchange', () {
    final cases = fixture('clock-exchanges.json')! as List;
    final entry = cases.singleWhere(
      (entry) => entry['request']['operation'] == 'ForgetRequest',
    );
    expect(
      forgetRequest(
        authorityGeneration: '1',
        channelId: 'general',
        messageId: 'msg_1',
      ),
      entry['request'],
    );
    expect(decodeReply(entry['reply']), isA<ChatReply>());
  });

  // Fault U07: the host refuses deletion while Sandy is working.
  test('working refusal stays a conflict', () {
    final reply = decodeReply({
      'status': 'refused',
      'protocol': {'major': 1, 'minor': 0},
      'code': 'conflict',
    });
    expect(reply, isA<RefusedReply>());
    expect((reply as RefusedReply).code, 'conflict');
  });

  // Use U07: deleting removes the row and announces the result.
  testWidgets('deletes one request', (tester) async {
    final folders = <String>[];
    final host = await openForget(tester, ports: Ports(forget: folders.add));
    expect(
      find.descendant(
        of: find.byType(AlertDialog),
        matching: find.text('Please invite guests'),
      ),
      findsOneWidget,
    );
    await tester.tap(find.byKey(const Key('forget-confirm')));
    await tester.pumpAndSettle();
    expect(host.exists, isFalse);
    expect(folders.single, endsWith('/Please invite guests'));
    expect(find.byKey(const Key('forget-m1')), findsNothing);
    expect(find.text('Deleted'), findsOneWidget);
    // An empty list right after it would read like a failure.
    expect(find.textContaining('There are no files'), findsNothing);
  });

  // Use U07: keeping leaves the request in place.
  testWidgets('keeps the request', (tester) async {
    final host = await openForget(tester);
    await tester.tap(find.text('Keep'));
    await tester.pumpAndSettle();
    expect(host.exists, isTrue);
    expect(find.byKey(const Key('forget-m1')), findsOneWidget);
    expect(host.asked.where((r) => r['operation'] == 'ForgetRequest'), isEmpty);
  });

  // Fault U07: a working host refuses and the panel remains open.
  testWidgets('shows working refusal', (tester) async {
    final host = await openForget(tester);
    host.conflict = true;
    await tester.tap(find.byKey(const Key('forget-confirm')));
    await tester.pumpAndSettle();
    expect(
      find.text('Sandy is working. Stop it first, or wait.'),
      findsOneWidget,
    );
    expect(find.text('Delete this request for good?'), findsOneWidget);
    expect(host.exists, isTrue);
  });

  // Use U07: large letters on a narrow screen retain the controls.
  testWidgets('fits large text at 360 pixels', (tester) async {
    await openForget(tester, size: const Size(360, 800), scale: 2);
    expect(tester.takeException(), isNull);
    expect(find.text('Keep'), findsOneWidget);
    expect(find.byKey(const Key('forget-confirm')), findsOneWidget);
  });

  // Use U07: unchanged opened files go; changed files stay.
  test('only unchanged opened files are removed', () async {
    final dir = tempDir();
    final open = opensIn(dir, run: (_) async {});
    await open('request/name', [
      (folder: '', name: 'unchanged.txt', bytes: Uint8List.fromList([1])),
      (folder: '', name: 'changed.txt', bytes: Uint8List.fromList([2])),
    ]);
    final changed = File('${dir.path}/request/name/changed.txt');
    changed.writeAsBytesSync([3]);
    removeCopies(dir, 'request/name');
    expect(
      File('${dir.path}/request/name/unchanged.txt').existsSync(),
      isFalse,
    );
    expect(changed.readAsBytesSync(), [3]);
    expect(File('${dir.path}/.sandy.json').existsSync(), isFalse);
  });

  // Use U07: a file of the deleted request lies ready beside the next one.
  testWidgets('a deleted file leaves the next request', (tester) async {
    final dir = tempDir();
    await openForget(tester, dir: dir, use: true);
    String kept() => [
      for (final file in dir.listSync(recursive: true).whereType<File>())
        file.readAsStringSync(),
    ].join();
    expect(kept(), contains('guests.txt'));
    await tester.tap(find.byKey(const Key('forget-confirm')));
    await tester.pumpAndSettle();
    expect(kept(), isNot(contains('guests.txt')));
  });
}

class ForgetHost extends FakeHost {
  bool exists = true;
  bool conflict = false;
  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    if (request['operation'] == 'Find') {
      asked.add(request);
      return FoundReply(
        exists
            ? [
                FoundHit(
                  'm1',
                  1000,
                  FoundBy.you,
                  null,
                  'Please invite guests',
                  [
                    const FoundFile.given(
                      'item',
                      'guests.txt',
                      '1',
                      digestA,
                      11,
                    ),
                  ],
                ),
              ]
            : [],
        false,
        true,
      );
    }
    if (request['operation'] == 'ForgetRequest') {
      asked.add(request);
      if (conflict) return const RefusedReply('conflict');
      exists = false;
      turns = [];
      return const ChatReply('2');
    }
    return super.exchange(request);
  }
}

Future<ForgetHost> openForget(
  WidgetTester tester, {
  Size size = const Size(800, 800),
  double scale = 1,
  Directory? dir,
  bool use = false,
  Ports ports = const Ports(),
}) async {
  final host = ForgetHost();
  final store = DraftStore(dir ?? tempDir());
  await pumpApp(tester, store, host: host, size: size, ports: ports);
  if (scale != 1) {
    tester.platformDispatcher.textScaleFactorTestValue = scale;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
  }
  host.show(turns: [turn('m1', 'Please invite guests')]);
  await tester.pumpAndSettle();
  if (use) {
    await tester.tap(find.byKey(const Key('find-open')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Use again'));
    await tester.pumpAndSettle();
  }
  await tester.tap(find.byKey(const Key('find-open')));
  await tester.pumpAndSettle();
  await tester.ensureVisible(find.byKey(const Key('forget-m1')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const Key('forget-m1')));
  await tester.pumpAndSettle();
  return host;
}
