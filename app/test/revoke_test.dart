import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/general.dart';
import 'package:sandy/outbox.dart';
import 'package:sandy/ports.dart';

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
    await press(tester, 'more-0');
    await press(tester, 'quote-0');
    expect(state.composer.text, contains('Use'));
    expect(state.composer.text, isNot(contains('secret')));
  });
}
