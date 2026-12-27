import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/paste.dart';
import 'package:sandy/ports.dart';

import 'support.dart';

const macOS = TargetPlatformVariant({TargetPlatform.macOS});

const rich =
    '<html><head><style>p{color:red}</style></head><body>'
    '<h2>Friday menu</h2>\n'
    '<p>Bread is <b>fresh</b> and <em>warm</em>, see '
    '<a href="https://example.com/menu">the page</a> and '
    '<a href="javascript:alert(1)">this</a>.</p>'
    '<img src="https://example.com/track.png">'
    '<script>fetch("https://example.com")</script>'
    '<ul><li>Sourdough</li><li>Rye &amp; seeds</li></ul>'
    '<pre><code>total = 3 * 12\n  tax  = 0</code></pre></body></html>';

void main() {
  // Use: a piece of a web page is pasted (U36). Misuse: it carries scripts and
  // trackers.
  test('rich HTML becomes the safe marks and nothing else', () {
    final content = htmlToContent(rich);
    expect(
      content.text,
      'Friday menu\nBread is fresh and warm, see the page and this.\n'
      'Sourdough\nRye & seeds\ntotal = 3 * 12\n  tax  = 0',
    );
    Map<String, Object?> marked(String name) => {
      for (final m in content.marks)
        if (m.name == name)
          content.text.substring(m.start, m.end): m.extra['url'],
    };
    expect(marked('heading').keys, ['Friday menu']);
    expect(marked('bold').keys, ['fresh']);
    expect(marked('italic').keys, ['warm']);
    expect(marked('link'), {'the page': 'https://example.com/menu'});
    expect(marked('bullet').keys, ['Sourdough', 'Rye & seeds']);
    expect(marked('code_block').keys, ['total = 3 * 12\n  tax  = 0']);
  });

  // Use: text is pasted with or without its formatting (U36).
  testWidgets('paste keeps format; plain paste drops it', (tester) async {
    final clipboard = FixtureClipboard(
      const PasteData(text: 'Bread is fresh', html: 'Bread is <b>fresh</b>'),
    );
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(clipboard: clipboard),
    );
    await state.composer.paste();
    expect(state.composer.content.marks, [const Mark('bold', 9, 14)]);
    state.composer.load(const Content());
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyV);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    await tester.pumpAndSettle();
    expect(state.composer.text, 'Bread is fresh');
    expect(state.composer.content.marks, isEmpty);
  }, variant: macOS);

  // Use: a long list is pasted, folded away and sent (U36, U44).
  testWidgets('a long paste folds, unfolds and undoes, byte for byte', (
    tester,
  ) async {
    final long = '\n  Price history\n${'sourdough\t12.000   \n' * 41}end 🍞  ';
    final clipboard = FixtureClipboard(PasteData(text: long));
    final sent = <Map<String, Object?>>[];
    final dir = tempDir();
    final state = await pumpApp(
      tester,
      DraftStore(dir),
      ports: Ports(clipboard: clipboard),
      onSend: (frozen) async {
        sent.add(frozen);
        return null;
      },
    );
    await tester.enterText(find.byKey(const Key('composer')), 'See [] now');
    state.composer.selection = const TextSelection.collapsed(offset: 5);
    await state.composer.paste();
    await tester.pumpAndSettle();
    final whole = 'See [$long] now';
    expect(state.composer.text, whole);
    expect(
      find.textContaining(RegExp(r'Long paste, \d+ B: Price history')),
      findsOneWidget,
    );

    await tester.tap(find.byKey(const Key('fold')));
    await tester.pumpAndSettle();
    expect(state.composer.text, 'See [$placeholder] now');
    expect(find.text('Show as text'), findsOneWidget);
    state.composer.undo();
    await tester.pumpAndSettle();
    expect(state.composer.text, whole, reason: 'one undo');

    state.composer.redo();
    await tester.pumpAndSettle();
    final again = await restart(
      tester,
      dir,
      onSend: (frozen) async {
        sent.add(frozen);
        return null;
      },
    );
    await tester.tap(find.textContaining('Show as text'));
    await tester.pumpAndSettle();
    expect(again.composer.text, whole);
    again.composer.undo();
    await tester.pumpAndSettle();
    expect(again.composer.text, 'See [$placeholder] now', reason: 'one undo');

    // Folded or not, the request carries the complete text.
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    expect(sent.single['parts'], [
      {'kind': 'text', 'text': whole, 'marks': <Object?>[]},
    ]);
  });

  // Use: a folded paste is copied or moved to another place (U36).
  testWidgets('copy and cut of a folded paste carry its complete text', (
    tester,
  ) async {
    final long = 'sourdough price \n' * 60;
    String? clip;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (call) async {
        if (call.method == 'Clipboard.setData') {
          clip = (call.arguments as Map)['text'] as String;
        }
        return null;
      },
    );
    final clipboard = FixtureClipboard(PasteData(text: long));
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(clipboard: clipboard),
    );
    final composer = state.composer;
    await composer.paste();
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('fold')));
    await tester.pumpAndSettle();
    for (final cut in [false, true]) {
      composer.selection = const TextSelection(baseOffset: 0, extentOffset: 1);
      await composer.copy(cut: cut);
      expect(clip, long, reason: 'cut: $cut');
      clipboard.data = PasteData(text: clip);
      composer.load(const Content());
      await composer.paste(plain: true);
      expect(composer.text, long);
      composer.load(const Content());
      await composer.paste();
      expect(composer.text, placeholder);
      expect(composer.refs.single.fold!.text, long);
    }
  });

  // Use: a few lines are pasted (U36).
  testWidgets('a short paste offers nothing', (tester) async {
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(clipboard: FixtureClipboard(PasteData(text: 'x\n' * 39))),
    );
    await state.composer.paste();
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('long-paste')), findsNothing);
  });
}
