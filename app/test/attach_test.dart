import 'dart:async';
import 'dart:io';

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

/// The files of the saved request [index], in the order of their rows.
List<Ref> saved(GeneralScreenState s, [int index = 0]) =>
    SavedRequest(s.widget.store.outbox()[index]).files;

Finder byId(String key) => find.byKey(Key(key));

/// What the row of a saved file says under its name.
String stateOf(WidgetTester tester, Ref file) => tester
    .widgetList<Text>(
      find.descendant(
        of: byId('saved-${file.id}'),
        matching: find.byType(Text),
      ),
    )
    .map((t) => t.data!)
    .elementAt(1);

Future<void> press(WidgetTester tester, String key) async {
  await tester.ensureVisible(byId(key));
  await tester.pumpAndSettle();
  await tester.tap(byId(key));
  await tester.pumpAndSettle();
}

/// A picker that answers when the test says so.
class SlowFiles implements FileSource {
  final answer = Completer<List<IncomingFile>>();
  final _drops = StreamController<List<IncomingFile>>.broadcast(sync: true);
  @override
  Future<List<IncomingFile>> browse({bool pictures = false}) => answer.future;
  @override
  Stream<List<IncomingFile>> get drops => _drops.stream;
  @override
  Stream<int> get over => const Stream.empty();
  void drop(List<IncomingFile> files) => _drops.add(files);
}

