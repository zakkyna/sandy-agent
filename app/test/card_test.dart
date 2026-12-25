import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';

import 'chat_test.dart' hide main;

const _xlsx =
    'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';

List<Object?> answered(String words, List<Object?> files) => [
  turn(
    'm1',
    'Change the prices',
    work: work('finished'),
    reply: answer(words, files: files),
  ),
];

/// The app's own letters, so that what is in view is measured as a person sees
/// it.
Future<void> _letters() async {
  final loader = FontLoader('Atkinson');
  for (final weight in const ['Regular', 'Medium', 'SemiBold']) {
    final file = File('assets/fonts/AtkinsonHyperlegibleNext-$weight.ttf');
    loader.addFont(Future.value(ByteData.sublistView(file.readAsBytesSync())));
  }
  await loader.load();
}

void main() {
  setUpAll(_letters);

  // Use, U24: a person has prices changed in their own list and reads what
  // changed before handing the file on.
  testWidgets('the card says what changed and shows the lines when pressed', (
    tester,
  ) async {
    final long = 'sugar ${'very fine white cane ' * 14}19,000';
    final list = {
      ...file('Prices.xlsx', _xlsx, version: 2),
      'changed': {
        'against': 'Prices.xlsx',
        'changed': 3,
        'added': 0,
        'gone': 1,
        'lines': [
          {'before': 'sugar\t18,000', 'after': 'sugar\t19,000'},
          {'before': 'oil\t30,000', 'after': 'oil\t31,000'},
          {'before': 'flour\t12,000', 'after': long},
          {'before': 'salt\t5,000'},
        ],
      },
    };
    for (final (language, line, before, now, gone) in const [
      (
        'en-US',
        'Sandy compared it with Prices.xlsx: 3 lines changed, 1 gone',
        'Before',
        'Now',
        'Taken out',
      ),
      (
        'id-ID',
        'Sandy membandingkannya dengan Prices.xlsx: 3 baris diubah, 1 hilang',
        'Sebelumnya',
        'Sekarang',
        'Dibuang',
      ),
    ]) {
      await start(
        tester,
        language: language,
        size: const Size(390, 844),
        turns: answered('Done.', [list, file('note.txt', 'text/plain')]),
      );
      await tester.pumpAndSettle();
      // Only the file that was compared says anything.
      expect(find.textContaining('Prices.xlsx: '), findsOneWidget);
      expect(find.text(line), findsOneWidget);
      expect(find.text('salt   5,000'), findsNothing);
      expect(
        tester.getSemantics(find.text(line)),
        isSemantics(isButton: true, hasExpandedState: true, isExpanded: false),
      );
      await tester.ensureVisible(find.text(line));
      await tester.pumpAndSettle();
      final at = tester.getTopLeft(find.text(line)).dy;
      await tester.tap(find.text(line));
      await tester.pumpAndSettle();
      // What was pressed stays under the hand.
      expect(tester.getTopLeft(find.text(line)).dy, closeTo(at, 1));
      expect(find.text(before), findsNWidgets(3));
      expect(find.text(now), findsNWidgets(3));
      expect(find.text(gone), findsOneWidget);
      expect(find.text('sugar   18,000'), findsOneWidget);
      expect(find.text('sugar   19,000'), findsOneWidget);
      expect(find.text('salt   5,000'), findsOneWidget);
      expect(find.textContaining(RegExp(r'^\s*[+\-−]')), findsNothing);
      // A long line wraps.
      expect(tester.getSize(find.text(long)).height, greaterThan(60));
      expect(tester.takeException(), isNull);
      await tester.tap(find.text(line));
      await tester.pumpAndSettle();
      expect(find.text('salt   5,000'), findsNothing);
      // By the keyboard alone.
      Focus.of(tester.element(find.text(line))).requestFocus();
      await tester.pump();
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(find.text('salt   5,000'), findsOneWidget);
    }
  });

  // Use: a price list of hundreds of lines gets new prices.
  testWidgets('a change too long to list says that there is more', (
    tester,
  ) async {
    await start(
      tester,
      turns: answered('Done.', [
        {
          ...file('Prices.csv', 'text/csv'),
          'changed': {
            'against': 'Old.csv',
            'changed': 140,
            'added': 2,
            'gone': 0,
            'lines': [
              for (var i = 0; i < 100; i++) {'before': 'a$i', 'after': 'b$i'},
            ],
          },
        },
      ]),
    );
    await tester.pumpAndSettle();
    final line = find.text(
      'Sandy compared it with Old.csv: 140 lines changed, 2 new',
    );
    await tester.tap(line);
    await tester.pumpAndSettle();
    expect(find.text('Only the first 100 are listed'), findsOneWidget);
  });

  // Use: on a small laptop window a person sees the file's name and its Open
  // button together with what Sandy answered, without scrolling.
  testWidgets('a short window shows the name and Open below a smaller page', (
    tester,
  ) async {
    for (final (size, language, first, open) in const [
      (Size(800, 600), 'en-US', 'Here is your invoice.', 'Open'),
      (Size(800, 600), 'id-ID', 'Ini tagihan Anda.', 'Buka'),
      (Size(390, 844), 'en-US', 'Here is your invoice.', 'Open'),
    ]) {
      await start(
        tester,
        language: language,
        size: size,
        turns: answered('$first\n\nThe total is 120,000.', [
          {
            ...file('Invoice.pdf', 'application/pdf', version: 2, pages: 1),
            'changed': {
              'against': 'Invoice.pdf',
              'changed': 1,
              'added': 0,
              'gone': 0,
              'lines': [
                {'before': 'a', 'after': 'b'},
              ],
            },
          },
        ]),
      );
      await tester.pumpAndSettle();
      final chat = tester.getRect(find.byType(ListView));
      for (final seen in [
        find.text(first),
        find.text('Invoice.pdf'),
        find.text(open),
      ]) {
        final rect = tester.getRect(seen);
        expect(rect.top, greaterThanOrEqualTo(chat.top), reason: '$size $seen');
        expect(
          rect.bottom,
          lessThanOrEqualTo(chat.bottom),
          reason: '$size $seen',
        );
      }
      // Still a page that can be made out.
      final page = find.ancestor(
        of: find.byType(Image),
        matching: find.byType(Container),
      );
      expect(tester.getSize(page.first).height, greaterThan(100));
    }
  });
}
