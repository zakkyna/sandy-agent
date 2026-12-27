/// Handing a saved request to the computer: once, in order, and honestly.
library;

import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/computer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/outbox.dart';
import 'package:sandy/ports.dart';

import 'support.dart';

const accepted = ChatReply('1');

class _Full extends DraftStore {
  _Full(super.directory);
  bool full = false;
  @override
  bool saveOutbox(List<Map<String, Object?>> all) =>
      !full && super.saveOutbox(all);
}

/// Writes everything except that a request is being handed over.
class _NoMark extends DraftStore {
  _NoMark(super.directory);
  @override
  bool saveOutbox(List<Map<String, Object?>> all) =>
      all.every((r) => (r['local'] as Map?)?['handed'] != true) &&
      super.saveOutbox(all);
}

/// The first request is written and its connection lost. No program is there
/// after that.
class _Lost implements HostClient {
  int asked = 0;

  @override
  Stream<HostReply> get updates => const Stream.empty();

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async =>
      throw asked++ == 0 ? const SocketException('lost') : const NotSent();
}

class _Elsewhere extends ManualTransfer {
  @override
  String get computer => 'Rented server';
}

Ref file(String id) => Ref(
  kind: 'attachment',
  id: id,
  version: '1',
  label: '$id.txt',
  handle: '/$id',
);

Map<String, Object?> request(String id) => {
  'commandId': 'c$id',
  'clientMessageId': id,
};

List<Object?> ids(DraftStore store) => [
  for (final r in store.outbox()) r['clientMessageId'],
];

