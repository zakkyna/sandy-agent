import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/general.dart';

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

void main() {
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
