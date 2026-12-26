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

import 'catalog_data.dart';
import 'support.dart';

final field = find.byKey(const Key('composer'));
const secret = Ref(
  kind: 'attachment',
  id: 'secret',
  version: '1',
  label: 'secret.xlsx',
  handle: '/a',
);

/// Refuses some writes, as a full disk would.
class _Full extends DraftStore {
  _Full(super.directory);
  bool full = false;
  @override
  bool saveOutbox(List<Map<String, Object?>> all) =>
      !full && super.saveOutbox(all);
  @override
  bool write(File file, String text) => !full && super.write(file, text);
}

Future<void> press(WidgetTester tester, String key) async {
  await tester.ensureVisible(find.byKey(Key(key)));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(Key(key)));
  await tester.pumpAndSettle();
}

class _Moving extends ManualTransfer {
  @override
  String computer = 'Studio';
}

String onDisk(Directory dir) => [
  for (final f in dir.listSync().whereType<File>())
    if (!f.path.endsWith('revoked.json')) f.readAsStringSync(),
].join();

void main() {
  Future<(GeneralScreenState, FixtureTransfer)> open(
    WidgetTester tester,
    DraftStore store,
  ) async {
    final transfer = FixtureTransfer();
    addTearDown(transfer.dispose);
    final state = await pumpApp(
      tester,
      store,
      ports: Ports(files: FixtureFiles(), transfer: transfer),
    );
    return (state, transfer);
  }

  // Misuse: a file is taken back while a draft that has it is set aside (U09).
  testWidgets('a revoked file leaves the draft set aside by Edit', (
    tester,
  ) async {
    final dir = tempDir();
    final (state, transfer) = await open(tester, DraftStore(dir));
    await tester.enterText(field, 'First');
    await tester.pumpAndSettle();
    await press(tester, 'send');
    state.ingest([const IncomingFile('secret.xlsx', 3, '/a')]);
    await tester.pumpAndSettle();
    final file = state.composer.files.single;
    await press(tester, 'edit-0');
    state.revoke(file.id, file.version);
    await tester.pumpAndSettle(saveDelay);
    expect(onDisk(dir), isNot(contains('secret')));
    await press(tester, 'cancel-edit');
    expect(state.composer.files.single.unavailable, isTrue);
    expect(find.text('secret.xlsx'), findsNothing);
    await press(tester, 'send');
    expect(transfer.started, isEmpty);
    expect(state.outbox.requests, hasLength(1));
  });

  // Misuse: a taken back file stays on disk because the disk was full. Fault
  // too.
  for (final restarted in [false, true]) {
    test('a revocation the list could not take is kept'
        '${restarted ? ' after a restart' : ''}', () {
      final dir = tempDir();
      final store = _Full(dir);
      final box = Outbox(store);
      box.add({'clientMessageId': 'm'}, const Content('', [], [], [secret]));
      store.full = true;
      box.revoke('secret', '1');
      expect(store.pending, isTrue);
      store.full = false;
      if (restarted) {
        // Closing the app is the last chance to write it down.
        box.dispose();
      } else {
        expect(store.retry(), isTrue);
        addTearDown(box.dispose);
      }
      expect(onDisk(dir), isNot(contains('secret.xlsx')));
      final after = Outbox(DraftStore(dir), transfer: ManualTransfer());
      addTearDown(after.dispose);
      expect(after.requests.single.files.single.unavailable, isTrue);
      expect(after.requests.single.files.single.label, isEmpty);
    });
  }

  // Fault: the disk is full when a file is taken back.
  testWidgets('a revocation the disk refused is written when the app pauses', (
    tester,
  ) async {
    final dir = tempDir();
    final store = _Full(dir);
    final (state, _) = await open(tester, store);
    state.composer.load(const Content('', [], [], [secret]));
    await tester.pumpAndSettle();
    await press(tester, 'send');
    await tester.pumpAndSettle(saveDelay);
    store.full = true;
    state.revoke('secret', '1');
    await tester.pumpAndSettle(saveDelay);
    store.full = false;
    expect(onDisk(dir), contains('secret.xlsx'));
    // Nothing new was written by hand, so only the pause can finish it.
    state.flush();
    expect(onDisk(dir), isNot(contains('secret.xlsx')));
  });

  // Misuse: something that was taken back is chosen and sent again (U09).
  testWidgets('a revoked skill chosen again is not sent until access returns', (
    tester,
  ) async {
    final dir = tempDir();
    var sent = 0;
    final state = await pumpApp(
      tester,
      DraftStore(dir),
      ports: Ports(catalog: FixtureCatalog(bakerySnapshot)),
      onSend: (_) async {
        sent++;
        return const ChatReply('1');
      },
    );
    final skill = bakerySnapshot.items.firstWhere((i) => i.target == 'skill');
    Future<void> choose() async {
      state.composer.load(const Content());
      await tester.enterText(field, '');
      await typeValue(
        tester,
        const TextEditingValue(
          text: '@',
          selection: TextSelection.collapsed(offset: 1),
        ),
      );
      await tester.pumpAndSettle();
      while (state.picker.highlighted?.id != skill.id) {
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
        await tester.pumpAndSettle();
      }
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle(saveDelay);
    }

    // The list of choices has not heard of it yet.
    state.revoke(skill.id, skill.version);
    await choose();
    expect(state.composer.refs.single.unavailable, isTrue);
    expect(state.canSend, isFalse);
    await press(tester, 'send');
    expect(sent, 0);
    final stored = DraftStore(dir).load(const DraftScope()).draft!;
    expect(stored.content.refs.single.unavailable, isTrue);

    state.grant(skill.id, skill.version);
    await choose();
    expect(DraftStore(dir).revoked(skill.id, skill.version), isFalse);
    await press(tester, 'send');
    expect(sent, 1);
  });

  // Fault: a file is taken back after the request arrived (U04, U45).
  testWidgets('a received request never says it was not sent', (tester) async {
    final transfer = _Moving();
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(transfer: transfer),
      onSend: (_) async => const ChatReply('1'),
    );
    const other = Ref(
      kind: 'attachment',
      id: 'other',
      version: '1',
      label: 'other.pdf',
      handle: '/b',
    );
    state.outbox.add({
      'clientMessageId': 'm',
    }, const Content('', [], [], [secret, other]));
    for (final (attempt, _) in transfer.started) {
      transfer.tell(TransferUpdate(attempt, 'available', digest: digestA));
    }
    await tester.pumpAndSettle();
    // Another computer is chosen, then one file is taken back.
    transfer.computer = 'Rented';
    state.revoke('secret', '1');
    await tester.pumpAndSettle();
    expect(find.text('Sent'), findsOneWidget);
    expect(find.textContaining('Not '), findsNothing);
    expect(find.text('Attached here'), findsOneWidget);
    expect(find.text('Unavailable item'), findsOneWidget);
    expect(find.byKey(const Key('remove-file-secret')), findsNothing);
  });

  // Fault: no answer came, and an item of the request is taken back (U04, U45).
  testWidgets('a request that may have arrived keeps saying so when an item '
      'of it is taken back', (tester) async {
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      onSend: (_) async => null,
    );
    state.composer.load(
      const Content('Use $placeholder', [], [
        Ref.reference('skill', 's', '1', 'Menu'),
      ]),
    );
    await tester.pumpAndSettle();
    await press(tester, 'send');
    state.revoke('s', '1');
    await tester.pumpAndSettle();
    expect(find.text('Unavailable item'), findsOneWidget);
    // Taking it out would turn the request into one that was never sent.
    expect(find.byKey(const Key('remove-file-s')), findsNothing);
    expect(
      find.text('Sent, but no answer. It may have arrived'),
      findsOneWidget,
    );
  });

  // Misuse: a taken back name returns through words that were selected before
  // (U09).
  testWidgets('Quote does not bring back a revoked name from a selection', (
    tester,
  ) async {
    final (state, _) = await open(tester, DraftStore(tempDir()));
    state.composer.load(const Content('Use $placeholder now', [], [secret]));
    await tester.pumpAndSettle();
    await press(tester, 'send');
    final words = tester.widget<SelectableText>(find.byType(SelectableText));
    words.onSelectionChanged!(
      const TextSelection(baseOffset: 0, extentOffset: 15),
      null,
    );
    state.revoke('secret', '1');
    await tester.pumpAndSettle();
    // The old words are forgotten, so nothing is offered until chosen anew.
    expect(find.byKey(const Key('quote-0')), findsNothing);
    tester
        .widget<SelectableText>(find.byType(SelectableText))
        .onSelectionChanged!(
      const TextSelection(baseOffset: 0, extentOffset: 20),
      null,
    );
    await tester.pumpAndSettle();
    await press(tester, 'quote-0');
    expect(state.composer.text, contains('Use'));
    expect(state.composer.text, isNot(contains('secret')));
  });
}
