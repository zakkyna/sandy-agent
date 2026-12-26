import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/general.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/theme.dart';

import 'support.dart';

const macOS = TargetPlatformVariant({TargetPlatform.macOS});
final field = find.byKey(const Key('composer'));

Future<void> chord(
  WidgetTester tester,
  LogicalKeyboardKey key, {
  bool shift = false,
}) async {
  await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
  if (shift) await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
  await tester.sendKeyEvent(key);
  if (shift) await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
  await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
  await tester.pumpAndSettle();
}

Set<String> marksAt(GeneralScreenState s, int offset) => {
  for (final m in s.composer.content.marks)
    if (m.start <= offset && offset < m.end) m.name,
};

final card = find.byType(SelectableText);
final gutter = find.byWidgetPredicate(
  (w) => w is CustomPaint && '${w.foregroundPainter}'.contains('_Gutter'),
);

/// The text of each run with the style it is drawn in.
List<(String, TextStyle?)> runs(TextSpan span) => [
  for (final child in span.children!.cast<TextSpan>())
    (child.text!, child.style),
];

TextSpan shown(WidgetTester tester) =>
    tester.widget<SelectableText>(card).textSpan!;

Future<void> sendContent(
  WidgetTester tester,
  GeneralScreenState state,
  Content content,
) async {
  state.composer.load(content);
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const Key('send')));
  await tester.pumpAndSettle();
}

Future<void> tapKey(WidgetTester tester, String key) async {
  await tester.tap(find.byKey(Key(key)));
  await tester.pumpAndSettle();
}

/// A request with a heading, emphasis, code, a quote, a list and a link.
Content styled() {
  const lines = [
    'Menu',
    'bold and italic and code',
    'from the cook',
    'two soups',
    'see example.com',
  ];
  final text = lines.join('\n');
  Mark on(String name, String words, [Map<String, Object?> extra = const {}]) {
    final at = text.indexOf(words);
    return Mark(name, at, at + words.length, extra);
  }

  return Content(text, [
    on('heading', 'Menu'),
    on('bold', 'bold'),
    on('italic', 'italic'),
    on('code', 'code'),
    on('quote', 'from the cook'),
    on('bullet', 'two soups'),
    on('link', 'example.com', {'url': 'https://example.com'}),
  ]);
}

