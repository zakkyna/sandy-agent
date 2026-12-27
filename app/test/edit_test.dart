import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/outbox.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/general.dart';
import 'package:sandy/ports.dart';

import 'batch_data.dart';
import 'support.dart';

const macOS = TargetPlatformVariant({TargetPlatform.macOS});
final field = find.byKey(const Key('composer'));

/// Refuses some writes, as a full disk would.
class _Refusing extends DraftStore {
  _Refusing(super.directory);
  bool drafts = false;
  bool list = false;
  bool settingsFile = false;
  @override
  bool save(DraftScope scope, ComposerDraft draft) =>
      !drafts && super.save(scope, draft);
  @override
  bool saveOutbox(List<Map<String, Object?>> all) =>
      !list && super.saveOutbox(all);
  @override
  bool saveSettings(Settings settings) =>
      !settingsFile && super.saveSettings(settings);
}

/// Lets [left] writes through, then writes nothing, as a stopped process.
class _Stopping extends DraftStore {
  _Stopping(super.directory);
  int? left;
  bool stopped = false;
  bool _runs() {
    final n = left;
    if (n == null) return true;
    if (n == 0) {
      stopped = true;
      return false;
    }
    left = n - 1;
    return true;
  }

  @override
  bool save(DraftScope scope, ComposerDraft draft) =>
      _runs() && super.save(scope, draft);
  @override
  bool saveOutbox(List<Map<String, Object?>> all) =>
      _runs() && super.saveOutbox(all);
  @override
  bool saveSettings(Settings settings) =>
      _runs() && super.saveSettings(settings);
  @override
  bool delete(DraftScope scope) => _runs() && super.delete(scope);
}

Future<void> press(WidgetTester tester, String key) async {
  await tester.ensureVisible(find.byKey(Key(key), skipOffstage: false));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(Key(key)));
  await tester.pumpAndSettle();
}

Future<void> write(WidgetTester tester, String words) async {
  await tester.enterText(field, words);
  await tester.pumpAndSettle();
}

Future<void> sendWords(WidgetTester tester, String words) async {
  await write(tester, words);
  await press(tester, 'send');
}

