/// Several requests of the one chat go on side by side: what each does, which
/// one needs the person, and how to stop or reach one.
library;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/general.dart';
import 'package:sandy/progress.dart';

import 'chat_test.dart' hide main;
import 'support.dart';
import 'view_test.dart' show asking;

const trip = 'Plan three days in Yogyakarta for my parents';
const letter = 'Write a letter asking the landlord to fix the roof';
const prices = 'Compare prices of washing machines under 4 million';

Map<String, Object?> job(
  String id,
  String state, {
  Map<String, Object?>? doing,
  String? waitsFor,
}) => {
  ...work(state, doing: doing),
  'workId': id,
  'waitsFor': ?waitsFor,
  if (state == 'running')
    'began': DateTime.now().millisecondsSinceEpoch - 42000,
};

List<Object?> three({
  Map<String, Object?>? first,
  Map<String, Object?>? second,
  Map<String, Object?>? third,
}) => [
  turn(
    'm1',
    trip,
    work:
        first ??
        job('w1', 'running', doing: {'kind': 'internet', 'words': 'trains'}),
  ),
  turn('m2', letter, work: second ?? job('w2', 'running')),
  turn(
    'm3',
    prices,
    work:
        third ??
        job('w3', 'running', doing: {'kind': 'write', 'file': 'Prices.xlsx'}),
  ),
];

final list = byKey('task-list');
Finder inList(String words) =>
    find.descendant(of: list, matching: find.text(words));

/// Also above the view: the chat stands at the newest message.
Finder inChat(String words) => find.descendant(
  of: byKey('extras-chat'),
  matching: find.text(words, skipOffstage: false),
  skipOffstage: false,
);
Finder stopInChat(String id) => find.descendant(
  of: find.byKey(Key('task-line-$id'), skipOffstage: false),
  matching: find.byKey(const Key('stop'), skipOffstage: false),
  skipOffstage: false,
);

