import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/general.dart';
import 'package:sandy/ports.dart';

import 'batch_data.dart';
import 'support.dart';

const macOS = TargetPlatformVariant({TargetPlatform.macOS});
final field = find.byKey(const Key('composer'));
final sendButton = find.byKey(const Key('send'));

List<String> names(GeneralScreenState s) => [
  for (final f in s.composer.files) f.label,
];

/// Lets the fixture's timers run through every step.
Future<void> copy(WidgetTester tester) async {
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
    picker = FixtureFiles(batch.take(2).toList());
    transfer = FixtureTransfer(outcomes: {...batchOutcomes});
    sent = [];
  });

  Future<GeneralScreenState> open(
    WidgetTester tester, {
    Directory? dir,
    FixtureClipboard? clipboard,
    Size size = const Size(1280, 800),
  }) {
    addTearDown(transfer.dispose);
    return pumpApp(
      tester,
      DraftStore(dir ?? tempDir()),
      size: size,
      ports: Ports(
        files: picker,
        transfer: transfer,
        clipboard: clipboard ?? FixtureClipboard(),
      ),
      onSend: (frozen) async {
        sent.add(frozen);
        return null;
      },
    );
  }

  testWidgets('drop, paste and browse each add an item once, in order', (
    tester,
  ) async {
    final clipboard = FixtureClipboard(
      PasteData(text: 'caption', files: [batch[9], batch[9]]),
    );
    final state = await open(tester, clipboard: clipboard);
    picker.drop(batch.sublist(2, 4));
    await state.composer.paste();
    await tester.tap(find.byKey(const Key('add')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('menu-files')));
    await tester.pumpAndSettle();

    expect(names(state), [
      'NOTES',
      'oven.bin',
      'price-tag.jpg',
      'prices.xlsx',
      'prices.xlsx',
    ]);
    expect(state.composer.text, 'caption');
    // Two files of one name stay two.
    expect({for (final f in state.composer.files) f.id}, hasLength(5));
    expect(find.text('18.0 KB, Attached here'), findsOneWidget);
    expect(find.text('20.0 KB, Attached here'), findsOneWidget);
    expect(transfer.started, isEmpty, reason: 'nothing leaves before Send');
  });

  testWidgets('a mixed batch moves nothing while its items fail alone', (
    tester,
  ) async {
    final state = await open(tester);
    await tester.enterText(field, 'Check these prices');
    state.composer.selection = const TextSelection.collapsed(offset: 5);
    await tester.pumpAndSettle();
    final editorAt = tester.getRect(field);
    final sendAt = tester.getRect(sendButton);

    picker.drop(batch);
    await tester.pumpAndSettle();
    expect(state.composer.files, hasLength(12));
    expect(tester.getRect(field), editorAt, reason: 'adding files');
    expect(tester.getRect(sendButton), sendAt);
    expect(find.textContaining('Studio Mac (example)'), findsWidgets);

    await tester.tap(sendButton);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(tester.getRect(field), editorAt, reason: 'copying');
    await copy(tester);

    expect(
      [for (final f in state.composer.files) f.state],
      [
        'readable', 'readable', 'readable', 'readable', //
        'failed', 'failed', 'failed', 'available', //
        'readable', 'readable', 'transferring', 'failed',
      ],
    );
    expect(tester.getRect(field), editorAt, reason: 'failures');
    expect(tester.getRect(sendButton), sendAt);
    expect(state.composer.text, 'Check these prices');
    expect(state.composer.selection, const TextSelection.collapsed(offset: 5));
    expect(sent, isEmpty, reason: 'never a silent subset');
  });

  testWidgets('Send holds, names each item and offers a next step', (
    tester,
  ) async {
    final state = await open(tester);
    transfer.outcomes = {
      'invoice.pdf': const FixtureOutcome.failed('damaged'),
      'totals.py': const FixtureOutcome.failed('interrupted'),
    };
    await tester.enterText(field, 'Check these');
    picker.drop([batch[0], batch[5], batch[11]]);
    await tester.pumpAndSettle();
    await tester.tap(sendButton);
    await copy(tester);

    expect(sent, isEmpty);
    expect(find.text('Not sent yet'), findsOneWidget);
    expect(find.text('invoice.pdf: Damaged file'), findsOneWidget);
    expect(find.text('totals.py: Copy stopped'), findsOneWidget);
    final invoice = state.composer.files[1].id;
    final script = state.composer.files[2].id;
    for (final key in [
      'held-replace-$invoice',
      'held-remove-$invoice',
      'held-retry-$script',
      'held-cancel',
    ]) {
      expect(find.byKey(Key(key)), findsOneWidget, reason: key);
    }
    expect(find.byKey(Key('held-retry-$invoice')), findsNothing);

    // Replacing changes the request, so it waits for another Send.
    picker.next = [const IncomingFile('invoice-2.pdf', 900, '/mail/2.pdf')];
    await tester.tap(find.byKey(Key('held-replace-$invoice')));
    await tester.pumpAndSettle();
    expect(names(state), ['prices.xlsx', 'invoice-2.pdf', 'totals.py']);
    expect(find.text('Not sent yet'), findsNothing);

    // Retrying keeps it held, and it goes once everything is there.
    transfer.outcomes = {};
    await tester.tap(sendButton);
    await copy(tester);
    expect(sent, isEmpty);
    await tester.tap(find.byKey(Key('held-retry-$script')));
    await copy(tester);
    expect(sent, hasLength(1));
    final parts = sent.single['parts']! as List;
    expect(
      [for (final p in parts) (p as Map)['name'] ?? p['text']],
      ['Check these', 'prices.xlsx', 'invoice-2.pdf', 'totals.py'],
    );
    expect((parts[1] as Map).keys, [
      'kind',
      'itemId',
      'name',
      'version',
      'digest',
    ]);
    expect(state.composer.files, isEmpty);
  });

  testWidgets('Cancel stops the copies; editing releases a held request', (
    tester,
  ) async {
    final state = await open(tester);
    transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
    picker.drop([batch[2]]);
    await tester.pumpAndSettle();
    await tester.tap(sendButton);
    await copy(tester);
    await tester.tap(find.byKey(const Key('held-cancel')));
    await tester.pumpAndSettle();
    expect(find.text('Not sent yet'), findsNothing);
    expect(transfer.cancelled, [state.composer.files.single.id]);
    expect(state.composer.files.single.state, 'attached');

    transfer.outcomes = {};
    await tester.tap(sendButton);
    await tester.pump(const Duration(milliseconds: 100));
    await tester.enterText(field, 'also this');
    await copy(tester);
    expect(state.composer.files.single.ready, isTrue);
    expect(sent, isEmpty, reason: 'the request changed after Send');
  });

  testWidgets('remove, undo and restart keep order and state', (tester) async {
    final dir = tempDir();
    var state = await open(tester, dir: dir);
    picker.drop(batch.take(3).toList());
    await tester.pumpAndSettle();
    final second = state.composer.files[1].id;
    await tester.tap(find.byKey(Key('options-$second')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('remove')));
    await tester.pumpAndSettle();
    expect(names(state), ['prices.xlsx', 'NOTES']);
    expect(find.text('Removed prices.xlsx'), findsOneWidget);
    await tester.tap(find.byKey(const Key('undo-remove')));
    await tester.pumpAndSettle();
    expect(state.composer.files[1].id, second);

    await tester.tap(sendButton);
    await copy(tester);
    expect(sent, hasLength(1));
    picker.drop([batch[10]]);
    await tester.pumpAndSettle();
    final id = state.composer.files.single.id;
    state = await restart(tester, dir);
    expect(state.composer.files.single.id, id);
    expect(state.composer.files.single.label, 'voice-note.m4a');
  });

  /// One attached file, named inside the sentence, whose copy ends as given.
  Future<GeneralScreenState> inSentence(
    WidgetTester tester,
    FixtureOutcome outcome,
  ) async {
    transfer.outcomes = {'NOTES': outcome};
    final state = await open(tester);
    picker.drop([batch[2]]);
    await tester.enterText(field, 'Use  today');
    state.composer.placeFile(state.composer.files.single.id, 4, 4);
    await tester.pumpAndSettle();
    await tester.tap(sendButton);
    await copy(tester);
    return state;
  }

  testWidgets('a failed file in the sentence can be removed or replaced', (
    tester,
  ) async {
    final state = await inSentence(
      tester,
      const FixtureOutcome.failed('damaged'),
    );
    var id = state.composer.refs.single.id;
    picker.next = [batch[0]];
    await tester.tap(find.byKey(Key('held-replace-$id')));
    await tester.pumpAndSettle();
    expect(state.composer.refs.single.label, 'prices.xlsx');
    expect(state.composer.text, 'Use \uFFFC today');

    transfer.outcomes = {'prices.xlsx': const FixtureOutcome.failed('damaged')};
    await tester.tap(sendButton);
    await copy(tester);
    id = state.composer.refs.single.id;
    await tester.tap(find.byKey(Key('held-remove-$id')));
    await tester.pumpAndSettle();
    expect(state.composer.refs, isEmpty);
    expect(state.composer.text, 'Use  today');
    await tester.tap(find.byKey(const Key('undo-remove')));
    await tester.pumpAndSettle();
    expect(names(state), ['prices.xlsx'], reason: 'the file is not lost');
    await tester.tap(field);
    transfer.outcomes = {};
    state.composer.removeFile(id);
    await tester.pumpAndSettle();
    await tester.tap(sendButton);
    await copy(tester);
    expect(sent, hasLength(1));
  }, variant: macOS);

  testWidgets('undo brings a removed copy back as one still to be copied', (
    tester,
  ) async {
    transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
    final state = await open(tester);
    picker.drop([batch[2]]);
    await tester.enterText(field, 'Use this');
    await tester.tap(sendButton);
    await copy(tester);
    final id = state.composer.files.single.id;
    expect(state.composer.files.single.state, 'transferring');
    await tester.tap(find.byKey(Key('options-$id')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('remove')));
    await tester.pumpAndSettle();
    expect(transfer.cancelled, [id]);
    state.composer.undo();
    await tester.pumpAndSettle();
    expect(state.composer.files.single.state, 'attached');
    transfer.outcomes = {};
    await tester.tap(sendButton);
    await copy(tester);
    expect(sent, hasLength(1));
  }, variant: macOS);

  testWidgets('deleting a file from the sentence stops its copy', (
    tester,
  ) async {
    final state = await inSentence(tester, const FixtureOutcome.stuck());
    final id = state.composer.refs.single.id;
    state.composer.replaceRange(4, 5, const Content());
    await tester.pumpAndSettle();
    expect(transfer.cancelled, [id]);
    state.composer.undo();
    await tester.pumpAndSettle();
    expect(state.composer.refs.single.state, 'attached');
  }, variant: macOS);

  testWidgets('a file cut while it copies can be pasted and sent', (
    tester,
  ) async {
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (_) async => null,
    );
    final clipboard = FixtureClipboard();
    transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
    final state = await open(tester, clipboard: clipboard);
    picker.drop([batch[2]]);
    await tester.enterText(field, 'Use  today');
    state.composer.placeFile(state.composer.files.single.id, 4, 4);
    await tester.pumpAndSettle();
    await tester.tap(sendButton);
    await copy(tester);
    final id = state.composer.refs.single.id;
    state.composer.selection = const TextSelection(
      baseOffset: 4,
      extentOffset: 5,
    );
    await state.composer.copy(cut: true);
    await tester.pumpAndSettle();
    expect(transfer.cancelled, [id]);
    clipboard.data = const PasteData(text: 'NOTES');
    await state.composer.paste();
    await tester.pumpAndSettle();
    expect(state.composer.refs.single.id, id);
    expect(state.composer.refs.single.state, 'attached');
    transfer.outcomes = {};
    await tester.tap(sendButton);
    await copy(tester);
    expect(sent, hasLength(1));
  }, variant: macOS);

  testWidgets('keyboard undo and the notice bring a removed file back once', (
    tester,
  ) async {
    final state = await open(tester);
    picker.drop(batch.sublist(2, 4));
    await tester.pumpAndSettle();
    final id = state.composer.files.first.id;
    await tester.tap(find.byKey(Key('options-$id')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('remove')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('undo-remove')), findsOneWidget);
    state.composer.undo();
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('undo-remove')), findsNothing);
    expect(names(state), ['NOTES', 'oven.bin']);
  }, variant: macOS);

  /// Puts one file in a long sentence, selects all of it and copies it.
  Future<(GeneralScreenState, String)> longCopy(
    WidgetTester tester, {
    required bool cut,
  }) async {
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (_) async => null,
    );
    final clipboard = FixtureClipboard();
    final state = await open(tester, clipboard: clipboard);
    picker.drop([batch[2]]);
    final words = 'price \n' * 60;
    await tester.enterText(field, words);
    final id = state.composer.files.single.id;
    state.composer.placeFile(id, 6, 6);
    await tester.pumpAndSettle();
    state.composer.selection = TextSelection(
      baseOffset: 0,
      extentOffset: state.composer.text.length,
    );
    await state.composer.copy(cut: cut);
    await tester.pumpAndSettle();
    clipboard.data = PasteData(text: words.replaceRange(6, 6, 'NOTES'));
    if (!cut) {
      state.composer.selection = TextSelection.collapsed(
        offset: state.composer.text.length,
      );
    }
    await state.composer.paste();
    await tester.pumpAndSettle();
    return (state, id);
  }

  testWidgets('a long paste with a file in it is not folded out of sight', (
    tester,
  ) async {
    final (state, id) = await longCopy(tester, cut: true);
    expect(state.composer.refs.single.id, id);
    expect(find.byKey(const Key('fold')), findsNothing);
    await tester.tap(sendButton);
    await copy(tester);
    final files = [
      for (final part in sent.single['parts']! as List)
        if ((part as Map)['kind'] == 'attachment') part,
    ];
    expect(files.single['digest'], isNotNull);
  }, variant: macOS);

  testWidgets('a file pasted a second time is a file of its own', (
    tester,
  ) async {
    final (state, id) = await longCopy(tester, cut: false);
    expect(state.composer.refs.first.id, id);
    expect(state.composer.refs.last.id, isNot(id));
    await tester.tap(sendButton);
    await copy(tester);
    final files = {
      for (final part in sent.single['parts']! as List)
        if ((part as Map)['kind'] == 'attachment') part['itemId'],
    };
    expect(files, hasLength(2));
  }, variant: macOS);

  testWidgets('late news about a stopped copy changes nothing', (tester) async {
    transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
    final state = await open(tester);
    picker.drop([batch[2]]);
    await tester.enterText(field, 'Use this');
    await tester.tap(sendButton);
    await copy(tester);
    final id = state.composer.files.single.id;
    state.composer.removeFile(id);
    await tester.pumpAndSettle();
    state.composer.undo();
    transfer.late(TransferUpdate(id, 'transferring', progress: .9));
    await tester.pumpAndSettle();
    expect(state.composer.files.single.state, 'attached');
    transfer.outcomes = {};
    await tester.tap(sendButton);
    await copy(tester);
    expect(sent, hasLength(1));
  }, variant: macOS);

  testWidgets('files reorder by drag and by keyboard', (tester) async {
    final state = await open(tester);
    picker.drop(batch.sublist(2, 5));
    await tester.pumpAndSettle();
    final handles = find.byIcon(Icons.drag_handle);
    final drag = await tester.startGesture(tester.getCenter(handles.first));
    await tester.pump(const Duration(milliseconds: 100));
    for (var i = 0; i < 5; i++) {
      await drag.moveBy(const Offset(0, 24));
      await tester.pump(const Duration(milliseconds: 50));
    }
    await drag.up();
    await tester.pumpAndSettle();
    expect(names(state), ['oven.bin', 'market-day.mp4', 'NOTES']);

    // Tab into the list, then move the focused row up with Alt.
    final last = state.composer.files.last.id;
    for (var i = 0; i < 40; i++) {
      final focus = FocusManager.instance.primaryFocus?.debugLabel;
      if (focus == 'file $last') break;
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pump();
    }
    expect(FocusManager.instance.primaryFocus?.debugLabel, 'file $last');
    await tester.sendKeyDownEvent(LogicalKeyboardKey.altLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await tester.pumpAndSettle();
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.altLeft);
    await tester.pumpAndSettle();
    expect(names(state), ['NOTES', 'oven.bin', 'market-day.mp4']);
    await tester.sendKeyEvent(LogicalKeyboardKey.delete);
    await tester.pumpAndSettle();
    expect(names(state), ['oven.bin', 'market-day.mp4']);
  }, variant: macOS);

  testWidgets('without a file source nothing claims to attach', (tester) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    await tester.tap(find.byKey(const Key('add')));
    await tester.pumpAndSettle();
    expect(find.text('Adding files is not available yet.'), findsOneWidget);
    expect(find.text('Dictate'), findsNothing);
    expect(find.byKey(const Key('mic')), findsNothing);
    expect(state.composer.files, isEmpty);
  });
}
