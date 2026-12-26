import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/markdown.dart';
import 'package:sandy/theme.dart';

Future<void> show(WidgetTester tester, Widget answer) => tester.pumpWidget(
  MaterialApp(
    theme: sandyTheme(Brightness.light),
    home: Scaffold(
      body: Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: 400, child: answer),
      ),
    ),
  ),
);

/// All the words, without the places the caret and the like stand in.
String words(WidgetTester tester) => tester
    .widgetList<RichText>(find.byType(RichText))
    .map((text) => text.text.toPlainText(includePlaceholders: false))
    .join('\n');

void main() {
  // Fault: from the second look on 26 December 2026. A limit at the start of a
  // line was taken for a quote, and its sign disappeared.
  testWidgets('a sign that compares stays as it is written', (tester) async {
    for (final written in [
      '>= 90: pujian',
      '>75: lulus',
      '>',
      'Nilai:\n>= 90: pujian\n>75: lulus',
    ]) {
      await show(tester, AnswerText(written));
      expect(words(tester), written);
      expect(find.byKey(const ValueKey('quote')), findsNothing);
    }
    await show(tester, const AnswerText('>\n>'));
    expect(words(tester), '>\n>');
  });

  // Use: words that are still being written look like the answer and can go
  // away again when a step follows. Fainter, they are seen to be unfinished.
  testWidgets('unfinished words are fainter than an answer', (tester) async {
    double contrast(Color a, Color b) {
      final [low, high] = [a.computeLuminance(), b.computeLuminance()]..sort();
      return (high + .05) / (low + .05);
    }

    Color? color() =>
        tester.widget<RichText>(find.byType(RichText).first).text.style!.color;
    await show(tester, AnswerText.unfinished('Let me check', caret: true));
    expect(color(), SandyColors.light.muted);
    await show(tester, const AnswerText('Let me check'));
    expect(color(), isNot(SandyColors.light.muted));
    for (final c in const [SandyColors.light, SandyColors.dark]) {
      expect(contrast(c.muted, c.ground), greaterThanOrEqualTo(4.5));
    }
  });

  // Use: seen while a bold part, a file name in code or a slanted word had
  // opened and not closed: its stars stood in the text.
  testWidgets('a mark that is still open is not shown', (tester) async {
    for (final (source, seen) in const [
      ('One page: **Summary i', 'One page: Summary i'),
      ('**Dues 2026.x', 'Dues 2026.x'),
      ('**Summary*', 'Summary'),
      ('Open `dues.cs', 'Open dues.cs'),
      ('This is *very', 'This is very'),
      ('1. **Water', 'Water'),
      ('2 * 3 is **six** and **', '2 * 3 is six and '),
    ]) {
      await show(tester, AnswerText.unfinished(source, caret: true));
      expect(words(tester), contains(seen), reason: source);
      expect(words(tester), isNot(contains('**')), reason: source);
    }
    // A finished answer says what it says.
    await show(tester, const AnswerText('a ** b'));
    expect(words(tester), contains('a ** b'));
  });

  // Use: a list of twenty tips. From the tenth on the number touched the words.
  testWidgets('a number of two digits has room', (tester) async {
    for (final scale in [1.0, 2.0]) {
      tester.platformDispatcher.textScaleFactorTestValue = scale;
      addTearDown(tester.platformDispatcher.clearAllTestValues);
      await show(tester, const AnswerText('9. Nine\n26. Festival'));
      final number = tester.getRect(find.text('26.'));
      final text = tester.getRect(find.text('Festival', findRichText: true));
      // The column holds the whole number with a gap after it.
      final drawn = tester.renderObject<RenderParagraph>(
        find.descendant(of: find.text('26.'), matching: find.byType(RichText)),
      );
      expect(
        text.left - number.left,
        greaterThanOrEqualTo(drawn.getMaxIntrinsicWidth(double.infinity) + 4),
      );
      // The words of all items begin at one place.
      expect(
        tester.getRect(find.text('Nine', findRichText: true)).left,
        text.left,
      );
    }
  });

  // Use: a message to pass on to the neighbours, which the AI set apart as a
  // quote. Seen in the trial of the installed app on 26 December 2026: its
  // marks stood in the text and would be copied into the group.
  testWidgets('a quote is drawn as one, without its marks', (tester) async {
    String? copied;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (call) async {
        if (call.method == 'Clipboard.setData') {
          copied = (call.arguments as Map)['text'] as String;
        }
        return null;
      },
    );
    await show(
      tester,
      const AnswerText(
        'Here it is:\n\n> Halo tetangga!\n>\n> - Sabtu pukul 7\n'
        '> - Bawa **sapu**\n\nTell me what to change.',
      ),
    );
    expect(words(tester), isNot(contains('>')));
    // Both paragraphs and the list stand beside one rule.
    final quote = find.byKey(const ValueKey('quote'));
    expect(quote, findsOneWidget);
    for (final inside in ['Halo tetangga!', 'Sabtu pukul 7', 'Bawa sapu']) {
      expect(
        find.descendant(
          of: quote,
          matching: find.text(inside, findRichText: true),
        ),
        findsOneWidget,
      );
      expect(find.bySemanticsLabel(inside), findsOneWidget);
    }
    final region = tester
        .state<SelectionAreaState>(find.byType(SelectionArea))
        .selectableRegion;
    region.selectAll();
    await tester.pump();
    region.contextMenuButtonItems
        .firstWhere((item) => item.type == ContextMenuButtonType.copy)
        .onPressed!();
    await tester.pump();
    expect(copied, contains('Halo tetangga!'));
    expect(copied, isNot(contains('>')));

    // While it is still being written, and where no quote is meant.
    await show(tester, AnswerText.unfinished('> Halo tet', caret: true));
    expect(words(tester), 'Halo tet');
    await show(tester, const AnswerText('5 > 3'));
    expect(words(tester), '5 > 3');
    expect(quote, findsNothing);
  });
}