void main() {
  // Use: a formatted message looks after Send as it did in the box (U36).
  testWidgets('a saved request keeps its formatting', (tester) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    state.composer.load(styled());
    await tester.pumpAndSettle();
    final written = runs(
      state.composer.buildTextSpan(
        context: tester.element(field),
        withComposing: false,
      ),
    );
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    final span = tester.widget<SelectableText>(card).textSpan;
    expect(span, isNotNull, reason: 'the card shows one plain run');
    expect(runs(span!), written);
  });

  // Use: a sent message with files and a long paste is read and quoted (U36,
  // U42).
  testWidgets('labels, folded pastes and unavailable items read as words in '
      'a saved request', (tester) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    const long = 'first line\nsecond line';
    await sendContent(
      tester,
      state,
      Content(
        'Use $placeholder with $placeholder and $placeholder',
        const [],
        const [
          Ref.reference('skill', 'skill-menu', '2', 'Menu layout'),
          Ref(
            kind: 'paste',
            id: 'p1',
            version: '1',
            label: 'first line',
            size: 22,
            fold: Content(long),
          ),
          Ref.attachment('a1', 'prices.xlsx', '1', digestA),
        ],
      ),
    );
    expect(
      shown(tester).toPlainText(),
      'Use Menu layout with first line, 22 B and prices.xlsx',
    );
    final colors = SandyColors.of(tester.element(card));
    TextStyle styleOf(String run) =>
        runs(shown(tester)).firstWhere((r) => r.$1 == run).$2!;
    expect(styleOf('Menu layout').fontWeight, FontWeight.w500);
    expect(styleOf('Menu layout').backgroundColor, colors.docket);
    expect(styleOf('first line, 22 B').fontWeight, FontWeight.w500);

    state.revoke('a1', '1');
    await tester.pumpAndSettle();
    expect(shown(tester).toPlainText(), endsWith('and Unavailable item'));
    expect(styleOf('Unavailable item').backgroundColor, colors.attentionGround);

    tester.widget<SelectableText>(card).onSelectionChanged!(
      TextSelection(
        baseOffset: 0,
        extentOffset: shown(tester).toPlainText().length,
      ),
      null,
    );
    await tester.pumpAndSettle();
    await tapKey(tester, 'quote-0');
    expect(
      state.composer.text,
      'Use Menu layout with $long and Unavailable item\n',
    );

    state.composer.clear();
    final words = shown(tester).toPlainText();
    tester.widget<SelectableText>(card).onSelectionChanged!(
      TextSelection(
        baseOffset: words.indexOf('with'),
        extentOffset: words.indexOf(' and'),
      ),
      null,
    );
    await tester.pumpAndSettle();
    await tapKey(tester, 'quote-0');
    expect(state.composer.text, 'with $long\n');
  });

  // Use: a list and a quoted line are sent (U36).
  testWidgets('bullets and quote bars are painted in a saved request', (
    tester,
  ) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    await sendContent(
      tester,
      state,
      const Content('soup\nfrom the cook', [
        Mark('bullet', 0, 4),
        Mark('quote', 5, 18),
      ]),
    );
    final painted = find.ancestor(of: card, matching: gutter);
    expect(painted, findsOneWidget);
    expect(
      painted,
      paints
        ..circle()
        ..rect(),
    );
    expect(tester.getTopLeft(card).dx - tester.getTopLeft(painted).dx, 16);
  });

  // Use: words are selected while a file of the message is still being copied
  // (U33, U41).
  testWidgets('a selection in a saved request survives its copy progress and '
      'is what Quote takes', (tester) async {
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(transfer: FixtureTransfer()),
    );
    state.composer.load(
      const Content('Price list for Friday', [], [], [
        Ref(
          kind: 'attachment',
          id: 'f1',
          version: '1',
          label: 'oven.bin',
          size: 10,
          handle: 'oven',
        ),
      ]),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pump();
    final editable = find.descendant(
      of: card,
      matching: find.byType(EditableText),
    );
    const chosen = TextSelection(baseOffset: 0, extentOffset: 10);
    tester
        .state<EditableTextState>(editable)
        .userUpdateTextEditingValue(
          tester
              .widget<EditableText>(editable)
              .controller
              .value
              .copyWith(selection: chosen),
          SelectionChangedCause.drag,
        );
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    await tester.pumpAndSettle();
    expect(tester.widget<EditableText>(editable).controller.selection, chosen);
    await tapKey(tester, 'quote-0');
    expect(state.composer.text, 'Price list\n');
  });

  // Use: a formatted part of a message with file names in it is quoted (U41).
  test('spelled moves marks across labels of any length', () {
    const content = Content(
      'a $placeholder b $placeholder c',
      [
        Mark('bold', 0, 1),
        Mark('italic', 1, 4),
        Mark('code', 4, 6),
        Mark('quote', 8, 9),
      ],
      [
        Ref.reference('skill', 's', '1', 'long name'),
        Ref.reference('skill', 't', '1', ''),
      ],
      [Ref.attachment('f', 'f.txt', '1', digestA)],
    );
    final spelled = content.spelled((ref) => ref.label);
    expect(spelled.text, 'a long name b  c');
    expect(
      {for (final m in spelled.marks) '$m'},
      {
        'bold[0,1)',
        'italic[1,12)',
        'code[12,14)',
        'quote[15,16)',
        'item[2,11)',
      },
    );
    expect(spelled.refs, isEmpty);
    expect(spelled.files, isEmpty);
  });

  // Use: formatting is done with the keyboard (U17, U36).
  testWidgets('shortcuts format the selection or its lines', (tester) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    await tester.enterText(field, 'one two\nthree');
    state.composer.selection = const TextSelection(
      baseOffset: 4,
      extentOffset: 7,
    );
    await chord(tester, LogicalKeyboardKey.keyE);
    expect(marksAt(state, 4), {'code'});
    await chord(tester, LogicalKeyboardKey.digit8, shift: true);
    expect(marksAt(state, 0), {'bullet'}, reason: 'the whole line');
    expect(marksAt(state, 8), isEmpty);
    await chord(tester, LogicalKeyboardKey.digit9, shift: true);
    expect(marksAt(state, 0), {'bullet', 'quote'});
    await chord(tester, LogicalKeyboardKey.keyH, shift: true);
    await chord(tester, LogicalKeyboardKey.keyC, shift: true);
    expect(marksAt(state, 0), {'bullet', 'quote', 'heading', 'code_block'});
    expect(state.composer.text, 'one two\nthree', reason: 'marks only');
  }, variant: macOS);

  // Use: a list is started before it is written (U36).
  testWidgets('a list chosen on an empty line applies to what is typed', (
    tester,
  ) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    await tester.enterText(field, 'x\n');
    state.composer.toggleMark('bullet');
    await typeValue(
      tester,
      const TextEditingValue(
        text: 'x\ny',
        selection: TextSelection.collapsed(offset: 3),
      ),
    );
    expect(marksAt(state, 2), {'bullet'});
    // The list goes on to the next line.
    state.composer.insertText('\nz');
    expect(marksAt(state, 4), {'bullet'});
    await tester.pumpAndSettle();
    expect(
      find.byWidgetPredicate(
        (w) => w is CustomPaint && '${w.foregroundPainter}'.contains('_Gutter'),
      ),
      paints
        ..circle()
        ..circle(),
    );
  });

  // Use: a link is added to a message (U36). Misuse: a link that would run
  // something.
  testWidgets('the format menu adds a link', (tester) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    await tester.enterText(field, 'see menu');
    state.composer.selection = const TextSelection(
      baseOffset: 4,
      extentOffset: 8,
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('format')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('format-link')));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(const Key('link-url')),
      'javascript:alert(1)',
    );
    await tester.tap(find.byKey(const Key('link-add')));
    await tester.pumpAndSettle();
    expect(find.text('Use a web or mail address'), findsOneWidget);
    await tester.enterText(
      find.byKey(const Key('link-url')),
      'example.com/menu',
    );
    await tester.tap(find.byKey(const Key('link-add')));
    await tester.pumpAndSettle();
    expect(state.composer.content.parts(forHost: true).last['marks'], [
      {'kind': 'link', 'url': 'https://example.com/menu'},
    ]);
  }, variant: macOS);

  // Use: a long text is written in the large editor and back (U36).
  testWidgets('the full editor keeps the caret, there and back', (
    tester,
  ) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    await tester.enterText(field, 'first\nsecond');
    state.composer.selection = const TextSelection.collapsed(offset: 3);
    await tester.pumpAndSettle();
    final before = tester.getSize(field).height;
    await tester.tap(find.byKey(const Key('expand')));
    await tester.pumpAndSettle();
    expect(tester.getSize(field).height, greaterThan(before + 300));
    expect(state.composer.selection, const TextSelection.collapsed(offset: 3));
    expect(tester.widget<TextField>(field).focusNode!.hasFocus, isTrue);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(tester.getSize(field).height, before);
    expect(state.composer.selection, const TextSelection.collapsed(offset: 3));
    await chord(tester, LogicalKeyboardKey.keyE, shift: true);
    expect(tester.getSize(field).height, greaterThan(before + 300));
  }, variant: macOS);
}
