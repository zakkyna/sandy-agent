/// Where the talk stands for somebody who sends, waits, reads and comes back.
/// What Sandy does and says is added at the end, so nothing above it may move,
/// at any size, wherever the person reads.
library;

import 'dart:async';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/composer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/general.dart';
import 'package:sandy/markdown.dart' show TextActions;
import 'package:sandy/ports.dart';
import 'package:sandy/progress.dart';

import 'chat_test.dart' hide main;
import 'support.dart';

const sizes = [Size(900, 640), Size(1280, 800), Size(390, 844)];

const steps = [
  {'kind': 'read', 'count': 3, 'millis': 1200},
  {'kind': 'write', 'file': 'Rota.pdf', 'millis': 9100},
  {'kind': 'run', 'millis': 61000, 'failed': true},
];

/// Words of [name] in [count] paragraphs, each of which is found by its number.
String words(String name, int count) => [
  for (var i = 0; i < count; i++)
    'Part $i of $name says what is done on that day, who comes and what each '
        'of them brings along.',
].join('\n\n');

/// An answer with everything an answer is made of.
final plan = [
  'Part 0 of plan is the opening, with **what counts** and where it was read '
      '(https://www.shop.example/kids/bicycles/helmets/2026?size=small&page=2).',
  '# Who comes',
  [
    for (var i = 1; i <= 12; i++)
      '$i. Neighbour $i comes on day $i and brings a torch, a raincoat and a '
          'flask of tea',
  ].join('\n'),
  // Wider than every window here, so that it has its bar.
  [
    '| Day | Who |${' Dues |' * 14}',
    '| --- | --- |${' --- |' * 14}',
    '| Monday | Siti and Made |${' 25.000 |' * 14}',
    '| Friday | Agus |${' 25.000 |' * 14}',
  ].join('\n'),
  '---',
  '- Bring *warm* clothes\n- Leave the key at the shop',
  '```\n22:00 start\n04:00 end\n```',
  words('plan', 9).split('\n\n').skip(1).join('\n\n'),
].join('\n\n');

Map<String, Object?> running({
  List<Object?> done = steps,
  String? writing,
  Map<String, Object?>? doing,
}) => {...work('running', doing: doing), 'steps': done, 'writing': ?writing};

/// A program that is not there while [gone] says why, and then takes each
/// request that reaches it.
class _Later extends FakeHost {
  NoHelper? gone;
  final receipts = <(String, Completer<HostReply>)>[];

  /// The words of the requests that reached it, in their order.
  List<String> get got => [for (final (words, _) in receipts) words];

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    if (gone case final why?) {
      news.add(UnreachableReply(why));
      throw const NotSent();
    }
    if (request['operation'] != 'SubmitMessage') return super.exchange(request);
    final answer = Completer<HostReply>();
    receipts.add((
      ((request['parts']! as List).single as Map)['text']! as String,
      answer,
    ));
    return answer.future;
  }

  /// The newest request that reached it is stored as [id].
  void take(String id) => receipts.last.$2.complete(SentReply('c-$id', id));
}

/// So many finished steps, of three kinds in turn.
List<Object?> finished(int count) => [
  for (var i = 0; i < count; i++)
    [
      {'kind': 'read', 'file': 'list-$i.csv', 'millis': 1200 + i},
      {'kind': 'internet', 'site': 'shop.example', 'millis': 900 + i},
      {'kind': 'run', 'millis': 4000 + i},
    ][i % 3],
];

/// A finished answer with all that can come with one: a file, what was looked
/// up and what was done.
Map<String, Object?> whole(
  String text, {
  bool made = true,
  bool sources = true,
}) => {
  ...answer(
    text,
    files: [if (made) file('Rota.pdf', 'application/pdf', pages: 1)],
    did: [
      {
        'kind': 'read',
        'times': 1,
        'files': ['a.csv'],
      },
    ],
  ),
  if (sources)
    'web': {
      'searches': <Object?>[],
      'sources': [
        {
          'address': 'https://www.shop.example/kids/bicycles/helmets/2026?size=small&page=2',
          'site': 'shop.example',
          'title': 'Shop',
          'opened': true,
        },
      ],
      'declined': <Object?>[],
    },
};

/// A job that waits for a yes or no, as the program tells of it.
Map<String, Object?> asking(String name) => {
  ...((fixture('web-exchanges.json')! as List).cast<Map>().firstWhere(
                (one) => one['name'] == name,
              )['reply']['chat']['turns']
              as List)
          .single['work']
      as Map,
};

/// More than 2500 px of talk before the message that counts.
List<Object?> talk([List<Object?> last = const [], int before = 12]) => [
  for (var i = 0; i < before; i++)
    turn(
      'm$i',
      'Request $i',
      work: work('finished'),
      reply: answer(words('m$i', 6)),
    ),
  ...last,
];

final chat = byKey('extras-chat'), box = byKey('composer');
final sent = find.text('Twelve tips');
Finder part(int i, [String name = 'plan']) =>
    find.textContaining('Part $i of $name ', findRichText: true);

/// The widths of the letters people see.
Future<void> loadFont() async {
  final font = FontLoader('Atkinson');
  for (final weight in ['Regular', 'Medium', 'SemiBold']) {
    font.addFont(
      File('assets/fonts/AtkinsonHyperlegibleNext-$weight.ttf')
          .readAsBytes()
          .then(ByteData.sublistView),
    );
  }
  await font.load();
}

/// Every text of the talk, by its first letters, with its place. The caret is
/// no word, nor are the buttons that every answer has. A text that comes twice
/// is told by its number. With large letters the box and the line above it scroll
/// with the talk; they are not it.
Map<String, Rect> texts(WidgetTester tester) {
  final found = <String, Rect>{};
  for (final element
      in find
          .descendant(
            of: chat,
            matching: find.byWidgetPredicate(
              (w) => w is RichText || w is EditableText,
            ),
            skipOffstage: false,
          )
          .evaluate()) {
    final words = switch (element.widget) {
      RichText(:final text) => text.toPlainText(),
      EditableText(:final controller) => controller.text,
      _ => '',
    }.replaceAll('\u{FFFC}', '').trim();
    final box = element.renderObject! as RenderBox;
    if (element.findAncestorWidgetOfExactType<Composer>() != null ||
        element.findAncestorWidgetOfExactType<TextActions>() != null ||
        element.findAncestorWidgetOfExactType<WorkingLine>() != null) {
      continue;
    }
    // Icons are letters of a font of their own.
    if (words.isEmpty || words.runes.first >= 0xE000 || !box.hasSize) continue;
    var name = words.characters.take(20).toString();
    while (found.containsKey(name)) {
      name = '$name+';
    }
    found[name] = box.localToGlobal(Offset.zero) & box.size;
  }
  return found;
}

