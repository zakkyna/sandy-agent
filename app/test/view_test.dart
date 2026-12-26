/// Where the talk stands for somebody who sends, waits, reads and comes back.
/// Every size and length is gone through, because each mend of one place made
/// a fault at another.
library;

import 'dart:async';
import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/general.dart';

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

Map<String, Object?> running({List<Object?> done = steps, String? writing}) => {
  ...work('running'),
  'steps': done,
  'writing': ?writing,
};

/// A finished answer with all that can come with one: a file, what was looked
/// up and what was done.
Map<String, Object?> whole(String text) => {
  ...answer(
    text,
    files: [file('Rota.pdf', 'application/pdf', pages: 1)],
    did: [
      {
        'kind': 'read',
        'times': 1,
        'files': ['a.csv'],
      },
    ],
  ),
  'web': {
    'searches': <Object?>[],
    'sources': [
      {
        'address': 'https://shop.example/',
        'site': 'shop.example',
        'title': 'Shop',
        'opened': true,
      },
    ],
    'declined': <Object?>[],
  },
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
  }) async {
    host.turns = turns;
    final state = await pumpApp(
      tester,
      store ?? DraftStore(tempDir()),
      size: size,
      host: host,
      languages: [language],
    );
    host.show();
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    return state;
  }

  double top(WidgetTester tester, Finder what) => tester.getTopLeft(what).dy;

  /// How far under the edge of the talk the message stands.
  double under(WidgetTester tester) => top(tester, sent) - top(tester, chat);

  /// What a person reads: the first words of the answer that are in view.
  Finder reading(WidgetTester tester, int parts) {
    final view = tester.getRect(chat);
    for (var i = 0; i < parts; i++) {
      if (part(i).evaluate().isNotEmpty &&
          tester.getRect(part(i)).overlaps(view)) {
        return part(i);
      }
    }
    return sent;
  }

  /// Shows [turns] and looks at every frame: a place put right one frame later
  /// is seen as a shake.
  Future<void> still(
    WidgetTester tester,
    Finder read,
    List<Object?> turns,
    String why,
  ) async {
    final at = top(tester, read);
    host.show(turns: turns);
    for (final wait in const [0, 0, 16, 1000]) {
      await tester.pump(Duration(milliseconds: wait));
      expect(top(tester, read), closeTo(at, .01), reason: why);
    }
  }

  /// A button is there if, and only if, more than a line is out of sight.
  void hasWayDown(WidgetTester tester, Finder last, String why) {
    final out =
        tester.getBottomLeft(last).dy - tester.getBottomLeft(chat).dy > 24;
    expect(byKey('to-end').evaluate().isNotEmpty, out, reason: why);
  }

  // Fault: the drives of 26 December 2026. The view followed an end that grew,
  // or stayed at an older message.
  for (final size in sizes) {
    testWidgets('a sent message stands at the top and stays there at '
        '${size.width.round()}', (tester) async {
      double? place;
      for (final up in const [0.0, 100.0, 700.0, 2500.0]) {
        for (final parts in const [2, 9, 40]) {
          final why = '$size, $up px up, $parts parts';
          host.receipt = Completer();
          await open(tester, size, talk());
          if (up > 0) {
            await tester.drag(chat, Offset(0, up));
            await tester.pumpAndSettle();
          }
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
          List<Object?> now(Map<String, Object?> work) =>
              talk([turn('h1', 'Twelve tips', work: work)]);
          await still(tester, sent, now(running(done: const [])), why);
          expect(under(tester), closeTo(place, .01), reason: why);
          await still(tester, sent, now(running()), why);
          expect(find.textContaining('Rota.pdf').hitTestable(), findsOneWidget);
          final edge = tester.getRect(box);
          for (var i = 1; i <= parts; i += 3) {
            await still(
              tester,
              sent,
              now(running(writing: words('plan', i))),
              why,
            );
          }
          await still(
            tester,
            sent,
            now(running(writing: words('plan', parts))),
            why,
          );
          expect(under(tester), closeTo(place, .01), reason: why);
          expect(tester.getRect(box), edge, reason: why);
          hasWayDown(tester, part(parts - 1), why);
          await still(
            tester,
            reading(tester, parts),
            talk([
              turn(
                'h1',
                'Twelve tips',
                work: work('finished'),
                reply: whole(words('plan', parts)),
              ),
            ]),
            why,
          );
          expect(tester.takeException(), isNull);
        }
      }
    });

    testWidgets('what is read stays at the end of the work at '
        '${size.width.round()}', (tester) async {
      // Without earlier messages nothing can come into view above.
      for (final (before, down) in const [
        (0, 0.0),
        (0, 90.0),
        (12, 0.0),
        (12, 90.0),
        (12, 333.0),
        (12, 800.0),
        (12, 9000.0),
        (12, -1200.0),
      ]) {
        for (final parts in const [1, 4, 12, 40]) {
          for (final outcome in const ['finished', 'stopped']) {
            final why = '$size, $parts parts, $down px down, $outcome';
            List<Object?> now(Map<String, Object?> work, [Object? reply]) =>
                talk([
                  {...turn('m12', 'Twelve tips', work: work), 'reply': ?reply},
                ], before);
            final text = words('plan', parts), more = '$text\n\nAnd so on';
            await open(tester, size, now(running(writing: text)));
            if (down != 0) {
              await tester.drag(chat, Offset(0, -down));
              await tester.pumpAndSettle();
            }
            final read = down < 0
                ? find.textContaining('Part', findRichText: true).first
                : reading(tester, parts);
            final done = outcome == 'finished'
                ? now(work(outcome), whole(more))
                : now({...work(outcome), 'writing': more});
            for (final next in [
              // More steps above it, and more words below it.
              now(running(done: [...steps, ...steps, ...steps], writing: more)),
              // Twice, as the chat is asked for again and again.
              done,
              done,
            ]) {
              await still(tester, read, next, why);
            }
            expect(tester.takeException(), isNull);
          }
        }
      }
    });
  }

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

  // Use: a letter is pasted and sent. What Sandy does with it has to be seen.
  testWidgets('of a long message the last lines are seen', (tester) async {
    for (final size in sizes) {
      await open(tester, size, talk());
      host.receipt = Completer();
      await say(tester, words('letter', 4));
      final view = tester.getRect(chat);
      final last = tester.getRect(part(3, 'letter')).bottom;
      expect(part(3, 'letter').hitTestable(), findsOneWidget);
      expect(last - view.top, lessThan(view.height / 3), reason: '$size');
      expect(last - view.top, greaterThan(view.height / 6), reason: '$size');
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
      now(running(done: [...steps, ...steps], writing: text(9))),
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
            await still(tester, part(0), change, why);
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
        expect(find.byTooltip(name), findsOneWidget);
        await tester.tap(byKey('to-end'));
        await tester.pump();
        await tester.pump();
        expect(part(39).hitTestable(), findsOneWidget);
        expect(byKey('to-end'), findsNothing);
        // The box keeps the keyboard, and what comes next is not followed.
        final read = find.text(
          tester.widget<RichText>(part(37)).text.toPlainText(),
          findRichText: true,
        );
        await still(tester, read, now(60), '$size');
        expect(byKey('to-end'), findsOneWidget);
      }
    }
  });
}
