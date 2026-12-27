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

  // Use U07: the person learns that what they kept from it goes too. One that is
  // only proposed is no loss.
  testWidgets('says that a kept way goes', (tester) async {
    for (final (from, kept) in [('m1', true), ('m1', false), ('m2', true)]) {
      final way = {
        'wayId': 'way_1',
        'messageId': from,
        'name': 'Letter',
        'when': 'Letters',
        'how': 'Short.',
        'kept': kept,
        'revision': 'r1',
      };
      await openForget(tester, ways: [way]);
      expect(
        find.textContaining('way you kept'),
        from == 'm1' && kept ? findsOneWidget : findsNothing,
      );
      await tester.pumpWidget(const SizedBox());
    }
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

  // Fault U07 and U28: a one-off schedule may already be off with its job waiting.
  testWidgets('explains that waiting work goes with a schedule', (
    tester,
  ) async {
    await openForget(tester, scheduled: true, size: const Size(360, 800));
    expect(find.textContaining('unfinished'), findsOneWidget);
  });

  // Fault U07 and U28: the schedule is gone but its run still waits.
  testWidgets('warns of a waiting run whose schedule is gone', (tester) async {
    final host = await openForget(tester, runs: [run('r1', 'm1', 'pending')]);
    expect(find.textContaining('unfinished'), findsOneWidget);
    await tester.tap(find.byKey(const Key('forget-confirm')));
    await tester.pumpAndSettle();
    // The search is asked again, so the run's own row does not linger.
    expect(host.asked.where((r) => r['operation'] == 'Find').length, 2);
  });

  // Fault U07: a finished run, or a run of another request, needs no warning.
  testWidgets('no warning for a finished or unrelated run', (tester) async {
    await openForget(
      tester,
      runs: [run('r1', 'm1', 'finished'), run('r2', 'm9', 'running')],
    );
    expect(find.textContaining('unfinished'), findsNothing);
  });

  // Fault U07: a program that names no origin gives no warning.
  testWidgets('no warning for an older clock without origin', (tester) async {
    await openForget(tester, runs: [run('r1', null, 'pending')]);
    expect(find.textContaining('unfinished'), findsNothing);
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
    await openForget(
      tester,
      size: const Size(360, 800),
      scale: 2,
      scheduled: true,
    );
    final warning = find.textContaining('unfinished');
    await tester.ensureVisible(warning);
    await tester.pumpAndSettle();
    expect(warning.hitTestable(), findsOneWidget);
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
    final noted = File('${dir.path}/.sandy.json');
    expect(noted.existsSync(), isFalse);
    // Fault U07: a crash cut the note off, and no file could be opened any more.
    noted.writeAsStringSync('{"request');
    await open('request/name', [
      (folder: '', name: 'next.txt', bytes: Uint8List.fromList([4])),
    ]);
    expect(File('${dir.path}/request/name/next.txt').existsSync(), isTrue);
  });

  // Use U07: a file of the deleted request lies ready beside the next one.
  testWidgets('a deleted file leaves the next request', (tester) async {
    final dir = tempDir();
    final host = await openForget(tester, dir: dir, use: true);
    host.others = [invited('m2')];
    String kept() => [
      for (final file in dir.listSync(recursive: true).whereType<File>())
        file.readAsStringSync(),
    ].join();
    expect(kept(), contains('guests.txt'));
    await tester.tap(find.byKey(const Key('forget-confirm')));
    await tester.pumpAndSettle();
    expect(kept(), isNot(contains('guests.txt')));
    // Fault U07: a request that stays holds the same file, which was taken back
    // the moment it was used again.
    await tester.tap(find.text('Use again'));
    await tester.pumpAndSettle();
    expect(kept(), contains('guests.txt'));
    expect(kept(), isNot(contains('unavailable')));
  });
}

/// A run the clock sent, with the request it began from when that is known.
Map<String, Object?> run(String id, String? origin, String state) => {
  ...turn(id, 'Invite guests', work: work(state)),
  'clock': {'planned': '2026-12-26T07:00:00Z', 'origin': ?origin},
};

/// A request that gave guests.txt.
FoundHit invited(String id) => FoundHit(
  id,
  1000,
  FoundBy.you,
  null,
  'Please invite guests',
  const [FoundFile.given('item', 'guests.txt', '1', digestA, 11)],
);

class ForgetHost extends FakeHost {
  bool exists = true;
  bool conflict = false;

  /// What is found besides.
  List<FoundHit> others = [];
  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    if (request['operation'] == 'Find') {
      asked.add(request);
      return FoundReply([if (exists) invited('m1'), ...others], false, true);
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
  bool scheduled = false,
  List<Object?> runs = const [],
  Ports ports = const Ports(),
  List<Object?> ways = const [],
}) async {
  final host = ForgetHost();
  final store = DraftStore(dir ?? tempDir());
  await pumpApp(tester, store, host: host, size: size, ports: ports);
  if (scale != 1) {
    tester.platformDispatcher.textScaleFactorTestValue = scale;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
  }
  host.ways = ways;
  if (scheduled) {
    host.schedules.add({
      'scheduleId': 'sch_1',
      'messageId': 'm1',
      'text': 'Invite guests',
      'at': '07:00',
      'days': '2026-12-26',
      'on': false,
    });
  }
  host.show(turns: [turn('m1', 'Please invite guests'), ...runs]);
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
