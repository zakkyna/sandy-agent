import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/markdown.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/theme.dart';

Future<void> show(WidgetTester tester, Widget answer) => tester.pumpWidget(
  MaterialApp(
    localizationsDelegates: AppLocalizations.localizationsDelegates,
    supportedLocales: AppLocalizations.supportedLocales,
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

/// What the clipboard has after the mouse went from [from] to [to] and Copy was
/// pressed.
Future<String?> copied(WidgetTester tester, Offset from, Offset to) async {
  String? clipboard;
  final messages = tester.binding.defaultBinaryMessenger;
  messages.setMockMethodCallHandler(SystemChannels.platform, (call) async {
    if (call.method == 'Clipboard.setData') {
      clipboard = (call.arguments as Map)['text'] as String?;
    }
    return null;
  });
  final mouse = await tester.startGesture(from, kind: PointerDeviceKind.mouse);
  await tester.pump();
  await mouse.moveTo(from + const Offset(4, 0));
  await tester.pump();
  await mouse.moveTo(to);
  await tester.pump();
  await mouse.up();
  await tester.pump();
  await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
  await tester.sendKeyEvent(LogicalKeyboardKey.keyC);
  await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
  await tester.pump();
  messages.setMockMethodCallHandler(SystemChannels.platform, null);
  return clipboard;
}

void main() {
  // Use, U45: the message and running times can be pasted elsewhere.
  test('plain answer keeps words and separates table cells', () {
    expect(
      plainAnswer(
        '# Run\n\n| Day | Time |\n| --- | --- |\n| **Monday** | 7:30 |\n\n> See [route](https://example.org)\n\n```text\nHi neighbour 🏃\nYour parcel is here.\n```',
      ),
      'Run\n\nDay\tTime\nMonday\t7:30\n\nSee route (https://example.org)\n\nHi neighbour 🏃\nYour parcel is here.',
    );
  });

  // Use, U45: a message stands apart in the answer. It can be handed on once it
  // is written, and what follows it does not move then.
  testWidgets('a block keeps the room of its buttons while it is written', (
    tester,
  ) async {
    const words = '```text\nHello\n```\n```dart\nprint(1)\n```\nThat is all.';
    await show(tester, AnswerText.unfinished(words, caret: true));
    expect(find.text('Copy').hitTestable(), findsNothing);
    final end = tester.getTopLeft(find.text('print(1)'));
    await show(tester, const AnswerText(words));
    expect(find.text('Copy').hitTestable(), findsNWidgets(2));
    expect(tester.getTopLeft(find.text('print(1)')), end);
    TextStyle style(String words) =>
        tester.widget<Text>(find.text(words)).style!;
    expect(style('Hello').fontFamily, isNot(monoFamily));
    expect(style('print(1)').fontFamily, monoFamily);
  });

  // Use, U45: a neighbour's message keeps its lines and emoji on the clipboard.
  testWidgets('copy and share a block as written', (tester) async {
    String? clipboard, shared;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (call) async {
        if (call.method == 'Clipboard.setData') {
          clipboard = (call.arguments as Map)['text'] as String?;
        }
        return null;
      },
    );
    addTearDown(
      () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        null,
      ),
    );
    await show(
      tester,
      AnswerText(
        '```text\nHi neighbour 👋\nYour parcel is here.\n```',
        share: (at, {text, path}) async {
          shared = text;
        },
      ),
    );
    await tester.tap(find.text('Copy'));
    await tester.pump();
    expect(clipboard, 'Hi neighbour 👋\nYour parcel is here.');
    expect(find.text('Copied'), findsOneWidget);
    await tester.tap(find.text('Share…'));
    expect(shared, clipboard);
    await tester.pump(const Duration(seconds: 2));
    expect(find.text('Copy'), findsOneWidget);
    await show(tester, const AnswerText('```text\nHello\n```'));
    expect(find.text('Share…'), findsNothing);
  });

  // Use, U45: the actions remain usable with large Indonesian text on a phone.
  testWidgets('actions fit a narrow screen with large letters', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        locale: const Locale('id'),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        theme: sandyTheme(Brightness.light),
        home: MediaQuery(
          data: const MediaQueryData(
            size: Size(360, 780),
            textScaler: TextScaler.linear(2),
          ),
          child: Scaffold(
            body: SizedBox(
              width: 360,
              child: TextActions('Pesan', share: (at, {text, path}) async {}),
            ),
          ),
        ),
      ),
    );
    expect(find.text('Salin'), findsOneWidget);
    expect(find.text('Bagikan…'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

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

  // Fault: from the review of the installable app on 27 December 2026. With a
  // space after it, the sign disappeared again.
  testWidgets('a sign before a space and an amount stays too', (tester) async {
    final quote = find.byKey(const ValueKey('quote'));
    for (final written in [
      '> 0',
      '> 75: lulus',
      '> -5 derajat: aman',
      '> Rp 500.000: gratis ongkir',
      r'> $20: free delivery',
      'Nilai:\n> 90: pujian\n> 75: lulus',
    ]) {
      await show(tester, AnswerText(written));
      expect(words(tester), written);
      expect(quote, findsNothing);
    }
    await show(tester, const AnswerText('> **75**: lulus'));
    expect(words(tester), '> 75: lulus');
    // A quote can hold amounts and numbered lines.
    for (final (written, read) in [
      ('> Kita kumpul pukul\n> 7 pagi', 'Kita kumpul pukul\n7 pagi'),
      ('> 7 orang ikut.\n> Bawa sapu', '7 orang ikut.\nBawa sapu'),
    ]) {
      await show(tester, AnswerText(written));
      expect(words(tester), read);
      expect(quote, findsOneWidget);
    }
    await show(tester, const AnswerText('> 1. Bawa sapu\n> 2. Bawa air'));
    expect(words(tester), isNot(contains('>')));
    expect(quote, findsOneWidget);
  });

  // Fault, U45: an answer that stopped inside a block of code is copied without
  // the sign that stood for the caret.
  testWidgets('a block that stopped is copied as it is written', (
    tester,
  ) async {
    await show(tester, AnswerText.unfinished('```\ntotal = 5'));
    final actions = tester.widget<TextActions>(find.byType(TextActions));
    expect(actions.words, 'total = 5');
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
    // Fault: from the second look on 26 December 2026. Pasted, the lines of a
    // quote ran into one another. Each stands on its own, without its mark.
    expect(
      copied,
      'Here it is:\nHalo tetangga!\n• Sabtu pukul 7\n• Bawa sapu\n'
      'Tell me what to change.',
    );

    await show(
      tester,
      const AnswerText(
        '> Halo tetangga!\n> Apa kabar?\n>\n> | Hari | Siapa |\n'
        '> | --- | --- |\n> | Sabtu | Siti |\n>\n> 1. Bawa sapu\n\n'
        'Salam, Rudi',
      ),
    );
    final again = tester
        .state<SelectionAreaState>(find.byType(SelectionArea))
        .selectableRegion;
    again.selectAll();
    await tester.pump();
    again.contextMenuButtonItems
        .firstWhere((item) => item.type == ContextMenuButtonType.copy)
        .onPressed!();
    await tester.pump();
    expect(
      copied,
      'Halo tetangga!\nApa kabar?\nHari\tSiapa\nSabtu\tSiti\n'
      '1. Bawa sapu\nSalam, Rudi',
    );

    // While it is still being written, and where no quote is meant.
    await show(tester, AnswerText.unfinished('> Halo tet', caret: true));
    expect(words(tester), 'Halo tet');
    await show(tester, const AnswerText('5 > 3'));
    expect(words(tester), '5 > 3');
    expect(quote, findsNothing);
  });

  // Use: a message made with Sandy is pasted into a group, and a table into a
  // sheet. Fault: every line of it ran into the next one.
  testWidgets(
    'a copied answer keeps its lines and its cells',
    variant: TargetPlatformVariant.only(TargetPlatform.macOS),
    (tester) async {
      await show(
        tester,
        const AnswerText(
          'Dear neighbours,\n\nWe meet on **Friday** at seven.\nBe on time.\n\n'
          '# Bring\n\n1. A torch\n2. A long coat, as the nights are cold at the '
          'gate by the river\n\n- warm clothes\n  - gloves\n\n'
          '| Day | Who | Where |\n| --- | --- | --- |\n'
          '| Monday | | the gate by the river, beside the old mango tree |\n'
          '| Tuesday | **Siti** | |\n\n```\na = 1\nb = 2\n```\n\nBest wishes',
        ),
      );
      final answer = tester.getRect(find.byType(AnswerText));
      expect(
        await copied(
          tester,
          answer.topLeft + const Offset(1, 8),
          answer.bottomRight - const Offset(2, 2),
        ),
        'Dear neighbours,\nWe meet on Friday at seven.\nBe on time.\nBring\n'
        '1. A torch\n2. A long coat, as the nights are cold at the gate by the '
        'river\n• warm clothes\n• gloves\nDay\tWho\tWhere\n'
        'Monday\t\tthe gate by the river, beside the old mango tree\n'
        'Tuesday\tSiti\t\na = 1\nb = 2\nBest wishes',
      );
      // A few words are only these.
      await show(tester, const AnswerText('We meet on **Friday** at seven'));
      final line = tester.getRect(find.byType(RichText));
      expect(
        await copied(
          tester,
          line.centerLeft + const Offset(1, 0),
          tester.getCenter(find.byType(RichText)),
        ),
        'We meet on Fr',
      );
    },
  );

  // Fault: the drive of 27 December 2026. A table of twelve months was cut
  // between two columns and looked as if it ended in July.
  testWidgets('a table that goes on has a bar under it', (tester) async {
    String table(int columns) => [
      for (final row in ['Month', '---', '25.000'])
        '| ${List.filled(columns, row).join(' | ')} |',
    ].join('\n');
    await show(
      tester,
      AnswerText('${table(12)}\n\n${table(2)}\n\nThat is all'),
    );
    await tester.pumpAndSettle();
    Finder bar(int which) => find.descendant(
      of: find.byType(RawScrollbar).at(which),
      matching: find.byType(CustomPaint),
    );
    const c = SandyColors.light;
    expect(
      bar(0).first,
      paints
        ..rrect(color: c.line)
        ..rrect(color: c.muted),
    );
    expect(bar(1).first, isNot(paints..rrect()));
    // Not over the last line, nor over what follows.
    final whole = tester.getRect(find.byType(RawScrollbar).first);
    expect(
      tester.getRect(find.byType(Table).first).bottom,
      lessThanOrEqualTo(whole.bottom - 6),
    );
    expect(
      tester.getRect(find.byType(Table).at(1)).top,
      greaterThanOrEqualTo(whole.bottom),
    );
    // The mouse takes it to the last month, and marks nothing on the way.
    final across = tester
        .state<ScrollableState>(
          find.descendant(
            of: find.byType(RawScrollbar).first,
            matching: find.byType(Scrollable),
          ),
        )
        .position;
    final mouse = await tester.startGesture(
      whole.bottomLeft + const Offset(20, -3),
      kind: PointerDeviceKind.mouse,
    );
    for (var step = 0; step < 10; step++) {
      await mouse.moveBy(const Offset(40, 0));
      await tester.pump();
    }
    await mouse.up();
    await tester.pumpAndSettle();
    expect(across.pixels, across.maxScrollExtent);
    expect(across.maxScrollExtent, greaterThan(0));
    expect(
      tester.allRenderObjects.whereType<RenderParagraph>().expand(
        (paragraph) => paragraph.selections,
      ),
      isEmpty,
    );
  });
}