/// The program on the computer the screen is on.
class OwnTransfer extends ManualTransfer {
  @override
  String get computer => thisComputer;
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
    Capture? capture,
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
        capture: capture,
      ),
      onSend: (frozen) async {
        sent.add(frozen);
        return const ChatReply('1');
      },
    );
  }

  testWidgets(
    'Send frees the composer at once and the request shows its files',
    (tester) async {
      final dir = tempDir();
      final state = await open(tester, dir: dir);
      transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
      await tester.enterText(field, 'Use this');
      picker.drop([batch[2]]);
      await tester.pumpAndSettle();
      await tester.tap(sendButton);
      await tester.pump();
      expect(state.composer.text, isEmpty);
      expect(FocusManager.instance.primaryFocus?.debugLabel, 'composer');
      expect(DraftStore(dir).outbox(), hasLength(1));
      expect(stateOf(tester, saved(state).single), contains('Sending'));
      await tester.enterText(field, 'next');
      final selection = state.composer.selection;
      transfer.late(
        TransferUpdate(
          transfer.attempts.single,
          'readable',
          digest: digestA,
          detail: 'all',
        ),
      );
      await tester.pumpAndSettle();
      expect(sent, hasLength(1));
      expect(state.composer.text, 'next');
      expect(state.composer.selection, selection);
    },
  );

  testWidgets('a request that goes later leaves the link dialog alone', (
    tester,
  ) async {
    final state = await open(tester);
    await tester.enterText(field, 'see our shop page');
    picker.drop([batch[2]]);
    await tester.pumpAndSettle();
    await tester.tap(sendButton);
    await tester.pump();
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyK);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    await copy(tester);
    await tester.enterText(byId('link-url'), 'shop.example');
    await tester.tap(byId('link-add'));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(state.composer.text, contains('shop.example'));
    expect(sent, hasLength(1));
  }, variant: macOS);

  testWidgets('a request that goes later leaves the open sheet alone', (
    tester,
  ) async {
    transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
    // With capture there is more than files to add, so the plus opens a sheet.
    final state = await open(
      tester,
      size: const Size(360, 780),
      capture: FixtureCapture(),
    );
    await tester.enterText(field, 'check');
    picker.drop([batch[2]]);
    await tester.pumpAndSettle();
    await tester.tap(sendButton);
    await copy(tester);
    await tester.tap(byId('add'));
    await tester.pumpAndSettle();
    await tester.tap(byId('menu-search'));
    await tester.pumpAndSettle();
    transfer.late(
      TransferUpdate(transfer.attempts.single, 'readable', digest: digestA),
    );
    await tester.pumpAndSettle();
    expect(sent, hasLength(1));
    tester.testTextInput.enterText('fil');
    await tester.pumpAndSettle();
    expect(state.composer.text, isEmpty);
    final search = find.descendant(
      of: byId('menu-search'),
      matching: find.byType(EditableText),
    );
    expect(tester.widget<EditableText>(search).controller.text, 'fil');
  });

  testWidgets('a visit to a reply draft does not stop a request', (
    tester,
  ) async {
    final state = await open(tester);
    await tester.enterText(field, 'Check these prices');
    picker.drop([batch[2]]);
    await tester.pumpAndSettle();
    await tester.tap(sendButton);
    state.setReplyTarget('m1', 'Friday menu');
    state.setReplyTarget(null);
    await copy(tester);
    expect(sent, hasLength(1));
  });

  testWidgets('a picked file is never dropped', (tester) async {
    final files = SlowFiles();
    addTearDown(transfer.dispose);
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(files: files, transfer: transfer),
    );
    files.drop([batch[2]]);
    await tester.pumpAndSettle();
    final id = state.composer.files.single.id;
    await tester.tap(byId('options-$id'));
    await tester.pumpAndSettle();
    await tester.tap(byId('replace'));
    await tester.pumpAndSettle();
    state.send();
    await tester.pump();
    files.answer.complete([batch[3]]);
    await copy(tester);
    expect(names(state), ['oven.bin']);
    expect([for (final f in saved(state)) f.label], ['NOTES']);
  });

  // Use: files added where the program runs on the same computer, and where it
  // runs on another one.
  testWidgets('under the files stands what happens to them at Send', (
    tester,
  ) async {
    for (final (language, transfer, line) in [
      ('en-US', OwnTransfer(), 'Sandy reads them after you press Send'),
      ('id-ID', OwnTransfer(), 'Sandy membacanya setelah Anda menekan Kirim'),
      ('en-US', ManualTransfer(), 'These go to Test computer when you send'),
      (
        'id-ID',
        ManualTransfer(),
        'Dikirim ke Test computer saat Anda menekan Kirim',
      ),
    ]) {
      await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: [language],
        ports: Ports(
          files: FixtureFiles(batch.take(2).toList()),
          transfer: transfer,
        ),
      );
      await press(tester, 'add');
      expect(find.textContaining(line), findsOneWidget, reason: line);
    }
  });

  // Use: one price list attached to a request.
  testWidgets('one attached file is its name and a button to remove it', (
    tester,
  ) async {
    const list = IncomingFile('warung.csv', 300, '/warung.csv');
    const other = IncomingFile('laundry.csv', 2 * 1024 * 1024, '/laundry.csv');
    final files = FixtureFiles([list]);
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['id-ID'],
      ports: Ports(files: files, transfer: ManualTransfer()),
    );
    // With nothing else to add, the press opens the file window itself.
    await press(tester, 'add');
    expect(find.text('warung.csv'), findsOneWidget);
    for (final gone in ['1', 'Geser', 'Terlampir di sini']) {
      expect(find.text(gone), findsNothing, reason: gone);
    }
    expect(find.textContaining('300 B'), findsNothing);
    expect(find.textContaining('Dikirim ke'), findsNothing);
    expect(find.byType(ReorderableDragStartListener), findsNothing);
    expect(find.text('Hapus'), findsOneWidget);

    // From two files on they are numbered and can be put in order.
    files.drop([other]);
    await tester.pumpAndSettle();
    expect(find.text('1'), findsOneWidget);
    expect(find.text('2'), findsOneWidget);
    expect(find.byType(ReorderableDragStartListener), findsNWidgets(2));
    expect(find.text('2,0 MB'), findsOneWidget);

    await press(tester, 'remove-${state.composer.files.first.id}');
    expect(names(state), ['laundry.csv']);
  });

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
    // A small size and being attached are not told.
    expect(find.textContaining('KB'), findsNothing);
    expect(find.textContaining('Attached'), findsNothing);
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
    final sentEditorAt = tester.getRect(field);
    final sentSendAt = tester.getRect(sendButton);
    await tester.pump(const Duration(milliseconds: 100));
    expect(tester.getRect(field), sentEditorAt, reason: 'copying');
    await copy(tester);

    expect(
      [for (final f in saved(state)) stateOf(tester, f)],
      [
        '18.0 KB, Read all of it',
        '20.0 KB, Read all of it',
        '912 B, Read all of it',
        '4.0 KB, Kept, no reader available',
        'Too large to send',
        'Damaged file',
        'Password protected',
        '30.0 KB, On Studio Mac (example)',
        '500.0 KB, Text only, charts skipped',
        '240.0 KB, Read all of it',
        '62.5 KB, Sending to Studio Mac (example), 60%',
        'Sending stopped',
      ],
    );
    expect(tester.getRect(field), sentEditorAt, reason: 'failures');
    expect(tester.getRect(sendButton), sentSendAt);
    expect(sent, isEmpty, reason: 'never a silent subset');
  });

  testWidgets('a failed file offers a next step in its row', (tester) async {
    final state = await open(tester);
    transfer.outcomes = {
      'invoice.pdf': const FixtureOutcome.failed('damaged'),
      'totals.py': const FixtureOutcome.failed('interrupted'),
      'old-books.zip': const FixtureOutcome.failed('locked'),
    };
    await tester.enterText(field, 'Check these');
    picker.drop([batch[0], batch[5], batch[11], batch[6]]);
    await tester.pumpAndSettle();
    await tester.tap(sendButton);
    await copy(tester);

    expect(sent, isEmpty);
    expect(find.text('Not sent. 3 files need you'), findsOneWidget);
    final [_, invoice, script, books] = saved(state);
    expect(byId('replace-${invoice.id}'), findsOneWidget);
    expect(byId('retry-${invoice.id}'), findsNothing);
    expect(byId('retry-${script.id}'), findsOneWidget);

    await press(tester, 'file-more-${books.id}');
    await press(tester, 'remove-file-${books.id}');
    expect(find.text('old-books.zip'), findsNothing);

    picker.next = [const IncomingFile('invoice-2.pdf', 900, '/mail/2.pdf')];
    await press(tester, 'replace-${invoice.id}');
    await copy(tester);
    expect(find.text('Not sent. 1 file needs you'), findsOneWidget);
    expect(sent, isEmpty);

    transfer.outcomes = {};
    await press(tester, 'retry-${script.id}');
    await copy(tester);
    expect(sent, hasLength(1));
    final parts = sent.single['parts']! as List;
    expect(
      [for (final p in parts) (p as Map)['name'] ?? p['text']],
      ['Check these', 'prices.xlsx', 'invoice-2.pdf', 'totals.py'],
    );
    for (final part in parts.skip(1)) {
      expect((part as Map).keys, [
        'kind',
        'itemId',
        'name',
        'version',
        'digest',
      ]);
    }
    expect(state.composer.files, isEmpty);
  });

  testWidgets('Stop, then Continue, sends the request once', (tester) async {
    final state = await open(tester);
    transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
    picker.drop([batch[2]]);
    await tester.pumpAndSettle();
    await tester.tap(sendButton);
    await copy(tester);
    final file = saved(state).single;
    await press(tester, 'stop-${file.id}');
    expect(transfer.cancelled, [transfer.attempts.single]);
    expect(find.text('Not sent yet. Sending the file stopped'), findsOneWidget);
    // The line under the card says it; the file does not say it again.
    expect(find.textContaining('Not sent yet'), findsOneWidget);
    expect(find.textContaining('912 B'), findsNothing);

    transfer.outcomes = {};
    await press(tester, 'continue-0');
    await copy(tester);
    expect(sent, hasLength(1));
    await copy(tester);
    expect(sent, hasLength(1));
  });

  testWidgets('remove, undo and restart keep order and state', (tester) async {
    final dir = tempDir();
    var state = await open(tester, dir: dir);
    picker.drop(batch.take(3).toList());
    await tester.pumpAndSettle();
    final second = state.composer.files[1].id;
    await tester.tap(find.byKey(Key('remove-$second')));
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
    picker.next = [batch[0]];
    await press(tester, 'replace-${saved(state).single.id}');
    await copy(tester);
    expect(sent, hasLength(1));
    expect(
      [
        for (final p in sent.single['parts']! as List)
          (p as Map)['name'] ?? p['text'],
      ],
      ['Use ', 'prices.xlsx', ' today'],
    );

    transfer.outcomes = {'NOTES': const FixtureOutcome.failed('damaged')};
    await tester.enterText(field, 'Use  today');
    picker.drop([batch[2]]);
    await tester.pumpAndSettle();
    state.composer.placeFile(state.composer.files.single.id, 4, 4);
    await tester.pumpAndSettle();
    await tester.tap(sendButton);
    await copy(tester);
    final id = saved(state, 1).single.id;
    await press(tester, 'file-more-$id');
    await press(tester, 'remove-file-$id');
    await copy(tester);
    expect(sent, hasLength(2));
    expect(
      [for (final p in sent.last['parts']! as List) (p as Map)['text']],
      ['Use  today'],
    );
  }, variant: macOS);

  testWidgets('a file that was cut can be pasted and sent', (tester) async {
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (_) async => null,
    );
    final clipboard = FixtureClipboard();
    final state = await open(tester, clipboard: clipboard);
    picker.drop([batch[2]]);
    await tester.enterText(field, 'Use  today');
    state.composer.placeFile(state.composer.files.single.id, 4, 4);
    await tester.pumpAndSettle();
    final id = state.composer.refs.single.id;
    state.composer.selection = const TextSelection(
      baseOffset: 4,
      extentOffset: 5,
    );
    await state.composer.copy(cut: true);
    await tester.pumpAndSettle();
    clipboard.data = const PasteData(text: 'NOTES');
    await state.composer.paste();
    await tester.pumpAndSettle();
    expect(state.composer.refs.single.id, id);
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
    await tester.tap(find.byKey(Key('remove-$id')));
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

  testWidgets('a file pasted after its request was sent is a file of its own', (
    tester,
  ) async {
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (_) async => null,
    );
    final clipboard = FixtureClipboard(PasteData(text: 'NOTES'));
    final state = await open(tester, clipboard: clipboard);
    picker.drop([batch[2]]);
    await tester.enterText(field, 'Use  today');
    state.composer.placeFile(state.composer.files.single.id, 4, 4);
    await tester.pumpAndSettle();
    state.composer.selection = const TextSelection(
      baseOffset: 4,
      extentOffset: 5,
    );
    await state.composer.copy();
    await tester.tap(sendButton);
    await copy(tester);
    await state.composer.paste();
    await tester.pumpAndSettle();
    final id = saved(state).single.id;
    expect(state.composer.refs.single.id, isNot(id));
  }, variant: macOS);

  testWidgets('a revoked file leaves the undo offer and stops copying', (
    tester,
  ) async {
    final dir = tempDir();
    transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
    final state = await open(tester, dir: dir);
    picker.drop([batch[2]]);
    await tester.enterText(field, 'Use this');
    await tester.tap(sendButton);
    await copy(tester);
    final file = saved(state).single;

    // Removed from a draft, then revoked.
    picker.drop([batch[3]]);
    await tester.pumpAndSettle();
    final draft = state.composer.files.single;
    await tester.tap(find.byKey(Key('remove-${draft.id}')));
    await tester.pumpAndSettle();
    state.revoke(draft.id, draft.version);
    await tester.pumpAndSettle();
    expect(find.textContaining('oven.bin'), findsNothing);
    expect(byId('undo-remove'), findsNothing);

    // Revoked while it copies.
    state.revoke(file.id, file.version);
    await copy(tester);
    expect(transfer.cancelled, [transfer.attempts.single]);
    expect(find.textContaining('NOTES'), findsNothing);
    expect(
      File('${dir.path}/outbox.json').readAsStringSync(),
      isNot(contains('NOTES')),
    );
    expect(sent, isEmpty);
  });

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
