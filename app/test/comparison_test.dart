import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/comparison.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/theme.dart';

const boxes = ComparisonView(
  id: 'c1',
  title: '110 boxes',
  names: ['A', 'B'],
  files: ['a.txt', 'b.txt'],
  verdict: Cheaper('Quote B', 16000),
  lines: [
    OfferLine('Price', [
      Quoted(300000, '24 per pack, Rp60,000 a pack'),
      Quoted(324000, '50 per pack, Rp108,000 a pack'),
    ]),
    OfferLine('Delivery', [
      Quoted(40000, 'Delivery Rp40,000 per order'),
      Quoted(0, 'Free delivery'),
    ]),
    OfferLine('Total', [Quoted.sum(340000), Quoted.sum(324000)], total: true),
  ],
  checks: ['Every figure is in the quotes'],
);
const renovation = ComparisonView(
  id: 'c2',
  title: 'Renovation',
  names: ['Contractor A', 'Contractor B'],
  files: ['a.md', 'b.md'],
  verdict: NotComparable(),
  lines: [
    OfferLine('Price', [
      Quoted(48000000, 'IDR 48,000,000, demolition included'),
      Quoted(1246500000, 'IDR 1,246,500,000, demolition excluded'),
    ]),
    OfferLine('Demolition', [Quoted(0, 'included'), Quoted.missing()]),
  ],
  open: ['Contractor B lists no warranty'],
);

void main() {
  Future<void> show(
    WidgetTester tester,
    ComparisonView view, {
    String language = 'en',
    Size size = const Size(800, 900),
    double textScale = 1,
    VoidCallback? onAsk,
  }) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      MaterialApp(
        key: UniqueKey(),
        theme: sandyTheme(Brightness.light),
        locale: Locale(language),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        builder: (context, app) => MediaQuery(
          data: MediaQuery.of(context)
              .copyWith(textScaler: TextScaler.linear(textScale)),
          child: app!,
        ),
        home: Scaffold(
          body: SingleChildScrollView(
            padding: const EdgeInsets.all(16),
            child: ComparisonSheet(view: view, onAsk: onAsk),
          ),
        ),
      ),
    );
    await tester.pump();
  }

  testWidgets('a figure opens the exact words of the right offer', (
    tester,
  ) async {
    await show(tester, boxes);
    expect(find.text('Rp16,000'), findsOneWidget);
    await tester.tap(find.byKey(const Key('words-1-1')));
    await tester.pump();
    expect(find.text('Written in b.txt'), findsOneWidget);
    expect(find.text('Free delivery'), findsOneWidget);
    await tester.tap(find.byKey(const Key('words-0-0')));
    await tester.pump();
    expect(find.text('Free delivery'), findsNothing);
    expect(find.text('Written in a.txt'), findsOneWidget);
    // A sum has no words of its own, so it is not a button.
    expect(find.byKey(const Key('words-2-0')), findsNothing);
  });

  testWidgets('says what is missing instead of picking a winner', (
    tester,
  ) async {
    var asked = 0;
    await show(tester, renovation, onAsk: () => asked++);
    expect(find.text('These cannot be compared yet'), findsOneWidget);
    expect(find.text('not stated'), findsOneWidget);
    expect(find.text('Contractor B lists no warranty'), findsOneWidget);
    await tester.tap(find.byKey(const Key('ask-missing')));
    expect(asked, 1);
    // Nothing is missing here, so there is nothing to ask.
    await show(tester, boxes, onAsk: () {});
    expect(find.byKey(const Key('ask-missing')), findsNothing);
  });

  testWidgets('never breaks a figure, in either language or size', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    for (final language in ['en', 'id']) {
      for (final (size, scale) in [
        (const Size(800, 900), 1.0),
        (const Size(360, 780), 1.0),
        (const Size(320, 640), 2.0),
      ]) {
        for (final view in [boxes, renovation]) {
          await show(
            tester,
            view,
            language: language,
            size: size,
            textScale: scale,
            onAsk: () {},
          );
          final reason = '$language $size x$scale ${view.id}';
          expect(tester.takeException(), isNull, reason: reason);
          for (final figure in find.textContaining(RegExp(r'^Rp')).evaluate()) {
            final paragraph = figure.renderObject! as RenderParagraph;
            final text = paragraph.text.toPlainText();
            final lines = paragraph
                .getBoxesForSelection(
                  TextSelection(baseOffset: 0, extentOffset: text.length),
                )
                .map((box) => box.top.round())
                .toSet();
            expect(lines, hasLength(1), reason: '$reason: $text');
            expect(paragraph.didExceedMaxLines, isFalse, reason: reason);
            expect(
              paragraph.size.width,
              greaterThanOrEqualTo(
                paragraph.getMaxIntrinsicWidth(double.infinity) - .01,
              ),
              reason: '$reason: $text is cut off',
            );
          }
          await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
          await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
          await expectLater(tester, meetsGuideline(textContrastGuideline));
        }
      }
    }
    handle.dispose();
  }, variant: const TargetPlatformVariant({TargetPlatform.android}));
}