void main() {
  // Fault: Sandy is opened twice on the same data.
  test('a second copy of the app cannot erase what the first saved', () {
    final dir = tempDir();
    final first = Outbox(DraftStore(dir));
    final second = Outbox(DraftStore(dir));
    addTearDown(first.dispose);
    addTearDown(second.dispose);
    expect(first.add(request('one'), const Content('One')), isTrue);
    expect(second.add(request('two'), const Content('Two')), isFalse);
    expect(second.requests, isEmpty);
    expect(first.add(request('three'), const Content('Three')), isTrue);
    expect(ids(DraftStore(dir)), ['one', 'three']);
  });

  // Fault: the disk is full when Stop is pressed (U34).
  test('Stop reaches the copy when nothing can be written', () async {
    final store = _Full(tempDir());
    final transfer = ManualTransfer();
    var sent = 0;
    final box = Outbox(
      store,
      transfer: transfer,
      onSend: (_) async {
        sent++;
        return accepted;
      },
    );
    addTearDown(box.dispose);
    box.add(request('m'), Content('', const [], const [], [file('a')]));
    final r = box.requests.single;
    final attempt = transfer.started.single.$1;
    store.full = true;
    expect(box.stop(r.key, 'a'), isTrue);
    store.full = false;
    transfer.tell(TransferUpdate(attempt, 'available', digest: digestA));
    expect(transfer.cancelled, [attempt]);
    expect(box.copyOf(r, r.files.single).state, CopyState.stopped);
    expect(sent, 0);
  });

  // Fault: the work moves to another computer after a file was copied.
  test('a copy on another computer is not taken as present', () async {
    final dir = tempDir();
    final studio = ManualTransfer();
    final first = Outbox(DraftStore(dir), transfer: studio);
    first.add(
      request('m'),
      Content('', const [], const [], [file('a'), file('b')]),
    );
    studio.tell(
      TransferUpdate(studio.started.first.$1, 'available', digest: digestA),
    );
    first.dispose();
    final server = _Elsewhere();
    final sent = <Map<String, Object?>>[];
    final box = Outbox(
      DraftStore(dir),
      transfer: server,
      onSend: (frozen) async {
        sent.add(frozen);
        return accepted;
      },
    );
    addTearDown(box.dispose);
    final r = box.requests.single;
    expect(box.copyOf(r, r.files.first).state, CopyState.stopped);
    expect(server.started, isEmpty);
    expect(box.resume(r.key), isTrue);
    expect([for (final s in server.started) s.$2.name], ['a.txt', 'b.txt']);
    server.tell(
      TransferUpdate(server.started.first.$1, 'available', digest: digestB),
    );
    server.tell(
      TransferUpdate(server.started.last.$1, 'available', digest: digestB),
    );
    await Future<void>.delayed(Duration.zero);
    expect(
      [for (final p in sent.single['parts'] as List) p['digest']],
      [digestB, digestB],
    );
    expect('${sent.single}', isNot(contains('Rented server')));
  });

  // Fault: the app stops while a request leaves (U04, U45).
  test('a request is marked as handed over before it leaves', () async {
    final store = DraftStore(tempDir());
    Object? marked;
    Object? frozen;
    final box = Outbox(
      store,
      onSend: (f) async {
        marked = (store.outbox().single['local'] as Map)['handed'];
        frozen = f;
        return null;
      },
    );
    addTearDown(box.dispose);
    box.add(request('m'), const Content('words'));
    expect(marked, isTrue);
    expect((frozen as Map).containsKey('local'), isFalse);
  });

  // Fault: the disk is full when a request is about to leave.
  test('a request whose mark cannot be written stays here', () {
    var sent = 0;
    final box = Outbox(
      _NoMark(tempDir()),
      onSend: (_) async {
        sent++;
        return accepted;
      },
    );
    addTearDown(box.dispose);
    expect(box.add(request('m'), const Content('words')), isTrue);
    expect(sent, 0);
    expect(box.statusOf(box.requests.single), RequestStatus.saved);
  });

  // Fault: the app is closed while the answer to a send is still out (U04,
  // U45).
  test('a request handed over without an answer says so after a restart, and '
      'its replacement names it', () async {
    final dir = tempDir();
    final first = Outbox(
      DraftStore(dir),
      onSend: (_) => Completer<HostReply?>().future,
    );
    first.add(request('m'), const Content('words'));
    first.dispose();
    var sent = 0;
    final box = Outbox(
      DraftStore(dir),
      onSend: (_) async {
        sent++;
        return null;
      },
    );
    addTearDown(box.dispose);
    expect(box.statusOf(box.requests.single), RequestStatus.unknown);
    expect(sent, 0);
    expect(box.beginEdit(box.requests.single.key), isTrue);
    expect(box.replace('m', request('n'), const Content('words')), isTrue);
    final local = DraftStore(dir).outbox().single['local'] as Map;
    expect(local['replaces'], ['m']);
  });

  // Fault: the program turns a request down.
  test('a refusal takes the mark away', () async {
    final store = DraftStore(tempDir());
    final box = Outbox(
      store,
      onSend: (_) async => const RefusedReply('unavailable'),
    );
    addTearDown(box.dispose);
    box.add(request('m'), const Content('words'));
    await Future<void>.delayed(Duration.zero);
    expect((store.outbox().single['local'] as Map)['handed'], isNull);
  });

  // Fault: the connection is lost after the request was written, and there is
  // no program any more to ask what became of it.
  test('a request that may have left is never taken for unsent', () async {
    final store = DraftStore(tempDir());
    final host = _Lost();
    final box = Outbox(store, onSend: (frozen) => submit(host, frozen));
    addTearDown(box.dispose);
    box.add({'commandId': 'c', 'clientMessageId': 'm'}, const Content('words'));
    await Future<void>.delayed(Duration.zero);
    expect((store.outbox().single['local'] as Map)['handed'], isTrue);
    expect(box.statusOf(box.requests.single), RequestStatus.unknown);
    // Nothing leaves on the next try either, which says nothing of the first.
    box.reached();
    await Future<void>.delayed(Duration.zero);
    expect(host.asked, greaterThan(2));
    expect((store.outbox().single['local'] as Map)['handed'], isTrue);
    expect(box.statusOf(box.requests.single), RequestStatus.unknown);
  });

  // Fault: there is no program to take a request.
  test('without a computer to take it nothing is marked', () {
    final store = DraftStore(tempDir());
    final box = Outbox(store);
    addTearDown(box.dispose);
    box.add(request('m'), const Content('words'));
    expect((store.outbox().single['local'] as Map)['handed'], isNull);
    expect(box.statusOf(box.requests.single), RequestStatus.saved);
  });

  // Fault: the connection is lost, and the next message undoes the first (U04).
  test('a later request never overtakes a lost one', () async {
    final sent = <Object?>[];
    final box = Outbox(
      DraftStore(tempDir()),
      onSend: (f) async {
        sent.add(f['clientMessageId']);
        if (f['clientMessageId'] == 'a') throw StateError('offline');
        return accepted;
      },
    );
    addTearDown(box.dispose);
    box.add(request('a'), const Content('cancel the order'));
    await Future<void>.delayed(Duration.zero);
    box.add(request('b'), const Content('then order again'));
    await Future<void>.delayed(Duration.zero);
    expect(sent, ['a']);
    expect(box.statusOf(box.requests.last), RequestStatus.behind);
    expect(box.remove(box.requests.first.key), isTrue);
    await Future<void>.delayed(Duration.zero);
    expect(sent, ['a', 'b']);
  });

  // Fault: the app was closed with a request still to send (U04).
  test('a new request waits for one still at rest after a restart', () async {
    final dir = tempDir();
    final first = Outbox(DraftStore(dir));
    first.add(request('a'), const Content('second'));
    first.dispose();
    final sent = <Object?>[];
    final box = Outbox(
      DraftStore(dir),
      onSend: (f) async {
        sent.add(f['clientMessageId']);
        return accepted;
      },
    );
    addTearDown(box.dispose);
    box.add(request('b'), const Content('third'));
    await Future<void>.delayed(Duration.zero);
    expect(sent, isEmpty);
    expect(box.statusOf(box.requests.last), RequestStatus.behind);
  });

  // Use: one request is corrected while another waits (U02).
  test('while one request is changed no other is removed through its file', () {
    final box = Outbox(DraftStore(tempDir()));
    addTearDown(box.dispose);
    box.add(request('a'), Content('', const [], const [], [file('f')]));
    box.add(request('b'), const Content('words'));
    expect(box.beginEdit(box.requests.last.key), isTrue);
    expect(box.removeFile(box.requests.first.key, 'f'), isFalse);
    expect(box.requests, hasLength(2));
  });

  // Use: the next step is looked for while a message is on its way (U34).
  testWidgets('a request on its way says so and offers no change', (
    tester,
  ) async {
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      onSend: (_) => Completer<HostReply?>().future,
    );
    await tester.enterText(find.byKey(const Key('composer')), 'words');
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    expect(find.text('Sending'), findsOneWidget);
    expect(find.byKey(const Key('edit-0')), findsNothing);
    expect(find.byKey(const Key('remove-0')), findsNothing);
  });
}
