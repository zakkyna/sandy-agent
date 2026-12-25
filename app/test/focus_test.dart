import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/general.dart';
import 'package:sandy/outbox.dart';
import 'package:sandy/ports.dart';

import 'batch_data.dart';
import 'catalog_data.dart';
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

/// Where the first word of a request lies from the corner of its words.
const onWord = Offset(20, 10);

Future<void> doubleClick(WidgetTester tester, Finder words) async {
  for (var i = 0; i < 2; i++) {
    await tester.tapAt(
      tester.getTopLeft(words) + onWord,
      kind: PointerDeviceKind.mouse,
    );
    await tester.pump(const Duration(milliseconds: 50));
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
    await tabTo(
      tester,
      'act ${state.outbox.requests.single.key} ${saved(state).single.id}',
    );
    await press(tester, LogicalKeyboardKey.enter);
    await wait(tester);
    expect(
      focused(),
      'saved ${state.outbox.requests.single.key} ${saved(state).single.id}',
    );
    await press(tester, LogicalKeyboardKey.enter);
    expect(sent, isEmpty);
  }, variant: macOS);

  testWidgets('a second Enter after Send under a request sends no draft', (
    tester,
  ) async {
    var asked = 0;
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      onSend: (_) {
        asked++;
        return Completer<HostReply?>().future;
      },
    );
    state.outbox.add(
      {'clientMessageId': 'm'},
      const Content('Brought back'),
      send: false,
    );
    await tester.pumpAndSettle();
    await tester.enterText(field, 'half written');
    await tester.pumpAndSettle();
    await tabTo(tester, 'continue ${state.outbox.requests.single.key}');
    await press(tester, LogicalKeyboardKey.enter);
    expect(asked, 1);
    await press(tester, LogicalKeyboardKey.enter);
    expect(state.outbox.requests, hasLength(1));
    expect(state.composer.text, 'half written');
  }, variant: macOS);

  testWidgets('a second Enter after Send under a request removes no other', (
    tester,
  ) async {
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      onSend: (_) => Completer<HostReply?>().future,
    );
    for (final (id, words) in [('a', 'first'), ('b', 'second')]) {
      state.outbox.add({'clientMessageId': id}, Content(words), send: false);
    }
    await tester.pumpAndSettle();
    final key = state.outbox.requests.last.key;
    await tabTo(tester, 'continue $key');
    await press(tester, LogicalKeyboardKey.enter);
    await press(tester, LogicalKeyboardKey.enter);
    expect(state.outbox.requests, hasLength(2));
    expect(focused(), 'saved $key');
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
    expect(
      find.text('Sent, but no answer. It may have arrived'),
      findsOneWidget,
    );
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

  testWidgets('Quote by keyboard returns to the box, and the next Enter sends '
      'nothing', (tester) async {
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    final state = await open(tester);
    await tester.enterText(field, 'Price list');
    await tester.pump();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    await doubleClick(tester, find.byType(SelectableText));
    await tabTo(tester, 'quote ${state.outbox.requests.single.key}');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'composer');
    expect(state.composer.text, 'Price\n');
    await press(tester, LogicalKeyboardKey.enter);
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
    await tabTo(tester, 'remove $key');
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
      await tabTo(tester, 'act $key ${file.id}');
      await press(tester, LogicalKeyboardKey.enter);
    }

    await remove(second);
    expect(focused(), 'saved $key ${third.id}');
    await remove(third);
    expect(focused(), 'saved $key ${first.id}');
    await remove(first);
    // Nothing is missing any more, so the words go.
    await wait(tester);
    expect(focused(), 'edit $key');
    expect(sent, hasLength(1));
  }, variant: macOS);

  testWidgets('the same item in two requests has a row of its own in each', (
    tester,
  ) async {
    const menu = Ref.reference('skill', 'menu', '1', 'Menu layout');
    final state = await open(tester);
    for (final id in ['a', 'b']) {
      state.outbox.add(
        {'clientMessageId': id},
        Content('Words $id $placeholder', const [], const [menu]),
        send: false,
      );
    }
    state.revoke('menu', '1');
    await tester.pumpAndSettle();
    int tinted() => tester
        .widgetList<Material>(
          find.descendant(
            of: find.byKey(const Key('saved-menu')),
            matching: find.byType(Material),
          ),
        )
        .where((m) => m.shape is Border && m.color != Colors.transparent)
        .length;
    // One round with Tab passes both rows, one at a time.
    final rows = <String>[];
    for (var i = 0; i < 40; i++) {
      await press(tester, LogicalKeyboardKey.tab);
      if (tinted() > 0) {
        expect(tinted(), 1);
        if (rows.contains(focused())) break;
        rows.add(focused());
      }
    }
    expect(rows, hasLength(2));
    for (final request in [...state.outbox.requests]) {
      await tabTo(tester, 'act ${request.key} menu');
      await press(tester, LogicalKeyboardKey.enter);
      expect(request.content!.refs, isEmpty);
    }
  }, variant: macOS);

  testWidgets('a copy that ends leaves focus on its own row', (tester) async {
    transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
    final state = await attach(tester, [batch[2]], words: 'Use this');
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    final file = saved(state).single;
    final key = state.outbox.requests.single.key;
    await tester.enterText(field, 'half written');

    await tabTo(tester, 'act $key ${file.id}');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'saved $key ${file.id}', reason: 'after Stop');
    await press(tester, LogicalKeyboardKey.enter);
    expect(transfer.attempts, hasLength(1));

    await tabTo(tester, 'continue $key');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'saved $key ${file.id}', reason: 'after Continue');

    await tabTo(tester, 'act $key ${file.id}');
    transfer.late(
      TransferUpdate(
        transfer.attempts.last,
        'readable',
        digest: digestA,
        detail: 'all',
      ),
    );
    await tester.pumpAndSettle();
    expect(focused(), 'saved $key ${file.id}', reason: 'the copy ended');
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
    testWidgets('Quote and Remove work by ${kind.name}', (tester) async {
      tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
      final state = await open(tester, size: size);
      await tester.enterText(field, 'Price list');
      await tester.pump();
      await tester.tap(find.byKey(const Key('send')));
      await tester.pumpAndSettle();
      final words = find.byType(SelectableText);
      if (kind == PointerDeviceKind.touch) {
        await tester.longPressAt(tester.getTopLeft(words) + onWord);
        await tester.pumpAndSettle();
      } else {
        await doubleClick(tester, words);
      }
      for (final entry in ['quote-0', 'remove-0']) {
        await tester.tap(find.byKey(Key(entry)), kind: kind);
        await tester.pumpAndSettle();
        expect(focused(), entry == 'quote-0' ? 'composer' : afterRemove);
      }
      expect(state.composer.text, 'Price\n');
      expect(state.outbox.requests, isEmpty);
    }, variant: TargetPlatformVariant.only(platform));
  }

  testWidgets('Undo of a stopped request focuses Edit, so Enter sends and '
      'copies nothing', (tester) async {
    transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
    final state = await attach(tester, [batch[2]], words: 'Use this');
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    final key = state.outbox.requests.single.key;
    await tester.enterText(field, 'half written');
    await tabTo(tester, 'remove $key');
    await press(tester, LogicalKeyboardKey.enter);
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'edit $key');
    await press(tester, LogicalKeyboardKey.enter);
    expect(state.outbox.editing, isNotNull);
    await tabTo(tester, 'cancel-edit');
    await press(tester, LogicalKeyboardKey.enter);
    await press(tester, LogicalKeyboardKey.enter);
    expect(state.outbox.requests, hasLength(1));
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
    tester
        .widget<SelectableText>(find.byType(SelectableText))
        .onSelectionChanged!(
      const TextSelection(baseOffset: 0, extentOffset: 10),
      null,
    );
    await tester.pumpAndSettle();
    for (final key in ['options-$id', 'remove', 'quote-0']) {
      await tester.ensureVisible(find.byKey(Key(key)));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(Key(key)));
      await tester.pumpAndSettle();
    }
    expect(state.composer.files, hasLength(1));
    expect(state.composer.text, 'Price list\n');
    expect(focused(), 'composer');
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  Future<void> send(
    WidgetTester tester,
    GeneralScreenState state,
    String words, [
    List<IncomingFile> files = const [],
  ]) async {
    await tester.enterText(field, words);
    state.ingest(files);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('send')));
    await wait(tester);
  }

  List<String> words(GeneralScreenState s) => [
    for (final r in s.outbox.requests) r.content!.text,
  ];

  /// No computer, so every request stays.
  Future<GeneralScreenState> unwired(
    WidgetTester tester, {
    bool withPicker = true,
  }) {
    addTearDown(transfer.dispose);
    return pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(files: withPicker ? picker : null, transfer: transfer),
    );
  }

  Future<void> edit(WidgetTester tester, int index, String next) async {
    await tester.tap(find.byKey(Key('edit-$index')));
    await tester.pumpAndSettle();
    await tester.enterText(field, next);
  }

  testWidgets('a button of another request that leaves never leaves Enter to '
      'send the change', (tester) async {
    transfer.outcomes = {batch[2].name: const FixtureOutcome.failed('damaged')};
    final state = await unwired(tester, withPicker: false);
    await send(tester, state, 'A words', [batch[2]]);
    await send(tester, state, 'B words');
    await edit(tester, 1, 'B half cha');
    await tabTo(
      tester,
      'act ${state.outbox.requests.first.key} ${state.outbox.requests.first.files.single.id}',
    );
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'composer');
    await press(tester, LogicalKeyboardKey.enter);
    expect(state.outbox.editing, isNotNull);
    expect(words(state).last, 'B words');
  }, variant: macOS);

  testWidgets('Undo while another request is changed never leaves Enter to '
      'send the change', (tester) async {
    final state = await unwired(tester);
    await send(tester, state, 'A words');
    await send(tester, state, 'B words');
    state.outbox.remove(state.outbox.requests.first.key);
    await tester.pumpAndSettle();
    await edit(tester, 0, 'B half cha');
    await tabTo(tester, 'undo-request');
    await press(tester, LogicalKeyboardKey.enter);
    await press(tester, LogicalKeyboardKey.enter);
    expect(state.outbox.editing, isNotNull);
    expect(words(state), ['A words', 'B words']);
  }, variant: macOS);

  testWidgets('a request that leaves after its last file is removed keeps '
      'Enter from sending the draft', (tester) async {
    transfer.outcomes = {batch[2].name: const FixtureOutcome.failed('damaged')};
    addTearDown(transfer.dispose);
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(transfer: transfer),
      onSend: (frozen) {
        sent.add(frozen);
        return Completer<HostReply?>().future;
      },
    );
    await send(tester, state, 'Check', [batch[2]]);
    await tester.enterText(field, 'half written');
    await tabTo(
      tester,
      'act ${state.outbox.requests.single.key} ${saved(state).single.id}',
    );
    await press(tester, LogicalKeyboardKey.enter);
    await press(tester, LogicalKeyboardKey.enter);
    expect(sent, hasLength(1));
    expect(state.composer.text, 'half written');
  }, variant: macOS);

  testWidgets('an Edit that leaves on news never leaves Enter to remove '
      'another request', (tester) async {
    final answer = Completer<HostReply?>();
    var asked = 0;
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      onSend: (_) => switch (++asked) {
        1 => Future.value(const OverviewReply('view', '1')),
        2 => answer.future,
        _ => Completer<HostReply?>().future,
      },
    );
    for (final text in ['first', 'second', 'third']) {
      await send(tester, state, text);
    }
    final key = state.outbox.requests.last.key;
    await tabTo(tester, 'edit $key');
    answer.complete(const OverviewReply('view', '1'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('edit-2')), findsNothing);
    await press(tester, LogicalKeyboardKey.enter);
    expect(words(state), ['first', 'second', 'third']);
    expect(state.outbox.editing, isNull);
    expect(focused(), 'saved $key');
  }, variant: macOS);

  for (final control in ['edit', 'remove']) {
    testWidgets('$control leaving by itself keeps Enter from sending the '
        'draft', (tester) async {
      transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
      addTearDown(transfer.dispose);
      var asked = 0;
      final state = await pumpApp(
        tester,
        DraftStore(tempDir()),
        ports: Ports(transfer: transfer),
        onSend: (frozen) {
          sent.add(frozen);
          return ++asked == 1
              ? Future.value(const OverviewReply('view', '1'))
              : Completer<HostReply?>().future;
        },
      );
      await send(tester, state, 'first', [batch[2]]);
      await send(tester, state, 'second');
      await tester.enterText(field, 'half written');
      final name = '$control ${state.outbox.requests.last.key}';
      // Backwards, so the editor is the control held before these two.
      await tester.sendKeyDownEvent(LogicalKeyboardKey.shift);
      await tabTo(tester, name);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.shift);
      transfer.late(
        TransferUpdate(
          transfer.attempts.last,
          'readable',
          digest: digestA,
          detail: 'all',
        ),
      );
      await tester.pumpAndSettle();
      await press(tester, LogicalKeyboardKey.enter);
      expect(sent, hasLength(2));
      expect(state.composer.text, 'half written');
    }, variant: macOS);
  }

  for (final how in ['Send', 'Cancel', 'a click on Cancel']) {
    testWidgets('a second Enter after $how on a change sends nothing', (
      tester,
    ) async {
      final state = await unwired(tester);
      await send(tester, state, 'A words');
      await tester.enterText(field, 'other half');
      await tester.pumpAndSettle();
      await edit(tester, 0, 'A changed');
      if (how == 'Send') {
        await press(tester, LogicalKeyboardKey.enter);
      } else if (how == 'Cancel') {
        await tabTo(tester, 'cancel-edit');
        await press(tester, LogicalKeyboardKey.enter);
      } else {
        await tester.tap(
          find.byKey(const Key('cancel-edit')),
          kind: PointerDeviceKind.mouse,
        );
        await tester.pumpAndSettle();
      }
      expect(state.composer.text, 'other half');
      await press(tester, LogicalKeyboardKey.enter);
      expect(words(state), [how == 'Send' ? 'A changed' : 'A words']);
      // The next one is meant.
      await press(tester, LogicalKeyboardKey.enter);
      expect(words(state), hasLength(2));
    }, variant: macOS);
  }

  testWidgets('a second Enter after cancelling a reply sends nothing', (
    tester,
  ) async {
    final state = await unwired(tester);
    await tester.enterText(field, 'channel half');
    await tester.pumpAndSettle();
    state.setReplyTarget('m1', 'Price');
    await tester.pumpAndSettle();
    await tester.tap(
      find.byKey(const Key('cancel-reply')),
      kind: PointerDeviceKind.mouse,
    );
    await tester.pumpAndSettle();
    await press(tester, LogicalKeyboardKey.enter);
    expect(state.composer.text, 'channel half');
    expect(state.outbox.requests, isEmpty);
  }, variant: macOS);

  testWidgets('removing a skill that is gone keeps the next Enter from '
      'sending', (tester) async {
    addTearDown(transfer.dispose);
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(catalog: FixtureCatalog(bakerySnapshot)),
    );
    state.composer.load(
      const Content('Use $placeholder here', [], [
        Ref.reference('skill', 'gone', '1', 'Old layout'),
      ]),
    );
    await tester.pumpAndSettle();
    await tabTo(tester, 'remove-item');
    await press(tester, LogicalKeyboardKey.enter);
    expect(focused(), 'composer');
    await press(tester, LogicalKeyboardKey.enter);
    expect(state.outbox.requests, isEmpty);
  }, variant: macOS);
}