/// What a person sees of the talk now.
List<String> inView(WidgetTester tester) {
  final view = tester.getRect(chat);
  return [
    for (final MapEntry(key: words, value: place) in texts(tester).entries)
      if (place.top < view.bottom - 4 && place.bottom > view.top + 4) words,
  ];
}

void main() {
  setUpAll(loadFont);

  late FakeHost host;
  setUp(() => host = FakeHost());

  Future<GeneralScreenState> open(
    WidgetTester tester,
    Size size,
    List<Object?> turns, {
    DraftStore? store,
    String language = 'en-US',
    double scale = 1,
    Ports ports = const Ports(),
  }) async {
    host.turns = turns;
    tester.platformDispatcher.textScaleFactorTestValue = scale;
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    final state = await pumpApp(
      tester,
      store ?? DraftStore(tempDir()),
      size: size,
      host: host,
      languages: [language],
      ports: ports,
    );
    host.show();
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    await tester.pump();
    return state;
  }

  double top(WidgetTester tester, Finder what) => tester.getTopLeft(what).dy;

  /// How far under the edge of the talk the message stands.
  double under(WidgetTester tester) => top(tester, sent) - top(tester, chat);

  Future<void> drag(WidgetTester tester, double down) async {
    if (down == 0) return;
    // Beside the words, where nothing is pressed or marked.
    await tester.dragFrom(
      tester.getRect(chat).centerRight - const Offset(3, 0),
      Offset(0, -down),
      kind: PointerDeviceKind.touch,
    );
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
  }

  /// Shows [turns] and looks at every frame, because a place put right one
  /// frame later is seen as a shake. Every text that was in view, and from the
  /// newest message on also those out of view, stands where it stood.
  Future<void> still(
    WidgetTester tester,
    List<Object?> turns,
    String why, {
    bool all = true,
    String below = '',
  }) async {
    final before = texts(tester), seen = inView(tester).toSet();
    final from = before['Twelve tips']?.top ?? double.infinity;
    // Which of several equal lines is meant depends on what the list has built.
    // The words around them tell whether they moved.
    before.removeWhere(
      (words, _) => words.endsWith('+') || before.containsKey('$words+'),
    );
    // What stands after words that are still written is moved by them.
    if (before[below]?.top case final end?) {
      before.removeWhere((_, place) => place.top >= end);
    }
    host.show(turns: turns);
    for (final wait in const [0, 0, 16, 1000]) {
      await tester.pump(Duration(milliseconds: wait));
      final now = texts(tester);
      for (final MapEntry(key: words, value: place) in before.entries) {
        if (!seen.contains(words) && !(all && place.top >= from)) continue;
        // The line that says what is done now goes on to the next thing.
        if (!all && place.top > from) continue;
        expect(
          now[words]?.top,
          closeTo(place.top, .01),
          reason: '$why, "$words"',
        );
      }
      expect(tester.takeException(), isNull, reason: why);
    }
  }

  /// A button is there if, and only if, more than a line is out of sight.
  void hasWayDown(WidgetTester tester, Finder last, String why) {
    final out =
        tester.getBottomLeft(last).dy - tester.getBottomLeft(chat).dy > 24;
    expect(byKey('to-end').evaluate().isNotEmpty, out, reason: why);
  }

  // Fault: the drives of 26 December 2026. The view followed an end that grew,
  // or stayed at an older message. The look of 27 December 2026, R2: sent from
  // far up in a long answer, the message was not shown.
  for (final size in sizes) {
    testWidgets('a sent message stands at the top and stays there at '
        '${size.width.round()}', (tester) async {
      double? place;
      for (final up in const [0.0, 100.0, 700.0, 1500.0, 2500.0]) {
        for (final parts in const [2, 9, 40]) {
          final why = '$size, $up px up, $parts parts';
          final long = {
            ...turn('m12', 'Request 12', work: work('finished')),
            'reply': whole(words('m12', 30)),
          };
          host.receipt = Completer();
          await open(tester, size, talk([long]));
          await drag(tester, -up);
          await say(tester, 'Twelve tips');
          place ??= under(tester);
          expect(place, inInclusiveRange(16, 48), reason: why);
          expect(under(tester), closeTo(place, .01), reason: why);
          // The program has a name of its own for the message.
          final request = host.asked.lastWhere(
            (r) => r['operation'] == 'SubmitMessage',
          );
          host.receipt.complete(SentReply('${request['commandId']}', 'h1'));
          await tester.pump();
          List<Object?> now(Map<String, Object?> work, [Object? reply]) =>
              talk([
                long,
                {...turn('h1', 'Twelve tips', work: work), 'reply': ?reply},
              ]);
          for (final next in [
            running(done: const []),
            running(),
            running(writing: words('plan', 1)),
          ]) {
            await still(tester, now(next), why, all: false);
            expect(under(tester), closeTo(place, .01), reason: why);
          }
          final edge = tester.getRect(box);
          for (var i = 2; i <= parts; i += 3) {
            await still(tester, now(running(writing: words('plan', i))), why);
          }
          final text = words('plan', parts);
          await still(tester, now(running(writing: text)), why);
          expect(tester.getRect(box), edge, reason: why);
          hasWayDown(tester, part(parts - 1), why);
          await still(tester, now(work('finished'), whole(text)), why);
          expect(under(tester), closeTo(place, .01), reason: why);
        }
      }
    });
  }

  // Fault: the drive of 26 December 2026, D1 and D2. The steps that went and
  // the file that came between moved what was read at the end of the work. The
  // look of 27 December, R7: for who read the last words, so did the line above
  // the box when it went.
  for (final (size, scale) in [
    for (final size in sizes) (size, 1.0),
    (const Size(900, 640), 2.0),
    (const Size(390, 844), 2.0),
  ]) {
    testWidgets('nothing moves from the first word to the end at '
        '${size.width.round()}${scale == 1 ? '' : ', large text'}', (
      tester,
    ) async {
      for (final before in const [0, 12]) {
        for (final done in const [0, 2, 9]) {
          for (final outcome in const ['bare', 'file', 'stopped']) {
            for (final down in [
              0.0,
              60.0,
              9000.0,
              // Where there is something further up to look at.
              if (before > 0) ...[700.0, -900.0],
            ]) {
              final why =
                  '$size x$scale, $before before, $done steps, $outcome, '
                  '$down px down';
              List<Object?> now(Map<String, Object?> work, [Object? reply]) =>
                  talk([
                    {
                      ...turn('m12', 'Twelve tips', work: work),
                      'reply': ?reply,
                    },
                  ], before);
              Map<String, Object?> written(int length) => running(
                done: finished(done),
                writing: plan.substring(0, length),
              );
              await open(
                tester,
                size,
                now(written(30)),
                scale: scale,
                language: before == 0 ? 'id-ID' : 'en-US',
              );
              // In the middle of words, an address, numbers and rows.
              for (final (i, words) in const [
                'https://www.shop.example/kids',
                'Neighbour 7 comes on',
                'Neighbour 11 comes on day',
                '| Monday | Siti and Made |',
                '22:00 start\n04:00 end',
                'Part 3 of plan says what',
              ].indexed) {
                final length = plan.indexOf(words) + words.length;
                await still(tester, now(written(length)), why);
                if (i == 1) await drag(tester, down);
              }
              await still(tester, now(written(plan.length)), why);
              // To the last word there is.
              if (down == 9000) await drag(tester, down);
              await still(
                tester,
                outcome == 'stopped'
                    ? now({
                        ...work('stopped'),
                        'steps': finished(done),
                        'writing': plan,
                      })
                    : now(
                        work('finished'),
                        whole(plan, made: outcome == 'file', sources: done > 0),
                      ),
                why,
              );
              expect(inView(tester), isNotEmpty, reason: why);
            }
          }
        }
      }
    });
  }

  // Fault: the third look, V1. The words of an answer were taken back while
  // they were read, and the talk went blank and then away. The look of
  // 27 December 2026, R4: so it did for a moment while a later message waited.
  testWidgets('words that are taken back never leave a blank talk', (
    tester,
  ) async {
    for (final size in sizes) {
      for (final parts in const [2, 14, 40]) {
        for (final (down, waits) in const [
          (0.0, false),
          (250.0, false),
          (9000.0, false),
          (-250.0, true),
        ]) {
          final why = '$size, $parts parts, $down px down, waits: $waits';
          List<Object?> now(Map<String, Object?> work) => talk([
            turn('m12', 'Twelve tips', work: work),
            if (waits) turn('m13', 'And then'),
          ], waits ? 0 : 12);
          await open(tester, size, now(running(writing: words('plan', parts))));
          await drag(tester, down);
          for (final next in [
            running(doing: {'kind': 'run'}),
            running(done: [...steps, ...finished(1)]),
            running(done: finished(5), writing: words('plan', 1)),
          ]) {
            host.show(turns: now(next));
            for (final wait in const [0, 0, 16, 1000]) {
              await tester.pump(Duration(milliseconds: wait));
              expect(tester.takeException(), isNull, reason: why);
              expect(inView(tester), isNotEmpty, reason: why);
            }
          }
          expect(byKey('composer').hitTestable(), findsOneWidget);
        }
      }
    }
    // A long text in the box of a low window leaves two lines of the talk.
    for (final size in const [Size(900, 420), Size(480, 430)]) {
      List<Object?> now(Map<String, Object?> work) =>
          talk([turn('m12', 'Twelve tips', work: work)]);
      await open(tester, size, now(running(writing: words('plan', 9))));
      await tester.enterText(box, 'And Sunday off\n' * 12);
      await drag(tester, 9000);
      host.show(turns: now(running(done: finished(3))));
      for (final wait in const [0, 0, 16, 1000]) {
        await tester.pump(Duration(milliseconds: wait));
        expect(inView(tester), isNotEmpty, reason: '$size');
      }
    }
  });

  // Use: two things are asked in a row, and the first answer is read while it
  // is still written, or an older one further up (R5 of 27 December 2026).
  testWidgets('an answer is read in peace while a later message waits', (
    tester,
  ) async {
    // Twice as far up, the first message is no longer near the view either.
    for (final (size, up) in [
      for (final size in sizes) ...[
        (size, [300.0]),
        (size, [1100.0]),
        (size, [500.0, 1500.0]),
      ],
    ]) {
      List<Object?> now(
        Map<String, Object?> work, [
        Object? reply,
        Map<String, Object?>? next,
      ]) => talk([
        {...turn('m12', 'Twelve tips', work: work), 'reply': ?reply},
        turn('m13', 'And then', work: next),
      ]);
      await open(tester, size, now(running(writing: words('plan', 9))));
      // In the chat: the list beside it names the message too.
      final later = find.descendant(of: chat, matching: find.text('And then'));
      expect(later.hitTestable(), findsOneWidget);
      // The one that waits stays at the top while the first goes on above it.
      final waits = top(tester, later);
      host.show(turns: now(running(writing: words('plan', 12))));
      await tester.pump();
      expect(top(tester, later), closeTo(waits, .01));
      for (final by in up) {
        await drag(tester, -by);
      }
      for (final next in [
        now(running(writing: words('plan', 14))),
        now(running(writing: words('plan', 20))),
        now(
          work('finished'),
          whole(words('plan', 20)),
          running(done: const []),
        ),
      ]) {
        await still(tester, next, '$size, $up px up', below: 'And then');
      }
    }
  });

  // Fault: the third look, V2. Short answers stand above a long message with a
  // question, and the app opened on nothing.
  testWidgets('the app opens at an open question', (tester) async {
    for (final size in sizes) {
      for (final parts in const [1, 3, 6, 8]) {
        await open(tester, size, [
          for (var i = 0; i < 12; i++)
            turn(
              'm$i',
              'Request $i',
              work: work('finished'),
              reply: answer('Yes, on Friday'),
            ),
          turn(
            'm12',
            words('letter', parts),
            work: asking('the first search asks'),
          ),
        ]);
        await tester.pump(const Duration(seconds: 1));
        expect(tester.takeException(), isNull);
        final yes = find.byWidgetPredicate(
          (w) => switch (w.key) {
            ValueKey<String>(:final value) => value.startsWith('yes-'),
            _ => false,
          },
        );
        expect(yes.hitTestable(), findsOneWidget, reason: '$size, $parts');
        expect(find.text('Sandy has a question'), findsNothing);
      }
    }
  });

  // Use: the answer is long and the file stands below its words. In a low
  // window the line stayed for good (R6 of 27 December 2026).
  testWidgets('one line leads to a file that nobody has seen yet', (
    tester,
  ) async {
    for (final (language, one, three) in const [
      ('en-US', 'Your file is ready: Rota.pdf', '3 files are ready'),
      ('id-ID', 'File sudah jadi: Rota.pdf', '3 file sudah jadi'),
    ]) {
      for (final size in [...sizes, const Size(900, 420)]) {
        for (final count in const [1, 3]) {
          final line = find.text(count == 1 ? one : three);
          List<Object?> now(Map<String, Object?> work, [Object? reply]) =>
              talk([
                {...turn('m12', 'Twelve tips', work: work), 'reply': ?reply},
              ]);
          final long = {
            ...answer(
              words('plan', 20),
              files: [
                for (final name in ['Rota', 'July', 'August'].take(count))
                  file('$name.pdf', 'application/pdf', pages: 1),
              ],
            ),
          };
          await open(
            tester,
            size,
            now(running(writing: words('plan', 20))),
            language: language,
          );
          expect(byKey('show-files'), findsNothing);
          await still(tester, now(work('finished'), long), '$size');
          expect(line, findsOneWidget);
          await tester.tap(byKey('show-files'));
          await tester.pump();
          await tester.pump();
          expect(find.text('Rota.pdf').hitTestable(), findsOneWidget);
          // Seen once is enough.
          expect(line, findsNothing);
          await drag(tester, -900);
          expect(find.text('Rota.pdf').hitTestable(), findsNothing);
          expect(line, findsNothing);
          // A question comes first.
          await open(tester, size, now(work('finished'), long));
          expect(byKey('show-files'), findsOneWidget);
          host.show(
            turns: [
              turn('q', 'Look it up', work: asking('the first search asks')),
              ...now(work('finished'), long),
            ],
          );
          await tester.pump();
          await tester.pump();
          await tester.pump();
          expect(byKey('show-files'), findsNothing);
          expect(byKey('show-question'), findsOneWidget);
          // A card that is in view needs no line. In a low window it is not.
          if (size.height < 640) continue;
          await open(
            tester,
            size,
            now(work('finished'), {...long, 'text': 'Ready.'}),
          );
          expect(byKey('show-files'), findsNothing);
        }
      }
    }
  });

  // Fault: the third look, V3. Three questions are answered from the last one
  // up, and what was left stood above an empty view.
  testWidgets('questions answered from the last one up leave no blank talk', (
    tester,
  ) async {
    final three = asking('three addresses at once, one of them unreadable');
    for (final size in sizes) {
      List<Object?> now(int left) => talk([
        turn(
          'm12',
          'Twelve tips',
          work: left == 0
              ? running(done: finished(3))
              : {
                  ...three,
                  'questions': (three['questions'] as List).take(left).toList(),
                },
        ),
      ]);
      await open(tester, size, now(3));
      await drag(tester, 9000);
      for (final left in const [2, 1, 0]) {
        host.show(turns: now(left));
        for (final wait in const [0, 0, 16, 1000]) {
          await tester.pump(Duration(milliseconds: wait));
          expect(tester.takeException(), isNull);
          expect(inView(tester), isNotEmpty, reason: '$size, $left left');
        }
      }
    }
  });

  // Fault: whatever comes, in whatever order, wherever the person has gone, for
  // one message and for two of which the first gets a long answer.
  testWidgets('no news and no scrolling ever leave a blank talk', (
    tester,
  ) async {
    for (final (size, scale, two) in [
      for (final two in const [false, true]) ...[
        (const Size(900, 640), 1.0, two),
        (const Size(1280, 800), 1.0, two),
        (const Size(390, 844), 1.0, two),
        (const Size(360, 640), 1.0, two),
        (const Size(390, 844), 2.0, two),
        (const Size(900, 640), 2.0, two),
      ],
    ]) {
      for (var seed = 0; seed < 6; seed++) {
        final chance = math.Random(seed);
        final short = chance.nextBool();
        // Of two, the second waits until there is a long answer to the first,
        // with little or much of a talk above them.
        final older = two ? const [0, 1, 3, 12][chance.nextInt(4)] : 12;
        Object? first;
        List<Object?> now(Map<String, Object?> work, [Object? reply]) => [
          for (var i = 0; i < older; i++)
            turn(
              'm$i',
              'Request $i',
              work: {...work, 'state': 'finished'}..remove('writing'),
              reply: answer(short ? 'Yes, on Friday' : words('m$i', 6)),
            ),
          ?first,
          {
            ...turn(
              first == null ? 'm12' : 'm13',
              seed % 5 == 0 ? words('letter', 6) : 'Twelve tips',
              work: work,
            ),
            'reply': ?reply,
          },
          if (two && first == null) turn('m13', 'And then'),
        ];
        await open(tester, size, now(running(done: const [])), scale: scale);
        for (var step = 0; step < 14; step++) {
          final why = '$size x$scale, two: $two, seed $seed, step $step';
          if (two && step == 7) {
            first = turn(
              'm12',
              'Twelve tips',
              work: work('finished'),
              reply: whole(words('first', 10 + chance.nextInt(30))),
            );
          }
          final text = words('plan', 1 + chance.nextInt(30));
          final done = finished(chance.nextInt(9));
          if (chance.nextInt(3) > 0) {
            await tester.sendEventToBinding(
              PointerScrollEvent(
                // At the very edge it is not over the talk.
                position: tester.getRect(chat).centerRight - const Offset(3, 0),
                scrollDelta: Offset(0, chance.nextInt(2400) - 1000),
              ),
            );
          }
          // A window that is pulled, or a phone that is turned.
          if (chance.nextInt(4) == 0) {
            tester.view.physicalSize = Size(
              360.0 + chance.nextInt(900),
              600.0 + chance.nextInt(300),
            );
          }
          host.show(
            turns: switch (chance.nextInt(8)) {
              0 || 1 => now(running(done: done, doing: {'kind': 'run'})),
              2 => now({
                ...work('stopped'),
                'steps': done,
                if (chance.nextBool()) 'writing': text,
              }),
              3 => now(work('finished'), whole(text)),
              4 => now(work('finished'), answer('Yes.')),
              _ => now(running(done: done, writing: text)),
            },
          );
          Future<void> look() async {
            for (final wait in const [0, 16, 700]) {
              await tester.pump(Duration(milliseconds: wait));
              expect(tester.takeException(), isNull, reason: why);
              expect(inView(tester), isNotEmpty, reason: why);
            }
          }

          await look();
          final toEnd = byKey('to-end');
          if (chance.nextInt(3) == 0 && toEnd.evaluate().isNotEmpty) {
            await tester.tap(toEnd);
            await look();
          }
        }
      }
    }
  });

  // Fault: the third look, V6. On a very small phone the keyboard came and
  // went, and most of the view was empty.
  testWidgets('a keyboard that comes and goes leaves the talk full', (
    tester,
  ) async {
    for (final typed in const [false, true]) {
      await open(
        tester,
        const Size(360, 640),
        talk([
          {
            ...turn('m12', 'Twelve tips', work: work('finished')),
            'reply': whole(words('plan', 30)),
          },
        ]),
      );
      await drag(tester, 900);
      if (typed) await tester.tap(box);
      for (final keyboard in const [300.0, 0.0]) {
        tester.view.viewInsets = FakeViewPadding(bottom: keyboard);
        await tester.pump();
        await tester.pump(const Duration(seconds: 1));
        if (typed) expect(byKey('send').hitTestable(), findsOneWidget);
      }
      final view = tester.getRect(chat);
      // The end of the answer.
      final last = tester.getRect(find.byType(TextActions)).bottom;
      expect(last, lessThanOrEqualTo(view.bottom), reason: 'typed: $typed');
      expect(last, greaterThan(view.bottom - 60), reason: 'typed: $typed');
    }
  });

  // Fault: a review of 27 December 2026. Send was partly below a keyboard that
  // got higher, and once it had gone most of the view below Send was empty.
  testWidgets('Send stands above a keyboard and at the foot without it', (
    tester,
  ) async {
    Future<double> below(Size size, List<int> keyboard) async {
      for (final height in keyboard) {
        tester.view.viewInsets = FakeViewPadding(
          bottom: height * tester.view.devicePixelRatio,
        );
        await tester.pump(const Duration(milliseconds: 16));
      }
      await tester.pump(const Duration(seconds: 1));
      return size.height - keyboard.last - tester.getRect(byKey('send')).bottom;
    }

    final turns = talk([
      {
        ...turn('m12', 'Twelve tips', work: work('finished')),
        'reply': whole(words('plan', 6)),
      },
    ]);
    const small = Size(360, 640), side = Size(844, 390);
    await open(tester, small, turns);
    await tester.tap(box);
    await below(small, const [40, 80, 120, 160, 200]);
    await tester.enterText(box, 'And Sunday off');
    await tester.pump(const Duration(seconds: 1));
    expect(
      await below(small, const [224, 248, 272, 296, 300]),
      greaterThanOrEqualTo(0),
    );
    tester.view.resetViewInsets();

    await open(tester, side, turns);
    // Autofocus and enterText can both hide a missed tap. Let the talk
    // paint the box at its new scroll position before tapping it.
    final focus = tester.widget<TextField>(box).focusNode!;
    focus.unfocus();
    await tester.pump();
    await tester.ensureVisible(box);
    await tester.pump();
    expect(box.hitTestable(), findsOneWidget);
    expect(focus.hasFocus, isFalse);
    await tester.tap(box);
    await tester.pump();
    expect(focus.hasPrimaryFocus, isTrue);
    expect(tester.testTextInput.isVisible, isTrue);
    expect(
      await below(side, const [40, 80, 120, 160, 200]),
      greaterThanOrEqualTo(0),
    );
    await tester.enterText(box, 'And Sunday off');
    await tester.pump(const Duration(seconds: 1));
    // Two lines may stay free for what is written next.
    expect(await below(side, const [160, 120, 80, 40, 0]), lessThan(100));
    tester.view.resetViewInsets();
  });

  // Use: large letters leave no room to dock the box, and the next message is
  // written while Sandy goes on with the answer above it.
  testWidgets('a box that stands in the talk stays while it is written in', (
    tester,
  ) async {
    List<Object?> now(int parts) => talk([
      turn('m12', 'Twelve tips', work: running(writing: words('plan', parts))),
    ]);
    await open(tester, const Size(900, 640), now(2), scale: 2);
    await drag(tester, 9000);
    await tester.enterText(box, 'And Sunday off');
    await tester.pump(const Duration(seconds: 1));
    final place = top(tester, box);
    for (final parts in const [3, 5, 12]) {
      host.show(turns: now(parts));
      for (final wait in const [0, 0, 1000]) {
        await tester.pump(Duration(milliseconds: wait));
        expect(top(tester, box), closeTo(place, .01), reason: '$parts');
      }
    }
    // Send stays where it is while the words get longer.
    final send = tester.getRect(byKey('send'));
    await tester.enterText(box, 'And Sunday off\nand Monday\nand Tuesday');
    await tester.pump(const Duration(seconds: 1));
    expect(tester.getRect(byKey('send')), send);
    expect(byKey('send').hitTestable(), findsOneWidget);
    // Fault: a review of 27 December 2026. A keyboard comes in steps, and Send
    // was left below it.
    await open(tester, const Size(390, 844), now(2), scale: 2);
    await drag(tester, 9000);
    await tester.tap(box);
    await tester.enterText(box, 'And Sunday off');
    await tester.pump(const Duration(seconds: 1));
    for (var i = 1; i <= 15; i++) {
      tester.view.viewInsets = FakeViewPadding(
        bottom: i * 20 * tester.view.devicePixelRatio,
      );
      await tester.pump(const Duration(milliseconds: 16));
    }
    await tester.pump(const Duration(seconds: 1));
    expect(tester.getBottomLeft(byKey('send')).dy, lessThan(844 - 300));
    tester.view.resetViewInsets();
    // Fault: a random walk of 27 December 2026. A long text was taken out again
    // under a short talk, which then ended above the place that was held.
    await open(tester, const Size(900, 640), [
      turn('m12', 'Twelve tips', work: work('pending')),
    ], scale: 2);
    for (final text in [words('letter', 3), 'Friday']) {
      await tester.enterText(box, text);
      for (final wait in const [0, 0, 16, 1000]) {
        await tester.pump(Duration(milliseconds: wait));
        expect(tester.takeException(), isNull);
      }
    }
    expect(byKey('send').hitTestable(), findsOneWidget);
  });

  // Fault: after a stop the app opened on an older answer, and what was sent
  // last looked lost.
  testWidgets('the chat opens at the newest message, whatever became of it', (
    tester,
  ) async {
    for (final size in sizes) {
      double? place;
      for (final (how, last, reply) in [
        ('answered', work('finished'), answer('Yes.')),
        ('answered at length', work('finished'), whole(words('plan', 40))),
        ('stopped', {...work('stopped'), 'writing': words('plan', 9)}, null),
        ('stopped before a word', work('stopped'), null),
        ('waits', work('pending'), null),
        ('works', running(writing: words('plan', 9)), null),
      ]) {
        await open(
          tester,
          size,
          talk([
            {...turn('m12', 'Twelve tips', work: last), 'reply': ?reply},
          ]),
        );
        expect(under(tester), closeTo(place ??= under(tester), .01));
        expect(place, inInclusiveRange(16, 48), reason: '$how at $size');
        expect(find.textContaining('Request 11').hitTestable(), findsNothing);
      }
      // One that has not left yet.
      final store = DraftStore(tempDir());
      await open(tester, size, talk(), store: store);
      host.receipt = Completer();
      await say(tester, 'Twelve tips');
      await open(tester, size, talk(), store: DraftStore(store.directory));
      expect(under(tester), closeTo(place!, .01), reason: '$size');
    }
  });

  // Fault: the trial of the installed app on 26 December 2026. After an update
  // the chat opened on an older, long answer, so the last request and what
  // became of it looked lost.
  testWidgets('a job that goes on by itself is seen after a long answer', (
    tester,
  ) async {
    final older = [
      turn(
        'm0',
        'Request 0',
        work: work('finished'),
        reply: answer(words('old', 40)),
      ),
    ];
    List<Object?> now(String id, Map<String, Object?> work, [Object? reply]) =>
        [
          ...older,
          {...turn(id, 'Twelve tips', work: work), 'reply': ?reply},
        ];
    Future<void> follows(Size size, String id, String why) async {
      for (final next in [
        now(id, work('running')),
        now(id, work('finished'), answer(words('plan', 9))),
      ]) {
        host.show(turns: next);
        await tester.pump();
        await tester.pump(const Duration(seconds: 1));
        expect(under(tester), inInclusiveRange(16, 48), reason: why);
      }
      expect(part(0).hitTestable(), findsOneWidget, reason: why);
    }

    for (final size in sizes) {
      for (final how in const ['interrupted', 'pending']) {
        await open(tester, size, now('m1', work(how)));
        expect(under(tester), inInclusiveRange(16, 48), reason: '$how $size');
        await follows(size, 'm1', '$how $size');
      }
      // A request that is kept goes out just after opening.
      final store = DraftStore(tempDir());
      host.receipt = Completer();
      await open(tester, size, older, store: store);
      await say(tester, 'Twelve tips');
      host.receipt = Completer();
      await open(tester, size, older, store: DraftStore(store.directory));
      final request = host.asked.lastWhere(
        (r) => r['operation'] == 'SubmitMessage',
      );
      host.receipt.complete(SentReply('${request['commandId']}', 'h1'));
      await tester.pump();
      expect(under(tester), inInclusiveRange(16, 48), reason: 'kept $size');
      await follows(size, 'h1', 'kept $size');
    }
  });

  // Fault: the second look on 26 December 2026. Two messages were typed while
  // nothing could receive them. With the helper there, the first went and was
  // answered out of sight above the second, which waited for a press.
  testWidgets('messages kept without a helper go one after another, and the '
      'view stands on the one at work', (tester) async {
    const second = 'And the dues';
    Future<void> settle() async {
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      await tester.pump();
    }

    for (final size in sizes) {
      for (final older in [<Object?>[], talk()]) {
        // Opened anew, or in the same window once the helper has started.
        for (final anew in const [true, false]) {
          final why = '$size, ${older.length} older, anew: $anew';
          final store = DraftStore(tempDir());
          var later = _Later()..gone = NoHelper.failed;
          await pumpApp(tester, store, size: size, host: later);
          later.news.add(const UnreachableReply(NoHelper.failed));
          await tester.pumpAndSettle();
          await say(tester, 'Twelve tips');
          await settle();
          await say(tester, second);
          await settle();
          if (anew) {
            await tester.pumpWidget(const SizedBox());
            later = _Later();
            await pumpApp(
              tester,
              DraftStore(store.directory),
              size: size,
              host: later,
            );
          }
          later
            ..gone = null
            ..show(turns: older);
          await settle();
          void stands(String when) {
            expect(under(tester), inInclusiveRange(16, 48), reason: when);
            expect(
              top(tester, find.text(second)),
              greaterThan(top(tester, sent)),
              reason: when,
            );
            expect(
              find.text(second).hitTestable(),
              findsOneWidget,
              reason: when,
            );
          }

          expect(later.got, ['Twelve tips'], reason: why);
          stands('on its way, $why');
          later.take('h1');
          await settle();
          // The second goes by itself once the first is stored.
          expect(later.got, ['Twelve tips', second], reason: why);
          later.show(
            turns: [
              ...older,
              turn('h1', 'Twelve tips', work: running(done: const [])),
            ],
          );
          await settle();
          stands('at work, $why');
          later.show(
            turns: [
              ...older,
              turn(
                'h1',
                'Twelve tips',
                work: running(writing: words('plan', 1)),
              ),
            ],
          );
          await settle();
          stands('being answered, $why');
        }
      }
    }
  });

  // Fault: from the third look on 27 December 2026. The first of the messages
  // that were kept was long. When it went, the view stood on its first lines,
  // and what Sandy did with it was cut off below.
  testWidgets('of a long kept message the end is seen when it goes', (
    tester,
  ) async {
    final long = List.filled(
      20,
      'A long line of the first request.',
    ).join('\n');
    Future<void> settle() async {
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      await tester.pump();
    }

    for (final older in [<Object?>[], talk()]) {
      final later = _Later()..gone = NoHelper.failed;
      await pumpApp(
        tester,
        DraftStore(tempDir()),
        size: const Size(800, 632),
        host: later,
      );
      later.news.add(const UnreachableReply(NoHelper.failed));
      await tester.pumpAndSettle();
      for (final words in [long, 'Second request']) {
        await tester.enterText(byKey('composer'), words);
        // The view follows the box, and Send with it.
        await tester.pumpAndSettle();
        await tester.tap(byKey('send'));
        await settle();
      }
      later
        ..gone = null
        ..show(turns: older);
      await settle();
      expect(later.got, [long]);
      later.take('h1');
      await settle();
      later.show(
        turns: [
          ...older,
          turn('h1', long, work: running(done: const [])),
        ],
      );
      await settle();
      final view = tester.getRect(chat);
      final line = tester.getRect(find.textContaining('thinking').first);
      expect(line.top, greaterThan(view.top));
      expect(line.bottom, lessThan(view.bottom));
    }
  });

  // Fault: the second look on 26 December 2026. The first message, typed on the
  // empty start screen while nothing could receive it, landed with the top of
  // its bubble above the view and the whole talk empty below it.
  testWidgets('the first message stands whole when nothing can receive it', (
    tester,
  ) async {
    final asked = List.filled(4, 'Make the second heading shorter.').join('\n');
    for (final why in NoHelper.values) {
      for (final size in [...sizes, const Size(360, 640)]) {
        for (final language in const ['en-US', 'id-ID']) {
          final later = _Later()..gone = why;
          await pumpApp(
            tester,
            DraftStore(tempDir()),
            size: size,
            host: later,
            languages: [language],
          );
          later.news.add(UnreachableReply(why));
          await tester.pumpAndSettle();
          await say(tester, asked);
          await tester.pump(const Duration(seconds: 1));
          await tester.pump();
          expect(
            top(tester, find.text(asked)),
            greaterThan(top(tester, chat) + 16),
            reason: '$why $size $language',
          );
        }
      }
    }
  });

  // Use: a letter is pasted and sent. What becomes of it has to be seen, also
  // when it has to wait for another one.
  testWidgets('of a long message the last lines are seen', (tester) async {
    for (final size in [...sizes, const Size(360, 640)]) {
      for (final (parts, waits) in const [(4, false), (8, false), (8, true)]) {
        final why = '$size, $parts parts, waits: $waits';
        host.receipt = Completer();
        await open(tester, size, talk());
        if (waits) await say(tester, 'First');
        await say(tester, words('letter', parts));
        await tester.pump(const Duration(seconds: 1));
        final view = tester.getRect(chat);
        final last = tester.getRect(find.textContaining('Part 0 of letter'));
        expect(last.bottom, greaterThan(view.top + 24), reason: why);
        expect(last.bottom - view.top, lessThan(view.height / 2), reason: why);
        expect(
          find.textContaining(waits ? 'Goes after' : 'Sending').hitTestable(),
          findsOneWidget,
          reason: why,
        );
      }
    }
  });

  // Fault: marked words became other words while the answer was written.
  testWidgets('marked words stay marked while the answer goes on', (
    tester,
  ) async {
    String marked() => {
      for (final paragraph
          in tester.allRenderObjects.whereType<RenderParagraph>())
        for (final range in paragraph.selections)
          if (!range.isCollapsed)
            paragraph.text.toPlainText().substring(range.start, range.end),
    }.join('|');
    List<Object?> now(Map<String, Object?> work, [Object? reply]) => talk([
      {...turn('m12', 'Twelve tips', work: work), 'reply': ?reply},
    ]);
    String text(int parts) => words('plan', parts);
    final written = [
      now(running(writing: '${text(3)} And then')),
      now(running(writing: text(5))),
      now(running(writing: text(9))),
    ];
    for (final size in sizes) {
      for (final (how, changes) in [
        ('finished at once', [now(work('finished'), whole(text(3)))]),
        ('finished', [...written, now(work('finished'), whole(text(9)))]),
        (
          'stopped',
          [
            ...written,
            now({...work('stopped'), 'writing': text(9)}),
          ],
        ),
      ]) {
        // In the last words there are, which are still added to, or before.
        for (final which in const [1, 2]) {
          final why = '$how at $size, part $which';
          await open(tester, size, now(running(writing: text(3))));
          final at = tester.getTopLeft(part(which));
          final mouse = await tester.startGesture(
            at + const Offset(2, 8),
            kind: PointerDeviceKind.mouse,
          );
          await tester.pump();
          await mouse.moveTo(at + const Offset(120, 8));
          await tester.pump();
          await mouse.up();
          await tester.pump();
          final before = marked();
          expect(before, startsWith('Part $which of'), reason: why);
          await tester.sendEventToBinding(
            PointerScrollEvent(
              position: tester.getCenter(chat),
              scrollDelta: const Offset(0, -40),
            ),
          );
          await tester.pump();
          for (final change in changes) {
            await still(tester, change, why);
            expect(marked(), before, reason: why);
          }
        }
      }
    }
  });

  // Use: a person has read to the end of what fits and wants the rest.
  testWidgets('the way down goes to the end once', (tester) async {
    for (final (language, name) in [
      ('en-US', 'To the end'),
      ('id-ID', 'Ke bagian terbawah'),
    ]) {
      for (final size in sizes) {
        List<Object?> now(int parts) => talk([
          turn(
            'm12',
            'Twelve tips',
            work: running(writing: words('plan', parts)),
          ),
        ]);
        await open(tester, size, now(1), language: language);
        expect(byKey('to-end'), findsNothing, reason: '$size');
        host.show(turns: now(40));
        await tester.pump();
        await tester.pump();
        await tester.pump();
        expect(find.byTooltip(name), findsOneWidget);
        // Beside the words, or where there is no room for that in the middle:
        // the times and the ends of lines stand at the right.
        final button = tester.getRect(byKey('to-end'));
        final talked = tester.getRect(part(39));
        if (size.width >= 900) {
          expect(button.left, greaterThan(talked.right), reason: '$size');
        } else {
          expect(button.center.dx, closeTo(size.width / 2, 1));
        }
        await tester.tap(byKey('to-end'));
        await tester.pump();
        await tester.pump();
        expect(part(39).hitTestable(), findsOneWidget);
        expect(byKey('to-end'), findsNothing);
        // The box keeps the keyboard, and what comes next is not followed.
        await still(tester, now(60), '$size');
        expect(byKey('to-end'), findsOneWidget);
      }
    }
  });

  // Fault: the look of 27 December 2026, R3. The first of two messages was
  // finished out of sight, and the way down ended in an empty talk.
  testWidgets('the way down goes past an answer that nobody saw', (
    tester,
  ) async {
    for (final size in sizes) {
      List<Object?> now(
        Map<String, Object?> work, [
        Object? reply,
        Map<String, Object?>? next,
      ]) => talk([
        {...turn('m12', 'Twelve tips', work: work), 'reply': ?reply},
        turn('m13', 'And then', work: next),
      ]);
      final first = words('plan', 6);
      await open(tester, size, now(running(writing: first)));
      await drag(tester, -2700);
      for (final next in [
        running(done: const []),
        running(writing: words('other', 45)),
      ]) {
        host.show(turns: now(work('finished'), answer(first), next));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 200));
      }
      await tester.tap(byKey('to-end'));
      for (final wait in const [0, 16, 1000]) {
        await tester.pump(Duration(milliseconds: wait));
        expect(tester.takeException(), isNull, reason: '$size');
        expect(inView(tester), isNotEmpty, reason: '$size');
      }
      expect(part(44, 'other').hitTestable(), findsOneWidget, reason: '$size');
    }
  });

  // Fault: the drive of 27 December 2026, F5. Files were put into the box, and
  // it stood over the end of the answer that was just being read.
  testWidgets('the last words stay in view while the box grows', (
    tester,
  ) async {
    for (final (size, scale) in [
      for (final size in sizes) (size, 1.0),
      (const Size(390, 844), 2.0),
    ]) {
      // An answer that fits, and one that is scrolled.
      for (final parts in const [2, 12]) {
        final why = '$size x$scale, $parts parts';
        final files = FixtureFiles();
        final turns = talk([
          turn(
            'm12',
            'Twelve tips',
            work: work('finished'),
            reply: whole(words('plan', parts), made: false, sources: false),
          ),
        ]);
        await open(
          tester,
          size,
          turns,
          scale: scale,
          ports: Ports(files: files),
        );
        await drag(tester, 9000);
        final last = byKey('did').last;
        double room() =>
            tester.getRect(chat).bottom - tester.getRect(last).bottom;
        final height = tester.getRect(chat).height, before = room();
        Future<void> look(String what) async {
          for (final wait in const [0, 0, 16, 1000]) {
            await tester.pump(Duration(milliseconds: wait));
            expect(room(), greaterThan(-.01), reason: '$why, $what');
          }
        }

        await look('opened');
        // An older request is tried again, and the line that says so comes.
        host.show(
          turns: [
            ...turns.take(3),
            turn('m3', 'Request 3', work: running(done: const [])),
            ...turns.skip(4),
          ],
        );
        await look('works');
        expect(tester.getRect(chat).height, lessThan(height - 40), reason: why);
        host.show(turns: turns);
        await look('has worked');
        files.drop(const [
          IncomingFile('Neighbours.xlsx', 14336, '/a'),
          IncomingFile('Rules.docx', 9000, '/b'),
        ]);
        await look('files');
        await tester.enterText(box, 'One\nTwo\nThree\nFour\nFive\nSix');
        await look('a long text');
        expect(tester.getRect(chat).height, lessThan(height - 60), reason: why);
        // What stood there stands there again, but for a line at most.
        await tester.enterText(box, '');
        await look('no text');
        expect(room(), lessThan(before + 48 * scale + .01), reason: why);
      }
    }
  });

  // Fault: the drive of 27 December 2026, F4. On a phone with large letters four
  // finished steps filled the view, and the present one was under its edge.
  testWidgets('the present step is in view while Sandy works long', (
    tester,
  ) async {
    for (final language in const ['en-US', 'id-ID']) {
      for (final (size, scale, shown) in [
        for (final size in sizes) (size, 1.0, 4),
        // One and a half times is the most, which leaves room for two.
        (const Size(390, 844), 2.0, 2),
        (const Size(900, 500), 1.0, 2),
        (const Size(900, 450), 1.0, 1),
      ]) {
        for (final (done, asked) in [
          for (final done in const [1, 3, 9]) ...[
            (done, 'Twelve tips'),
            (done, words('letter', 1)),
          ],
        ]) {
          await open(
            tester,
            size,
            talk([
              turn(
                'm12',
                asked,
                work: running(done: finished(done), doing: {'kind': 'run'}),
              ),
            ]),
            language: language,
            scale: scale,
          );
          final why = '$size x$scale, $language, $done steps, $asked';
          final present = find.descendant(
            of: find.byType(Progress),
            matching: find.byWidgetPredicate(
              (w) => w is Text && w.style?.fontWeight == FontWeight.w600,
            ),
          );
          expect(
            tester.getRect(present).bottom,
            lessThanOrEqualTo(tester.getRect(chat).bottom),
            reason: why,
          );
          expect(
            find.descendant(
              of: find.byType(Progress),
              matching: find.byIcon(Icons.check),
            ),
            findsNWidgets(math.min(done, shown)),
            reason: why,
          );
        }
      }
    }
  });
}
