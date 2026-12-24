import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/general.dart';
import 'package:sandy/outbox.dart';
import 'package:sandy/ports.dart';

import 'batch_data.dart';
import 'support.dart';

const macOS = TargetPlatformVariant({TargetPlatform.macOS});
final field = find.byKey(const Key('composer'));

/// The focus node's name, or the key of the control that holds focus.
String focused() {
  final node = FocusManager.instance.primaryFocus!;
  if (node.debugLabel != null && node is! FocusScopeNode) {
    return node.debugLabel!;
  }
  if (node is FocusScopeNode) return 'nothing';
  String? key;
  node.context!.visitAncestorElements((e) {
    final k = e.widget.key;
    if (k is ValueKey<String>) key = k.value;
    return key == null;
  });
  return key ?? '?';
}

Future<void> press(WidgetTester tester, LogicalKeyboardKey key) async {
  await tester.sendKeyEvent(key);
  await tester.pumpAndSettle();
}

Future<void> tabTo(WidgetTester tester, String name) async {
  for (var i = 0; i < 80 && focused() != name; i++) {
    await press(tester, LogicalKeyboardKey.tab);
  }
  expect(focused(), name);
}

Future<void> wait(WidgetTester tester) async {
  for (var i = 0; i < 6; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
  await tester.pumpAndSettle();
}

void main() {
  late FixtureFiles picker;
  late FixtureTransfer transfer;
  late List<Map<String, Object?>> sent;
  setUp(() {
    picker = FixtureFiles();
    transfer = FixtureTransfer();
    sent = [];
  });

  Future<GeneralScreenState> open(
    WidgetTester tester, {
    Size size = const Size(1280, 800),
    bool withPicker = true,
  }) {
    addTearDown(transfer.dispose);
    return pumpApp(
      tester,
      DraftStore(tempDir()),
      size: size,
      ports: Ports(files: withPicker ? picker : null, transfer: transfer),
      onSend: (frozen) async {
        sent.add(frozen);
        return null;
      },
    );
  }

  Future<GeneralScreenState> attach(
    WidgetTester tester,
    List<IncomingFile> files, {
    bool withPicker = true,
    String words = 'half written',
  }) async {
    final state = await open(tester, withPicker: withPicker);
    await tester.enterText(field, words);
    state.ingest(files);
    await tester.pumpAndSettle();
    return state;
  }

  List<String> rows(GeneralScreenState s) => [
    for (final f in s.composer.files) 'file ${f.id}',
  ];

  List<Ref> saved(GeneralScreenState s) =>
      SavedRequest(s.widget.store.outbox().single).files;

  testWidgets('Delete on a file row, then Enter, sends nothing', (
    tester,
  ) async {
    final state = await attach(tester, batch.sublist(0, 2));
    final [first, second] = rows(state);
    await tabTo(tester, first);
    await press(tester, LogicalKeyboardKey.delete);
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), second);
    expect(transfer.started, isEmpty);
    expect(sent, isEmpty);
    expect(state.composer.text, 'half written');
    expect(rows(state), [second]);
  }, variant: macOS);

  testWidgets('removing files moves focus to the next row, the one before it, '
      'then the editor', (tester) async {
    for (final menu in [false, true]) {
      final state = await attach(tester, batch.sublist(0, 3));
      final [first, second, third] = rows(state);
      Future<void> remove(String row) async {
        await tabTo(tester, row);
        if (menu) {
          await tabTo(tester, 'options-${row.substring(5)}');
          await press(tester, LogicalKeyboardKey.enter);
          await tabTo(tester, 'remove');
        }
        await press(
          tester,
          menu ? LogicalKeyboardKey.enter : LogicalKeyboardKey.delete,
        );
      }

      await remove(second);
      expect(focused(), third, reason: 'menu: $menu');
      await remove(third);
      expect(focused(), first, reason: 'menu: $menu');
      await remove(first);
      expect(focused(), 'composer', reason: 'menu: $menu');
      expect(sent, isEmpty);
    }
  }, variant: macOS);

  testWidgets('Delete on the only file, then Enter, sends nothing', (
    tester,
  ) async {
    for (final count in [1, 2]) {
      final state = await attach(tester, batch.sublist(0, count));
      for (var left = count; left > 0; left--) {
        await tabTo(tester, rows(state).last);
        await press(tester, LogicalKeyboardKey.delete);
      }
      expect(focused(), 'composer');
      await press(tester, LogicalKeyboardKey.enter);
      expect(sent, isEmpty);
      expect(state.composer.text, 'half written');
      // The next one is meant.
      await press(tester, LogicalKeyboardKey.enter);
      expect(sent, hasLength(1));
      sent.clear();
    }
  }, variant: macOS);

  testWidgets('Replace moves focus to the new file, so Enter sends nothing', (
    tester,
  ) async {
    final state = await attach(tester, [batch[0]]);
    picker.next = [batch[1]];
    final old = state.composer.files.single.id;
    await tabTo(tester, 'options-$old');
    await press(tester, LogicalKeyboardKey.enter);
    await tabTo(tester, 'replace');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), rows(state).single);
    await press(tester, LogicalKeyboardKey.enter);
    expect(sent, isEmpty);
    expect(transfer.started, isEmpty);
    expect(state.composer.text, 'half written');
  }, variant: macOS);

  testWidgets('Replace on a failed saved file focuses the new one', (
    tester,
  ) async {
    transfer.outcomes = {
      batch[2].name: const FixtureOutcome.failed('damaged'),
      batch[0].name: const FixtureOutcome.stuck(),
    };
    final state = await attach(tester, [batch[2]]);
    await tester.tap(find.byKey(const Key('send')));
    await wait(tester);
    picker.next = [batch[0]];
    await tabTo(tester, 'act ${saved(state).single.id}');
    await press(tester, LogicalKeyboardKey.enter);
    await wait(tester);
    expect(focused(), 'saved ${saved(state).single.id}');
    await press(tester, LogicalKeyboardKey.enter);
    expect(sent, isEmpty);
  }, variant: macOS);

  testWidgets('a request that names a revoked item twice still shows', (
    tester,
  ) async {
    final state = await open(tester);
    const menu = Ref.reference('skill', 'menu', '1', 'Menu layout');
    state.composer.load(
      const Content('Use $placeholder here and $placeholder there', [], [
        menu,
        menu,
      ]),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    state.revoke('menu', '1');
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.byKey(const Key('saved-menu')), findsOneWidget);
    expect(find.text('Not sent. 1 file needs you'), findsOneWidget);
  }, variant: macOS);

  testWidgets('the Undo of a removed request stays on a narrow screen', (
    tester,
  ) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['id-ID'],
      size: const Size(360, 780),
    );
    await tester.enterText(field, 'Harga');
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.byKey(const Key('more-0')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('more-0')));
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.byKey(const Key('remove-0')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('remove-0')));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    final undo = tester.getRect(find.byKey(const Key('undo-request')));
    expect(undo.right, lessThanOrEqualTo(360));
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  testWidgets('Undo of a removed file focuses its row', (tester) async {
    final state = await attach(tester, batch.sublist(0, 2));
    final [first, _] = rows(state);
    await tabTo(tester, first);
    await press(tester, LogicalKeyboardKey.delete);
    await tabTo(tester, 'undo-remove');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), first);
  }, variant: macOS);

  testWidgets('More never starts on Remove, and Quote returns to the box', (
    tester,
  ) async {
    final state = await open(tester);
    await tester.enterText(field, 'Price list');
    await tester.pump();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    await tabTo(tester, 'more-0');
    await press(tester, LogicalKeyboardKey.enter);
    await press(tester, LogicalKeyboardKey.enter);
    expect(state.outbox.requests, hasLength(1));
    await tabTo(tester, 'quote-0');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'composer');
    expect(state.composer.text, 'Price list\n');
    expect(state.outbox.requests, hasLength(1));
  }, variant: macOS);

  testWidgets('Remove, Undo and Edit keep the keyboard on the request', (
    tester,
  ) async {
    final state = await open(tester);
    await tester.enterText(field, 'Price list');
    await tester.pump();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    final key = state.outbox.requests.single.key;
    await tester.enterText(field, 'half written');
    await tabTo(tester, 'more-0');
    await press(tester, LogicalKeyboardKey.enter);
    await tabTo(tester, 'remove-0');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'undo-request');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'edit $key');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'composer');
    await tabTo(tester, 'cancel-edit');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'composer');
    expect(state.composer.text, 'half written');
    expect(sent, hasLength(1));
  }, variant: macOS);

  testWidgets('removing the files of a saved request keeps focus inside it', (
    tester,
  ) async {
    transfer.outcomes = {
      for (final file in batch.sublist(2, 5))
        file.name: const FixtureOutcome.failed('damaged'),
    };
    final state = await attach(
      tester,
      batch.sublist(2, 5),
      withPicker: false,
      words: 'Check',
    );
    await tester.tap(find.byKey(const Key('send')));
    await wait(tester);
    final [first, second, third] = saved(state);
    final key = state.outbox.requests.single.key;
    Future<void> remove(Ref file) async {
      await tabTo(tester, 'act ${file.id}');
      await press(tester, LogicalKeyboardKey.enter);
    }

    await remove(second);
    expect(focused(), 'saved ${third.id}');
    await remove(third);
    expect(focused(), 'saved ${first.id}');
    await remove(first);
    // Nothing is missing any more, so the words go.
    await wait(tester);
    expect(focused(), 'edit $key');
    expect(sent, hasLength(1));
  }, variant: macOS);

  testWidgets('a copy that ends leaves focus on its own row', (tester) async {
    transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
    final state = await attach(tester, [batch[2]], words: 'Use this');
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    final file = saved(state).single;
    final key = state.outbox.requests.single.key;
    await tester.enterText(field, 'half written');

    await tabTo(tester, 'act ${file.id}');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'saved ${file.id}', reason: 'after Stop');
    await press(tester, LogicalKeyboardKey.enter);
    expect(transfer.attempts, hasLength(1));

    await tabTo(tester, 'continue $key');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'saved ${file.id}', reason: 'after Continue');

    await tabTo(tester, 'act ${file.id}');
    transfer.late(
      TransferUpdate(
        transfer.attempts.last,
        'readable',
        digest: digestA,
        detail: 'all',
      ),
    );
    await tester.pumpAndSettle();
    expect(focused(), 'saved ${file.id}', reason: 'the copy ended');
    await press(tester, LogicalKeyboardKey.enter);
    expect(sent, hasLength(1));
    expect(state.composer.text, 'half written');
  }, variant: macOS);

  testWidgets('Keep as text returns to the editor', (tester) async {
    final state = await open(tester);
    state.composer.clipboard = FixtureClipboard(
      PasteData(text: 'sourdough price\n' * 60),
    );
    await state.composer.paste();
    await tester.pumpAndSettle();
    await tabTo(tester, 'keep-text');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'composer');
  }, variant: macOS);

  // A finger leaves the box focused. A mouse takes it out, so Remove goes on
  // to Undo.
  for (final (kind, size, platform, afterRemove) in const [
    (
      PointerDeviceKind.touch,
      Size(360, 780),
      TargetPlatform.android,
      'composer',
    ),
    (
      PointerDeviceKind.mouse,
      Size(1280, 800),
      TargetPlatform.macOS,
      'undo-request',
    ),
  ]) {
    testWidgets('Quote and Remove work from the menu by ${kind.name}', (
      tester,
    ) async {
      final state = await open(tester, size: size);
      await tester.enterText(field, 'Price list');
      await tester.pump();
      await tester.tap(find.byKey(const Key('send')));
      await tester.pumpAndSettle();
      for (final entry in ['quote-0', 'remove-0']) {
        for (final key in ['more-0', entry]) {
          await tester.tap(find.byKey(Key(key)), kind: kind);
          await tester.pumpAndSettle();
        }
        expect(focused(), entry == 'quote-0' ? 'composer' : afterRemove);
      }
      expect(state.composer.text, 'Price list\n');
      expect(state.outbox.requests, isEmpty);
    }, variant: TargetPlatformVariant.only(platform));
  }

  testWidgets('the menu of a saved request works with the keyboard alone', (
    tester,
  ) async {
    final remove = find.byKey(const Key('remove-0'));
    final state = await open(tester);
    await tester.enterText(field, 'Price list');
    await tester.pump();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    await tester.enterText(field, 'half written');
    await tabTo(tester, 'more-0');
    await press(tester, LogicalKeyboardKey.enter);
    await press(tester, LogicalKeyboardKey.escape);
    expect(remove, findsNothing);
    expect(focused(), 'more-0');
    await press(tester, LogicalKeyboardKey.enter);
    // Nothing is chosen yet, so a second Enter does nothing.
    await press(tester, LogicalKeyboardKey.enter);
    expect(state.outbox.requests, hasLength(1));
    await tabTo(tester, 'remove-0');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'undo-request');
    expect(sent, hasLength(1));
  }, variant: macOS);

  testWidgets('Undo of a stopped request focuses its menu, so Enter sends and '
      'copies nothing', (tester) async {
    transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
    final state = await attach(tester, [batch[2]], words: 'Use this');
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    await tester.enterText(field, 'half written');
    await tabTo(tester, 'more-0');
    await press(tester, LogicalKeyboardKey.enter);
    await tabTo(tester, 'remove-0');
    await press(tester, LogicalKeyboardKey.enter);
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'more-0');
    await press(tester, LogicalKeyboardKey.enter);
    expect(transfer.attempts, hasLength(1));
    expect(sent, isEmpty);
    expect(state.composer.text, 'half written');
  }, variant: macOS);
  testWidgets('a tap on a phone never takes focus from the editor', (
    tester,
  ) async {
    final state = await open(tester, size: const Size(360, 780));
    await tester.enterText(field, 'Price list');
    await tester.pump();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    state.ingest(batch.sublist(0, 2));
    await tester.pumpAndSettle();
    await tester.showKeyboard(field);
    await tester.pumpAndSettle();
    final id = state.composer.files.first.id;
    for (final key in ['options-$id', 'remove', 'more-0', 'quote-0']) {
      await tester.ensureVisible(find.byKey(Key(key)));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(Key(key)));
      await tester.pumpAndSettle();
    }
    expect(state.composer.files, hasLength(1));
    expect(state.composer.text, 'Price list\n');
    expect(focused(), 'composer');
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));
}
