import 'package:flutter/rendering.dart';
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

  // Fault: the third look, V9. Some lines between two parts came as "- - -" and
  // were drawn as points of a list, one inside the other.
  testWidgets('a line between two parts may have spaces in it', (tester) async {
    for (final line in const ['---', '- - -', '* * *', '_ _ _', ' -  -  - ']) {
      await show(tester, AnswerText('Before\n\n$line\n\nAfter'));
      expect(find.byType(Divider), findsOneWidget, reason: line);
      expect(words(tester), 'Before\nAfter', reason: line);
    }
    await show(tester, const AnswerText('- - one\n* two'));
    expect(find.byType(Divider), findsNothing);
  });

  // Fault: the third look, V7. The words of an answer did not follow the
  // setting for bold text, which all other words of the app do.
  testWidgets('an answer follows the setting for bold text', (tester) async {
    tester.platformDispatcher.accessibilityFeaturesTestValue =
        const FakeAccessibilityFeatures(boldText: true);
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    await show(tester, const AnswerText('Let me check'));
    expect(
      tester.widget<RichText>(find.byType(RichText)).text.style!.fontWeight,
      FontWeight.bold,
    );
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
}