Future<void> wait(WidgetTester tester) async {
  for (var i = 0; i < 6; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
  await tester.pumpAndSettle();
}

List<Object?> words(DraftStore store) => [
  for (final r in store.outbox()) ((r['parts']! as List).first as Map)['text'],
];

void main() {
  // Fault U04: a request kept while disconnected outlives a restored chat.
  testWidgets('an expired request stays with Send and Edit', (tester) async {
    final store = DraftStore(tempDir());
    final sent = <Map<String, Object?>>[];
    final old = ComposerDraft(
      draftId: 'draft',
      device: 'device',
      workspace: 'local',
      channelId: 'general',
      content: const Content('Kept'),
    );
    expect(
      store.saveOutbox([
        {
          ...old.freeze(
            commandId: 'old',
            authorityGeneration: '1',
            clientMessageId: 'old-message',
          ),
          'local': {'asked': true, 'parts': old.content.parts(), 'files': []},
        },
      ]),
      isTrue,
    );
    final state = await pumpApp(
      tester,
      store,
      onSend: (request) async {
        sent.add(request);
        return const RefusedReply('expired');
      },
    );
    state.receive(const ChatReply('1', authorityGeneration: 'restored'));
    await tester.pumpAndSettle();
    expect(sent.single['authorityGeneration'], '1');
    expect(state.outbox.requests, hasLength(1));
    // Nothing is wrong with it. It says that it was not sent, and offers that.
    final kept = state.outbox.requests.single;
    expect(state.outbox.statusOf(kept), RequestStatus.saved);
    expect(find.byKey(const Key('submit-0')), findsOneWidget);
    await press(tester, 'edit-0');
    await press(tester, 'send');
    expect(sent.last['authorityGeneration'], 'restored');
    expect(store.settings().authorityGeneration, 'restored');
  });

  late FixtureFiles picker;
  late FixtureTransfer transfer;
  late List<Map<String, Object?>> sent;
  setUp(() {
    picker = FixtureFiles();
    transfer = FixtureTransfer();
    sent = [];
  });

  Future<GeneralScreenState> open(WidgetTester tester, DraftStore store) async {
    addTearDown(transfer.dispose);
    await tester.pumpWidget(const SizedBox());
    return pumpApp(
      tester,
      store,
      ports: Ports(files: picker, transfer: transfer),
      onSend: (frozen) async {
        sent.add(frozen);
        return null;
      },
    );
  }

  // Use: a sent request is corrected while another one is half written (U02,
  // U31).
  testWidgets(
    'Edit opens the request in a draft of its own and the open draft comes '
    'back',
    (tester) async {
      final store = DraftStore(tempDir());
      final state = await open(tester, store);
      await sendWords(tester, 'Price list');
      await write(tester, 'For Monday');
      state.composer.selection = const TextSelection.collapsed(offset: 3);
      await tester.pumpAndSettle();
      await press(tester, 'edit-0');
      expect(state.composer.text, 'Price list');
      expect(store.outbox(), hasLength(1));
      expect(find.text('You are changing this'), findsOneWidget);
      expect(find.text('Changing your request'), findsOneWidget);
      await press(tester, 'send');
      expect(state.composer.text, 'For Monday');
      expect(state.composer.selection.extentOffset, 3);
      expect(find.text('Changing your request'), findsNothing);
    },
  );

  // Use: Undo is pressed after Edit (U36). Nothing typed there changes what
  // waits.
  testWidgets('Undo after Edit never touches the list', (tester) async {
    final store = DraftStore(tempDir());
    await open(tester, store);
    await sendWords(tester, 'Price list');
    await press(tester, 'edit-0');
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyZ);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    await tester.pump(const Duration(seconds: 1));
    await open(tester, DraftStore(store.directory));
    expect(words(store), ['Price list']);
  }, variant: macOS);

  // Use: one of several waiting requests is corrected (U02).
  testWidgets('a changed request keeps its place and its reply target and '
      'gets a new identity', (tester) async {
    final store = DraftStore(tempDir());
    final state = await open(tester, store);
    await sendWords(tester, 'first');
    state.setReplyTarget('m1', 'Friday menu');
    await sendWords(tester, 'second');
    state.setReplyTarget(null);
    await sendWords(tester, 'third');
    final before = store.outbox();
    state.setReplyTarget('m9', 'Other');
    await write(tester, 'a reply in progress');

    await press(tester, 'edit-1');
    await write(tester, 'second, changed');
    await press(tester, 'send');
    var list = store.outbox();
    expect(words(store), ['first', 'second, changed', 'third']);
    expect(list[1]['replyTo'], 'm1');
    expect(list[1]['commandId'], isNot(before[1]['commandId']));
    expect(list[1]['clientMessageId'], isNot(before[1]['clientMessageId']));
    expect(state.composer.text, 'a reply in progress');
    expect(state.snapshot().replyTo, {'kind': 'reply', 'id': 'm9'});

    await press(tester, 'edit-0');
    await write(tester, 'first, changed');
    await press(tester, 'send');
    list = store.outbox();
    expect(words(store), ['first, changed', 'second, changed', 'third']);
    expect(list[0].containsKey('replyTo'), isFalse);
    expect(state.composer.text, 'a reply in progress');
  });

  // Use: a change is given up (U02).
  testWidgets('Cancel leaves the request as it was', (tester) async {
    final dir = tempDir();
    final state = await open(tester, DraftStore(dir));
    transfer.outcomes = {'NOTES': const FixtureOutcome.stuck()};
    state.ingest([batch[2]]);
    await write(tester, 'Check');
    await press(tester, 'send');
    await wait(tester);
    final file = File('${dir.path}/outbox.json');
    final before = file.readAsStringSync();
    await press(tester, 'edit-0');
    await press(tester, 'cancel-edit');
    expect(file.readAsStringSync(), before);
    expect(transfer.cancelled, [transfer.attempts.single]);
    expect(find.text('Not sent yet. Sending the file stopped'), findsOneWidget);
    expect(state.composer.text, isEmpty);
    transfer.outcomes = {};
    await press(tester, 'continue-0');
    await wait(tester);
    expect(sent, hasLength(1));
  });

  // Use: a second request is not changed while one is open (U02).
  testWidgets('while one request is being changed the others offer no Edit or '
      'Remove', (tester) async {
    final state = await open(tester, DraftStore(tempDir()));
    await sendWords(tester, 'first');
    await sendWords(tester, 'second');
    await press(tester, 'edit-0');
    for (final key in ['edit-0', 'edit-1', 'remove-0', 'remove-1']) {
      expect(find.byKey(Key(key)), findsNothing, reason: key);
    }
    state.setReplyTarget('m1', 'Friday menu');
    await tester.pumpAndSettle();
    expect(state.composer.text, 'first');
    expect(find.textContaining('Friday menu'), findsNothing);
  });

  // Fault: the app is closed while a request is being changed (U04).
  testWidgets('an open change survives a restart', (tester) async {
    final dir = tempDir();
    await open(tester, DraftStore(dir));
    await sendWords(tester, 'Price list');
    await press(tester, 'edit-0');
    await write(tester, 'Price list for Friday');
    await tester.pump(const Duration(seconds: 1));
    final handed = sent.length;

    final state = await open(tester, DraftStore(dir));
    expect(state.composer.text, 'Price list for Friday');
    expect(find.text('Changing your request'), findsOneWidget);
    expect(words(DraftStore(dir)), ['Price list']);
    expect(sent, hasLength(handed));
    expect(transfer.started, isEmpty);
    await press(tester, 'send');
    expect(words(DraftStore(dir)), ['Price list for Friday']);
  });

  // Fault: the power goes while a request is being changed (U04).
  testWidgets('a stop between any two writes leaves the request in one place', (
    tester,
  ) async {
    for (final finish in ['send', 'cancel-edit']) {
      var stopped = true;
      for (var n = 0; stopped; n++) {
        expect(n, lessThan(20));
        final reason = '$finish after $n writes';
        final dir = tempDir();
        final store = _Stopping(dir);
        sent.clear();
        await open(tester, store);
        await sendWords(tester, 'Price list');
        await write(tester, 'For Monday');
        await tester.pump(const Duration(seconds: 1));
        store.left = n;
        await press(tester, 'edit-0');
        if (find.byKey(const Key('cancel-edit')).evaluate().isNotEmpty) {
          await write(tester, 'Price list, new');
          await press(tester, finish);
          await tester.pump(const Duration(seconds: 1));
        }
        // Leaving writes nothing more once the process has stopped.
        final again = DraftStore(dir);
        await open(tester, again);
        stopped = store.stopped;

        expect(again.outbox(), hasLength(1), reason: reason);
        final now = words(again).single;
        expect(now, anyOf('Price list', 'Price list, new'), reason: reason);
        if (now == 'Price list, new') {
          expect(
            find.byKey(const Key('cancel-edit')),
            findsNothing,
            reason: reason,
          );
        }
        expect(
          again.load(const DraftScope()).draft?.content.text,
          'For Monday',
          reason: reason,
        );
        final ids = [for (final f in sent) f['clientMessageId']];
        expect(ids.toSet(), hasLength(ids.length), reason: reason);
      }
    }
  });

  // Fault: the app stopped with a change whose request is gone (U04).
  testWidgets('a change whose request is gone goes back to the list or is '
      'dropped', (tester) async {
    for (final wasSent in [false, true]) {
      final dir = tempDir();
      const scope = DraftScope(editId: 'gone');
      final store = DraftStore(dir)
        ..saveSettings(Settings(editing: {'general': 'gone'}))
        ..save(
          scope,
          ComposerDraft(
            draftId: 'd1',
            revision: '2',
            content: const Content('Only copy'),
          ),
        );
      if (wasSent) {
        store.saveOutbox([
          {
            'clientMessageId': 'new',
            'draft': {'draftId': 'd1', 'revision': '2'},
            'parts': [
              {'kind': 'text', 'text': 'Only copy', 'marks': <Object?>[]},
            ],
          },
        ]);
      }
      sent.clear();
      final state = await open(tester, store);
      expect(words(store), ['Only copy'], reason: 'sent: $wasSent');
      expect(state.composer.text, isEmpty);
      expect(store.fileFor(scope).existsSync(), isFalse);
      expect(store.settings().editing, isEmpty);
      expect(sent, isEmpty);
    }
  });

  // Use: the words of a request with files are corrected (U02, U33).
  testWidgets(
    'a file that is already on the computer is not copied again after '
    'Edit',
    (tester) async {
      final store = DraftStore(tempDir());
      final state = await open(tester, store);
      transfer.outcomes = {'oven.bin': const FixtureOutcome.stuck()};
      state.ingest([batch[2], batch[3]]);
      await write(tester, 'Check');
      await press(tester, 'send');
      await wait(tester);
      List<Object?> items() => [
        for (final f
            in (store.outbox().single['local']! as Map)['files']! as List)
          (f as Map)['itemId'],
      ];
      final before = items();
      await press(tester, 'edit-0');
      transfer.outcomes = {};
      await press(tester, 'send');
      await wait(tester);
      expect(transfer.started, ['NOTES', 'oven.bin', 'oven.bin']);
      expect(items(), before);
      expect(sent, hasLength(1));
    },
  );

  // Fault: an update of Sandy no longer finds the half written draft (U31).
  test('the keys of existing drafts do not change', () {
    expect(const DraftScope().key, 'WyJsb2NhbCIsImdlbmVyYWwiLG51bGxd');
    final dir = tempDir();
    File('${dir.path}/settings.json').writeAsStringSync('{"deviceId":"d"}');
    final settings = DraftStore(dir).settings();
    expect(settings.deviceId, 'd');
    expect(settings.editing, isEmpty);
  });

  // Fault: the disk is full while a request is changed.
  testWidgets('a save that fails keeps the open draft and the request', (
    tester,
  ) async {
    final store = _Refusing(tempDir());
    final state = await open(tester, store);
    await sendWords(tester, 'Price list');
    await write(tester, 'For Monday');
    await tester.pump(const Duration(seconds: 1));
    for (final refuse in [
      () => store.drafts = true,
      () => store.settingsFile = true,
    ]) {
      refuse();
      await press(tester, 'edit-0');
      expect(state.composer.text, 'For Monday', reason: 'nothing moved');
      expect(words(store), ['Price list']);
      expect(find.text('Not saved yet'), findsOneWidget);
      store.drafts = false;
      store.settingsFile = false;
    }
    expect(store.settings().editing, isEmpty);

    await press(tester, 'edit-0');
    store.list = true;
    await write(tester, 'Price list, new');
    await press(tester, 'send');
    expect(words(store), ['Price list']);
    expect(state.composer.text, 'Price list, new', reason: 'still open');
    expect(find.text('Not saved yet'), findsOneWidget);
    store.list = false;
    await press(tester, 'send');
    expect(words(store), ['Price list, new']);
    expect(state.composer.text, 'For Monday');
  });
}