void main() {
  late FakeHost host;
  setUp(() => host = FakeHost());

  Future<GeneralScreenState> open(
    WidgetTester tester,
    List<Object?> turns, {
    Size size = const Size(1280, 800),
    double scale = 1,
  }) async {
    host.turns = turns;
    tester.platformDispatcher.textScaleFactorTestValue = scale;
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      size: size,
      host: host,
    );
    host.show();
    await tester.pumpAndSettle();
    return state;
  }

  Future<void> stops(WidgetTester tester, Finder button, String id) async {
    await tester.ensureVisible(button);
    await tester.pump();
    final before = host.controls.length;
    await tester.tap(button);
    await tester.pump();
    expect(host.controls, hasLength(before + 1));
    expect(host.asked.last['control'], 'stop');
    expect(host.asked.last['workId'], id);
  }

  // Owner, 28 December 2026: three requests one after the other, all seen to be
  // worked on, each with its own stop.
  testWidgets('three run at once, each with its own stop', (tester) async {
    await open(tester, three());
    for (final words in const [
      'Searching for trains',
      'Sandy is thinking',
      'Making Prices.xlsx',
    ]) {
      expect(inList(words), findsOneWidget, reason: words);
      expect(inChat(words), findsOneWidget, reason: words);
    }
    expect(inList('Working on it'), findsNWidgets(3));
    // A slow computer may see the next second.
    expect(
      find.descendant(
        of: byKey('task-list'),
        matching: find.textContaining(RegExp(r'^4\d seconds$')),
      ),
      findsNWidgets(3),
    );
    for (final (i, name) in const [trip, letter, prices].indexed) {
      expect(inList(name), findsOneWidget);
      final id = 'w${i + 1}';
      await stops(tester, stopInChat(id), id);
      await stops(tester, byKey('task-stop-$id'), id);
    }
    // No line above the box stands for one of them alone.
    expect(find.byType(WorkingLine, skipOffstage: false), findsNWidgets(3));
    expect(byKey('tasks-line'), findsNothing);
    await tester.enterText(byKey('composer'), 'And a fourth');
    expect(find.text('And a fourth'), findsOneWidget);
  });

  // Use: a person asks for one thing and waits. Nothing is added to the screen.
  testWidgets('one request alone is shown as before', (tester) async {
    for (final size in const [Size(1280, 800), Size(390, 844)]) {
      await open(tester, [
        turn('m1', trip, work: job('w1', 'running')),
      ], size: size);
      expect(list, findsNothing);
      expect(byKey('tasks-line'), findsNothing);
      expect(find.byType(WorkingLine), findsOneWidget);
      expect(byKey('task-line-w1'), findsNothing);
      await stops(tester, byKey('stop'), 'w1');
    }
  });

  // Owner, 28 December 2026: one request needs the result of an earlier one.
  testWidgets('one that waits names the other', (tester) async {
    await open(tester, three(third: job('w3', 'pending', waitsFor: 'w2')));
    const waits = 'Waiting for “Write a letter asking the landlord to…”';
    expect(inList(waits), findsOneWidget);
    expect(inChat(waits), findsOneWidget);
    await stops(tester, byKey('task-stop-w3'), 'w3');
  });

  // Fault: the program that runs is older than the app and never says what a
  // request waits for.
  testWidgets('a reply that does not say what is waited for still reads', (
    tester,
  ) async {
    await open(tester, three(third: job('w3', 'pending')));
    expect(inList('Waiting for its turn'), findsOneWidget);
    host.show(
      turns: [
        ...three(),
        turn('m4', 'Read this bill', work: job('w4', 'pending')),
        turn('m5', 'And this one'),
      ],
    );
    await tester.pumpAndSettle();
    expect(inList('Waiting for a free place'), findsOneWidget);
    // Without a word on its work there is nothing to stop yet.
    expect(inList('Waiting for its turn'), findsOneWidget);
    expect(find.text('Stop', findRichText: true), findsWidgets);
    expect(tester.takeException(), isNull);
  });

  // Owner, 28 December 2026: the person sees which one needs them.
  testWidgets('the one with a question comes first', (tester) async {
    await open(
      tester,
      three(third: {...asking('the first search asks'), 'workId': 'w3'}),
    );
    double top(String name) => tester.getTopLeft(inList(name)).dy;
    expect(top(prices), lessThan(top(trip)));
    expect(top(trip), lessThan(top(letter)));
    expect(inList('Waiting for your answer'), findsOneWidget);

    await open(
      tester,
      three(third: {...asking('the first search asks'), 'workId': 'w3'}),
      size: const Size(390, 844),
    );
    expect(list, findsNothing);
    expect(find.text('3 tasks, 1 needs you'), findsOneWidget);
    await tester.tap(byKey('tasks-line'));
    await tester.pumpAndSettle();
    expect(top(prices), lessThan(top(trip)));
  });

  // Owner, 28 December 2026: on a phone one line opens the list, and a row
  // leads to its message.
  testWidgets('a row leads to its message', (tester) async {
    await open(tester, [
      ...three(),
      for (var i = 0; i < 12; i++)
        turn(
          'o$i',
          'Older request $i',
          work: job('o$i', 'finished'),
          reply: answer('Done.\n\nAll of it.'),
        ),
    ], size: const Size(390, 844));
    expect(find.text('3 tasks in progress'), findsOneWidget);
    expect(inChat(letter).hitTestable(), findsNothing);
    await tester.tap(byKey('tasks-line'));
    await tester.pumpAndSettle();
    await tester.tap(byKey('task-m2'));
    await tester.pumpAndSettle();
    expect(list, findsNothing);
    expect(inChat(letter).hitTestable(), findsOneWidget);
    expect(
      tester.getTopLeft(inChat(letter)).dy,
      lessThan(tester.getCenter(byKey('extras-chat')).dy),
    );
  });

  // Use: several requests, and what each came to is looked up afterwards. The
  // next request on its own starts calm again.
  testWidgets('what ended stays listed until the next request', (tester) async {
    await open(tester, three());
    host.show(
      turns: three(first: job('w1', 'finished'), second: job('w2', 'stopped')),
    );
    await tester.pumpAndSettle();
    expect(inList('Done'), findsOneWidget);
    expect(inList('You stopped this'), findsOneWidget);
    expect(inList('Working on it'), findsOneWidget);
    expect(byKey('task-stop-w1'), findsNothing);
    expect(byKey('task-stop-w3'), findsOneWidget);
    // The one that is left keeps its stop where it was.
    expect(byKey('task-line-w3'), findsOneWidget);
    expect(find.byType(WorkingLine, skipOffstage: false), findsOneWidget);

    host.show(
      turns: three(
        first: job('w1', 'finished'),
        second: job('w2', 'stopped'),
        third: job('w3', 'finished'),
      ),
    );
    await tester.pumpAndSettle();
    expect(list, findsOneWidget);
    await say(tester, 'One more thing');
    // A message on its way never stands still.
    await tester.pump(const Duration(seconds: 1));
    expect(host.asked.last['operation'], 'SubmitMessage');
    expect(list, findsNothing);
  });

  // Fault: the program that does the work is moved or removed.
  testWidgets('without a helper nothing is listed as going on', (tester) async {
    await open(tester, three(), size: const Size(390, 844));
    await tester.tap(byKey('tasks-line'));
    await tester.pumpAndSettle();
    host.news.add(const UnreachableReply(NoHelper.moved));
    await tester.pumpAndSettle();
    expect(inList('Making Prices.xlsx'), findsNothing);
    expect(byKey('task-stop-w3'), findsNothing);
    await tester.tapAt(const Offset(10, 10));
    await tester.pumpAndSettle();
    expect(byKey('tasks-line'), findsNothing);
    expect(byKey('task-line-w3'), findsNothing);
  });

  // Use: a person who reads with large letters. The chat keeps its width.
  testWidgets('with large text the list leaves the chat its width', (
    tester,
  ) async {
    await open(tester, three(), size: const Size(1100, 800), scale: 2);
    expect(list, findsNothing);
    expect(byKey('tasks-line'), findsOneWidget);
    await tester.tap(byKey('tasks-line'));
    await tester.pumpAndSettle();
    expect(list, findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  // Use: a person who does not see the screen tells the stops apart.
  testWidgets('each stop says which task it stops', (tester) async {
    final semantics = tester.ensureSemantics();
    await open(tester, three());
    // Once in the chat, under the newest message, and once in the list.
    expect(find.bySemanticsLabel('Stop: $prices'), findsNWidgets(2));
    expect(find.bySemanticsLabel('Stop: $trip'), findsAtLeast(1));
    semantics.dispose();
  });

  // Use: the language is changed while requests go on.
  testWidgets('switching the language keeps everything', (tester) async {
    final state = await open(
      tester,
      three(third: job('w3', 'pending', waitsFor: 'w2')),
    );
    await tester.enterText(byKey('composer'), 'Tambah satu lagi');
    await chooseLanguage(tester, 'id');
    expect(inList('Tugas'), findsOneWidget);
    expect(inList('Sedang dikerjakan'), findsNWidgets(2));
    expect(inList('Mencari trains'), findsOneWidget);
    expect(
      inList('Menunggu “Write a letter asking the landlord to…” selesai'),
      findsOneWidget,
    );
    for (final name in const [trip, letter, prices]) {
      expect(inList(name), findsOneWidget);
    }
    expect(state.composer.text, 'Tambah satu lagi');
    await stops(tester, byKey('task-stop-w2'), 'w2');
  });
}
