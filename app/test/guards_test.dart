/// Protections that nothing else would notice losing.
library;

import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/composer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/outbox.dart';
import 'package:sandy/ports.dart';

import 'support.dart';

const file = Ref(
  kind: 'attachment',
  id: 'file',
  version: '1',
  label: 'a.txt',
  handle: '/a',
);
const other = Ref(
  kind: 'attachment',
  id: 'other',
  version: '1',
  label: 'b.txt',
  handle: '/b',
);
const withFile = Content('words', [], [], [file]);
const request = {'commandId': 'c', 'clientMessageId': 'm'};

class _Full extends DraftStore {
  _Full(super.directory);
  bool full = false;
  bool drafts = false;
  @override
  bool saveOutbox(List<Map<String, Object?>> all) =>
      !full && super.saveOutbox(all);
  @override
  bool save(DraftScope scope, ComposerDraft draft) =>
      !drafts && super.save(scope, draft);
}

/// A request whose only file has arrived.
Outbox _copied(SendHandler onSend) {
  final transfer = ManualTransfer();
  final box = Outbox(DraftStore(tempDir()), transfer: transfer, onSend: onSend);
  addTearDown(box.dispose);
  box.add(request, withFile);
  transfer.tell(
    TransferUpdate(transfer.started.single.$1, 'available', digest: digestA),
  );
  return box;
}

void main() {
  // Fault: a late press on a request that is already leaving (U04).
  test('a request being handed over is left alone', () {
    final box = _copied((_) => Completer<HostReply?>().future);
    final r = box.requests.single;
    expect(box.beginEdit(r.key), isFalse);
    expect(box.removeFile(r.key, file.id), isFalse);
    expect(box.replaceFile(r.key, file.id, other), isFalse);
    expect(box.remove(r.key), isFalse);
    expect(r.id, 'm');
    expect(r.files.single.id, file.id);
  });

  // Use: the list is pressed while one of its requests is being changed (U02).
  test('a request being changed takes no change from the list', () {
    final transfer = ManualTransfer();
    final box = Outbox(DraftStore(tempDir()), transfer: transfer);
    addTearDown(box.dispose);
    box.add(request, withFile);
    final r = box.requests.single;
    expect(box.beginEdit(r.key), isTrue);
    expect(box.resume(r.key), isFalse);
    expect(box.removeFile(r.key, file.id), isFalse);
    expect(box.replaceFile(r.key, file.id, other), isFalse);
    expect(box.remove(r.key), isFalse);
    expect(transfer.started, hasLength(1));
  });

  // Fault: a refused request is taken back or its file replaced, then sent
  // again.
  test('an old refusal does not survive Undo or a changed file', () async {
    var refuse = true;
    final box = _copied(
      (_) async =>
          refuse ? const RefusedReply('unavailable') : const ChatReply('1'),
    );
    await Future<void>.delayed(Duration.zero);
    final r = box.requests.single;
    expect(box.statusOf(r), RequestStatus.refused);
    refuse = false;
    box.remove(r.key);
    box.undoRemove();
    expect(box.statusOf(r), RequestStatus.saved);

    refuse = true;
    final again = _copied((_) async => const RefusedReply('unavailable'));
    await Future<void>.delayed(Duration.zero);
    final second = again.requests.single;
    expect(again.replaceFile(second.key, file.id, other), isTrue);
    expect(again.statusOf(second), RequestStatus.stopped);
  });

  // Fault: the disk is full when a stopped copy is started again.
  test('nothing is copied when the list cannot be written', () {
    final store = _Full(tempDir());
    final transfer = ManualTransfer();
    final box = Outbox(store, transfer: transfer);
    addTearDown(box.dispose);
    box.add(request, withFile);
    final r = box.requests.single;
    box.stop(r.key, file.id);
    store.full = true;
    expect(box.resume(r.key), isFalse);
    expect(transfer.started, hasLength(1));
  });

  // Fault: a request that fits becomes too large once its file is copied.
  test('a file still to be copied leaves room for its digest', () {
    final waiting = const Content('', [], [], [file]).measure().line;
    final copied = const Content('', [], [], [
      Ref.attachment('file', 'a.txt', '1', digestA),
    ]).measure().line;
    expect(waiting, greaterThanOrEqualTo(copied));
  });

  // Fault: a write to disk fails half way.
  test('a write that fails leaves the old file whole', () {
    final store = DraftStore(tempDir());
    expect(store.saveSettings(Settings(language: 'id')), isTrue);
    // The place of the new copy is taken, so it cannot be made.
    Directory('${store.directory.path}/settings.json.tmp').createSync();
    expect(store.saveSettings(Settings(language: 'en')), isFalse);
    expect(store.settings().language, 'id');
  });

  // Fault: a damaged file cannot be moved out of the way.
  test('a file that could not be set aside is never written over', () {
    final store = DraftStore(tempDir());
    const scope = DraftScope();
    final kept = store.fileFor(scope)..writeAsStringSync('not json');
    void allow(String mode) =>
        Process.runSync('chmod', [mode, store.directory.path]);
    allow('500');
    addTearDown(() => allow('700'));
    expect(store.load(scope).preserved, isNotNull);
    allow('700');
    expect(store.save(scope, ComposerDraft(draftId: 'd')), isFalse);
    expect(kept.readAsStringSync(), 'not json');
  });

  // Misuse: a file that was taken back returns through the clipboard (U09).
  testWidgets('a revoked item cannot be pasted back from an earlier copy', (
    tester,
  ) async {
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (_) async => null,
    );
    final composer = ComposerController()
      ..unavailableLabel = 'Unavailable item'
      ..clipboard = FixtureClipboard(const PasteData(text: 'a.txt'));
    addTearDown(composer.dispose);
    composer.load(const Content(placeholder, [], [file]));
    composer.selection = const TextSelection(baseOffset: 0, extentOffset: 1);
    await composer.copy();
    composer.revoke(file.id, file.version);
    composer.selection = const TextSelection.collapsed(offset: 1);
    await composer.paste();
    expect(composer.refs.where((r) => !r.unavailable), isEmpty);
  });

  // Fault: the disk is full when a request is removed.
  testWidgets('a request is not removed while the draft cannot be saved', (
    tester,
  ) async {
    final store = _Full(tempDir());
    final state = await pumpApp(tester, store);
    final field = find.byKey(const Key('composer'));
    await tester.enterText(field, 'Price list');
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    store.drafts = true;
    await tester.enterText(field, 'next');
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('remove-0')));
    await tester.pumpAndSettle();
    expect(state.outbox.requests, hasLength(1));
    expect(find.text('Not saved yet'), findsOneWidget);
    store.drafts = false;
  });
}
