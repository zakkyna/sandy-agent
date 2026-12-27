import 'dart:async';
import 'dart:io';

import 'package:sandy/client.dart';

import 'package:flutter_test/flutter_test.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/outbox.dart';
import 'package:sandy/ports.dart';

import 'support.dart';

const file = Ref(
  kind: 'attachment',
  id: 'file',
  version: '1',
  label: 'a',
  handle: '/a',
);
const content = Content('', [], [], [file]);
const request = {'commandId': 'c', 'clientMessageId': 'm'};

class FailingStore extends DraftStore {
  FailingStore(super.directory);
  bool fail = true;
  @override
  bool saveOutbox(List<Map<String, Object?>> all) =>
      !fail && super.saveOutbox(all);
}

void main() {
  // Fault: a saved request predates the restored chat's authority.
  test('Send renews only an old generation', () {
    var generation = '1';
    final store = DraftStore(tempDir());
    final box = Outbox(store, generation: () => generation);
    addTearDown(box.dispose);
    box.add(
      {...request, 'authorityGeneration': '1'},
      const Content('Hello'),
      send: false,
    );
    final r = box.requests.single;
    generation = '2';
    expect(box.resume(r.key), isTrue);
    expect(r.json['authorityGeneration'], '2');
    expect(r.json['commandId'], isNot('c'));
    // The restored chat may hold it, and then it is not sent a second time.
    expect(r.id, 'm');
    expect(store.outbox().single['commandId'], r.json['commandId']);
    final command = r.json['commandId'];
    r.wanted = false;
    expect(box.resume(r.key), isTrue);
    expect(r.json['commandId'], command);
  });

  // Fault: a restore came between writing a request and sending it.
  test('a request from before a restore waits for Send', () async {
    var generation = '1';
    final replies = <HostReply>[];
    final box = Outbox(
      DraftStore(tempDir()),
      generation: () => generation,
      onSend: (frozen) async => frozen['authorityGeneration'] == generation
          ? const SentReply('c', 'message')
          : const RefusedReply('expired'),
      onReply: replies.add,
    );
    addTearDown(box.dispose);
    generation = '2';
    box.add({...request, 'authorityGeneration': '1'}, const Content('Hello'));
    await Future<void>.delayed(Duration.zero);
    final r = box.requests.single;
    expect(box.statusOf(r), RequestStatus.saved);
    expect(replies, isEmpty);
    box.reached();
    expect(box.statusOf(r), RequestStatus.saved);
    box.resume(r.key);
    await Future<void>.delayed(Duration.zero);
    expect(box.statusOf(r), RequestStatus.sent);
  });

  // Fault: a restore broke off the way of a file to the program.
  test('trying a file again after a restore renews the request', () {
    final transfer = ManualTransfer();
    final store = DraftStore(tempDir());
    var generation = '1';
    final box = Outbox(store, transfer: transfer, generation: () => generation);
    addTearDown(box.dispose);
    box.add({...request, 'authorityGeneration': '1'}, content);
    transfer.tell(
      TransferUpdate(
        transfer.started.single.$1,
        'failed',
        detail: 'interrupted',
      ),
    );
    generation = '2';
    final r = box.requests.single;
    expect(box.retry(r.key, file.id), isTrue);
    expect(r.json['authorityGeneration'], '2');
    expect(store.outbox().single['authorityGeneration'], '2');
  });

  // Fault: changing a file after restore must use the current authority.
  test('editing a file renews the old generation', () {
    final store = DraftStore(tempDir());
    final box = Outbox(store, generation: () => '2');
    addTearDown(box.dispose);
    box.add({...request, 'authorityGeneration': '1'}, content, send: false);
    final r = box.requests.single;
    expect(box.replaceFile(r.key, file.id, file), isTrue);
    expect(r.json['authorityGeneration'], '2');
    expect(r.id, isNot('m'));
    expect(r.json['commandId'], isNot('c'));
    expect(store.outbox().single['authorityGeneration'], '2');
  });

  const guest = {
    ...request,
    'authorityGeneration': '1',
    'guest': {'offer': 'offer-of-one-run', 'digest': 'sha256:x'},
  };

  // Fault: the program restarted before the guest message arrived. Its yes was
  // for the old run, so nothing sends it again.
  test('an expired guest grant is never sent again', () async {
    final sent = <Map<String, Object?>>[];
    final store = DraftStore(tempDir());
    Outbox open() => Outbox(
      store,
      generation: () => '1',
      onSend: (frozen) async {
        sent.add(frozen);
        return const RefusedReply('expired');
      },
    );
    final box = open();
    addTearDown(box.dispose);
    box.add(guest, const Content('Hello'));
    await Future<void>.delayed(Duration.zero);
    final r = box.requests.single;
    expect(box.held(r), isTrue);
    box.reached();
    expect(box.resume(r.key), isFalse);
    // Also after the app was closed, and after Remove and Undo.
    final again = open();
    addTearDown(again.dispose);
    final kept = again.requests.single;
    expect(again.held(kept), isTrue);
    again.reached();
    expect(again.remove(kept.key), isTrue);
    expect(again.undoRemove(), isTrue);
    expect(again.resume(kept.key), isFalse);
    await Future<void>.delayed(Duration.zero);
    expect(sent, hasLength(1));
    expect(kept.json['commandId'], 'c');
  });

  // Fault: a restore came between the yes and the sending. The grant is not
  // signed anew, and the row does not hold back what is written later.
  test('a restore ends a guest grant', () async {
    final sent = <Map<String, Object?>>[];
    final box = Outbox(
      DraftStore(tempDir()),
      generation: () => '2',
      onSend: (frozen) async {
        sent.add(frozen);
        return const SentReply('c2', 'message');
      },
    );
    addTearDown(box.dispose);
    box.add(guest, const Content('Hello'), send: false);
    final r = box.requests.single;
    expect(box.held(r), isTrue);
    expect(box.resume(r.key), isFalse);
    expect(r.json['authorityGeneration'], '1');
    box.add({
      ...request,
      'commandId': 'c2',
      'clientMessageId': 'm2',
      'authorityGeneration': '2',
    }, const Content('Next'));
    await Future<void>.delayed(Duration.zero);
    expect(sent.single['commandId'], 'c2');
  });

  // Fault: a restart, and the yes still stands. Send signs the same words
  // with the offer of this run.
  test('Send signs an expired guest message anew, once', () async {
    var offer = 'free-v1:one';
    String? agreed = 'free-v1';
    final sent = <Map<String, Object?>>[];
    final box = Outbox(
      DraftStore(tempDir()),
      generation: () => '1',
      freeRoute: () => agreed,
      freeOffer: () => offer,
      onSend: (frozen) async {
        sent.add(frozen);
        return (frozen['guest']! as Map)['offer'] == 'free-v1:one'
            ? const RefusedReply('expired')
            : const SentReply('c2', 'message');
      },
    );
    addTearDown(box.dispose);
    box.add({
      ...guest,
      'guest': {'offer': offer, 'digest': 'sha256:x'},
    }, const Content('Hello'));
    await Future<void>.delayed(Duration.zero);
    final r = box.requests.single;
    offer = 'free-v1:two';
    box.reached();
    expect(sent, hasLength(1));
    // Turned off, or another route: never.
    agreed = '';
    expect(box.resume(r.key), isFalse);
    agreed = 'free-v1';
    offer = 'free-v2:one';
    expect(box.resume(r.key), isFalse);
    offer = 'free-v1:two';
    expect(box.resume(r.key), isTrue);
    await Future<void>.delayed(Duration.zero);
    expect(sent.last['guest'], {'offer': 'free-v1:two', 'digest': 'sha256:x'});
    expect(sent.last['commandId'], isNot('c'));
    expect(sent.last['clientMessageId'], 'm');
    expect(box.statusOf(r), RequestStatus.sent);
  });

  // Misuse: turned off while a message still waits.
  test('a waiting guest message does not leave after Turn off', () async {
    final sent = <Map<String, Object?>>[];
    final box = Outbox(
      DraftStore(tempDir()),
      generation: () => '1',
      freeRoute: () => '',
      onSend: (frozen) async {
        sent.add(frozen);
        return null;
      },
    );
    addTearDown(box.dispose);
    box.add(guest, const Content('Hello'));
    await Future<void>.delayed(Duration.zero);
    box.reached();
    expect(box.resume(box.requests.single.key), isFalse);
    expect(sent, isEmpty);
  });

  // Fault: the program could not be reached. Saying the request arrived would
  // lose it.
  test('an unreachable program has received nothing', () async {
    final box = Outbox(
      DraftStore(tempDir()),
      onSend: (_) async => const UnreachableReply(),
    );
    addTearDown(box.dispose);
    box.add(request, const Content('Hello'));
    await Future<void>.delayed(Duration.zero);
    expect(box.requests.single.delivered, isFalse);
    expect(box.statusOf(box.requests.single), RequestStatus.unknown);
  });

  test('a request is on disk before anything leaves this device', () async {
    final store = DraftStore(tempDir());
    var savedAtSend = false;
    final transfer = ManualTransfer(
      onStart: () => expect(store.outbox(), hasLength(1)),
    );
    final box = Outbox(
      store,
      transfer: transfer,
      onSend: (frozen) async {
        savedAtSend = store.outbox().length == 1;
        return null;
      },
    );
    addTearDown(box.dispose);
    expect(box.add(request, content), isTrue);
    expect(store.outbox(), hasLength(1));
    expect(transfer.started, hasLength(1));
    transfer.tell(
      TransferUpdate(transfer.started.single.$1, 'available', digest: digestA),
    );
    await Future<void>.delayed(Duration.zero);
    expect(savedAtSend, isTrue);
  });

  test('a copy that has not reported yet can be stopped', () {
    final transfer = ManualTransfer();
    final box = Outbox(DraftStore(tempDir()), transfer: transfer);
    addTearDown(box.dispose);
    box.add(request, content);
    final r = box.requests.single;
    final attempt = transfer.started.single.$1;
    expect(box.stop(r.key, file.id), isTrue);
    transfer.tell(TransferUpdate(attempt, 'transferring', progress: .7));
    transfer.tell(TransferUpdate(attempt, 'available', digest: digestA));
    expect(transfer.cancelled, [attempt]);
    expect(box.copyOf(r, file).state, CopyState.stopped);
  });

  test('news of an earlier attempt changes nothing', () async {
    final transfer = ManualTransfer();
    final sent = <Map<String, Object?>>[];
    final box = Outbox(
      DraftStore(tempDir()),
      transfer: transfer,
      onSend: (f) async {
        sent.add(f);
        return null;
      },
    );
    addTearDown(box.dispose);
    box.add(request, content);
    final r = box.requests.single;
    final first = transfer.started.single.$1;
    box.stop(r.key, file.id);
    box.resume(r.key);
    final second = transfer.started.last.$1;
    transfer.tell(TransferUpdate(first, 'failed'));
    transfer.tell(TransferUpdate(first, 'available', digest: digestA));
    expect(box.copyOf(r, file).state, CopyState.copying);
    transfer.tell(TransferUpdate(second, 'available', digest: digestB));
    await Future<void>.delayed(Duration.zero);
    expect(sent, hasLength(1));
    expect((sent.single['parts'] as List).single['digest'], digestB);
  });

  test('a request waits for the one above it', () async {
    final transfer = ManualTransfer();
    final pending = Completer<void>();
    final sent = <String>[];
    final box = Outbox(
      DraftStore(tempDir()),
      transfer: transfer,
      onSend: (f) async {
        sent.add(f['clientMessageId'] as String);
        if (f['clientMessageId'] == 'm') await pending.future;
        return const ChatReply('1');
      },
    );
    addTearDown(box.dispose);
    box.add(request, content);
    box.add({'clientMessageId': 'b'}, const Content('B'));
    box.add({'clientMessageId': 'c', 'channelId': 'other'}, const Content('C'));
    expect(sent, ['c']);
    expect(box.statusOf(box.requests[1]), RequestStatus.behind);
    final firstAttempt = transfer.started.single.$1;
    transfer.tell(
      TransferUpdate(firstAttempt, 'failed', detail: 'interrupted'),
    );
    expect(sent, ['c']);
    expect(box.retry(box.requests.first.key, file.id), isTrue);
    expect(transfer.started.last.$1, isNot(firstAttempt));
    expect(box.stop(box.requests.first.key, file.id), isTrue);
    expect(sent, ['c']);
    expect(box.resume(box.requests.first.key), isTrue);
    transfer.tell(
      TransferUpdate(transfer.started.last.$1, 'available', digest: digestA),
    );
    expect(sent, ['c', 'm']);
    pending.complete();
    await Future<void>.delayed(Duration.zero);
    expect(sent, ['c', 'm', 'b']);
  });

  test('a finished copy is written down and not made again', () {
    final dir = tempDir();
    final transfer = ManualTransfer();
    final first = Outbox(DraftStore(dir), transfer: transfer);
    const other = Ref(
      kind: 'attachment',
      id: 'other',
      version: '1',
      label: 'b',
      handle: '/b',
    );
    first.add(request, const Content('', [], [], [file, other]));
    transfer.tell(
      TransferUpdate(transfer.started.first.$1, 'available', digest: digestA),
    );
    first.dispose();
    final resumed = ManualTransfer();
    final box = Outbox(DraftStore(dir), transfer: resumed);
    addTearDown(box.dispose);
    final r = box.requests.single;
    expect(box.copyOf(r, r.files.first).state, CopyState.ready);
    expect(box.copyOf(r, r.files.last).state, CopyState.stopped);
    expect(resumed.started, isEmpty);
    expect(box.resume(r.key), isTrue);
    expect(resumed.started.single.$2.name, 'b');
  });

  test('removing the last file of a request without words removes the request, with Undo', () {
    final box = Outbox(DraftStore(tempDir()));
    addTearDown(box.dispose);
    box.add(request, content, send: false);
    final key = box.requests.single.key;
    expect(box.removeFile(key, file.id), isTrue);
    expect(box.requests, isEmpty);
    expect(box.undoRemove(), isTrue);
    expect(box.requests.single.key, key);
    expect(box.copyOf(box.requests.single, file).state, CopyState.stopped);
  });

  test('a revoked file stops, loses its name and holds its request', () {
    final store = DraftStore(tempDir());
    final transfer = ManualTransfer();
    final box = Outbox(store, transfer: transfer);
    addTearDown(box.dispose);
    box.add(request, content);
    final r = box.requests.single;
    final attempt = transfer.started.single.$1;
    box.revoke(file.id, file.version);
    expect(transfer.cancelled, [attempt]);
    expect(r.files.single.unavailable, isTrue);
    expect((store.outbox().single['parts'] as List).single['name'], isNull);
    expect(box.statusOf(r), RequestStatus.needsYou);
  });

  test('an unreadable entry is kept through an add and a remove', () {
    final store = DraftStore(tempDir());
    final unknown = {
      'parts': [
        {'kind': 'future'},
      ],
      'extra': 'keep',
    };
    expect(store.saveOutbox([unknown]), isTrue);
    final box = Outbox(store);
    addTearDown(box.dispose);
    expect(box.requests.single.content, isNull);
    box.add(request, const Content('hello'), send: false);
    box.remove(box.requests.last.key);
    expect(store.outbox().single, unknown);
  });

  test('a copy that cannot be written down is not sent', () async {
    final store = FailingStore(tempDir())..fail = false;
    final transfer = ManualTransfer();
    final sent = <Map<String, Object?>>[];
    final box = Outbox(
      store,
      transfer: transfer,
      onSend: (f) async {
        sent.add(f);
        return null;
      },
    );
    addTearDown(box.dispose);
    box.add(request, content);
    final r = box.requests.single;
    store.fail = true;
    transfer.tell(
      TransferUpdate(transfer.started.single.$1, 'available', digest: digestA),
    );
    expect(box.copyOf(r, file).reason, 'interrupted');
    expect(sent, isEmpty);
    store.fail = false;
    expect(box.retry(r.key, file.id), isTrue);
    transfer.tell(
      TransferUpdate(transfer.started.last.$1, 'available', digest: digestB),
    );
    await Future<void>.delayed(Duration.zero);
    expect(sent, hasLength(1));
  });

  test('a failed save starts and sends nothing', () {
    final store = FailingStore(tempDir());
    final transfer = ManualTransfer();
    var sent = 0;
    final box = Outbox(
      store,
      transfer: transfer,
      onSend: (_) async {
        sent++;
        return null;
      },
    );
    addTearDown(box.dispose);
    expect(box.add(request, content), isFalse);
    expect(box.requests, isEmpty);
    expect(transfer.started, isEmpty);
    expect(sent, 0);
  });

  test('a refusal holds later requests until it is removed', () async {
    final sent = <String>[];
    final box = Outbox(
      DraftStore(tempDir()),
      onSend: (f) async {
        final id = f['clientMessageId'] as String;
        sent.add(id);
        if (id == 'a') return const RefusedReply('unavailable');
        throw const FileSystemException('lost');
      },
    );
    addTearDown(box.dispose);
    box.add({'clientMessageId': 'a'}, const Content('a'));
    box.add({'clientMessageId': 'b'}, const Content('b'));
    await Future<void>.delayed(Duration.zero);
    expect(sent, ['a']);
    expect(box.statusOf(box.requests.first), RequestStatus.refused);
    box.remove(box.requests.first.key);
    await Future<void>.delayed(Duration.zero);
    expect(sent, ['a', 'b']);
    expect(box.requests.single.answer, isNull);
  });

  test('a file starts only once while it is copying', () {
    final transfer = ManualTransfer();
    final box = Outbox(DraftStore(tempDir()), transfer: transfer);
    addTearDown(box.dispose);
    box.add(request, content);
    final r = box.requests.single;
    expect(box.resume(r.key), isFalse);
    expect(box.retry(r.key, file.id), isFalse);
    expect(transfer.started, hasLength(1));
  });

  test('remove and Undo bring a request back at rest', () async {
    final transfer = ManualTransfer();
    final sent = <String>[];
    final box = Outbox(
      DraftStore(tempDir()),
      transfer: transfer,
      onSend: (f) async {
        sent.add(f['clientMessageId'] as String);
        return null;
      },
    );
    addTearDown(box.dispose);
    box.add(request, content);
    box.add({'clientMessageId': 'b'}, const Content('waiting'));
    final waiting = box.requests.last;
    expect(box.remove(waiting.key), isTrue);
    expect(box.undoRemove(), isTrue);
    expect(box.requests.last.id, 'b');
    final first = box.requests.first;
    expect(box.remove(first.key), isTrue);
    expect(transfer.cancelled, hasLength(1));
    expect(box.undoRemove(), isTrue);
    expect(box.requests.first.id, 'm');
    expect(box.copyOf(first, file).state, CopyState.stopped);
    await Future<void>.delayed(Duration.zero);
    expect(sent, isEmpty);
  });

  test('revocation survives undo of a removed request', () {
    final store = DraftStore(tempDir());
    final box = Outbox(store);
    addTearDown(box.dispose);
    box.add(request, content, send: false);
    final r = box.requests.single;
    box.remove(r.key);
    box.revoke(file.id, file.version);
    box.undoRemove();
    expect(box.requests.single.files.single.unavailable, isTrue);
    expect(box.statusOf(box.requests.single), RequestStatus.needsYou);
  });

  test('failed files can be replaced or removed with new identities', () {
    final transfer = ManualTransfer();
    final box = Outbox(DraftStore(tempDir()), transfer: transfer);
    addTearDown(box.dispose);
    box.add(request, const Content('words', [], [], [file]));
    final r = box.requests.single;
    transfer.tell(
      TransferUpdate(transfer.started.single.$1, 'failed', detail: 'missing'),
    );
    expect(box.statusOf(r), RequestStatus.needsYou);
    const replacement = Ref(
      kind: 'attachment',
      id: 'replacement',
      version: '2',
      label: 'new',
      handle: '/new',
    );
    expect(box.replaceFile(r.key, file.id, replacement), isTrue);
    expect(r.id, isNot('m'));
    final replacedId = r.id;
    expect(box.removeFile(r.key, replacement.id), isTrue);
    expect(r.id, isNot(replacedId));
    expect(transfer.cancelled, hasLength(1));
  });

  test('an update notice holds its channel and is delivered once', () async {
    final replies = <HostReply>[];
    final sent = <String>[];
    final box = Outbox(
      DraftStore(tempDir()),
      onSend: (f) async {
        sent.add(f['clientMessageId'] as String);
        return const UpdateNeededReply();
      },
      onReply: replies.add,
    );
    addTearDown(box.dispose);
    box.add({'clientMessageId': 'a'}, const Content('a'));
    box.add({'clientMessageId': 'b'}, const Content('b'));
    await Future<void>.delayed(Duration.zero);
    expect(sent, ['a']);
    expect(replies.single, isA<UpdateNeededReply>());
    expect(box.statusOf(box.requests.first), RequestStatus.updateNeeded);
    expect(box.requests, hasLength(2));
  });

  test('a missing handle and unavailable items are never sent', () async {
    final transfer = ManualTransfer();
    final sent = <Map<String, Object?>>[];
    final box = Outbox(
      DraftStore(tempDir()),
      transfer: transfer,
      onSend: (f) async {
        sent.add(f);
        return null;
      },
    );
    addTearDown(box.dispose);
    const missing = Ref(
      kind: 'attachment',
      id: 'missing',
      version: '1',
      label: 'gone',
    );
    box.add(request, const Content('words', [], [], [missing]));
    final r = box.requests.single;
    expect(box.copyOf(r, missing).reason, 'missing');
    expect(box.needsYouCount(r), 1);
    expect(transfer.started, isEmpty);
    expect(sent, isEmpty);
    expect(box.removeFile(r.key, missing.id), isTrue);
    await Future<void>.delayed(Duration.zero);
    expect(sent, hasLength(1));
  });

  test('failed writes change no request, and Stop still stops', () {
    final store = FailingStore(tempDir())..fail = false;
    final transfer = ManualTransfer();
    final box = Outbox(store, transfer: transfer);
    addTearDown(box.dispose);
    box.add(request, content);
    final r = box.requests.single;
    store.fail = true;
    expect(box.remove(r.key), isFalse);
    expect(box.replaceFile(r.key, file.id, file), isFalse);
    expect(box.removeFile(r.key, file.id), isFalse);
    expect(transfer.cancelled, isEmpty);
    expect(box.copyOf(r, file).state, CopyState.copying);
    expect(box.stop(r.key, file.id), isTrue);
    expect(transfer.cancelled, hasLength(1));
    expect(box.requests.single.id, 'm');
  });

  test('disposing cancels copies and ignores a late host reply', () async {
    final transfer = ManualTransfer();
    final pending = Completer<HostReply?>();
    final replies = <HostReply>[];
    final box = Outbox(
      DraftStore(tempDir()),
      transfer: transfer,
      onSend: (_) => pending.future,
      onReply: replies.add,
    );
    box.add({'clientMessageId': 'text'}, const Content('text'));
    box.add({'clientMessageId': 'file', 'channelId': 'other'}, content);
    final attempt = transfer.started.single.$1;
    box.dispose();
    pending.complete(const UpdateNeededReply());
    await Future<void>.delayed(Duration.zero);
    expect(transfer.cancelled, [attempt]);
    expect(replies, isEmpty);
  });

  test('content removes a sentence item and shifts formatting', () {
    const mention = Ref.reference('skill', 'id', '1', 'name');
    const c = Content('a${placeholder}bc', [Mark('bold', 2, 4)], [mention]);
    final next = c.without('id');
    expect(next.text, 'abc');
    expect(next.marks, [const Mark('bold', 1, 3)]);
    expect(next.refs, isEmpty);
    expect(c.refs, hasLength(1));
  });

  test('an in-flight handover rejects changes and is not retried', () async {
    final pending = Completer<HostReply?>();
    var count = 0;
    final box = Outbox(
      DraftStore(tempDir()),
      onSend: (_) {
        count++;
        return pending.future;
      },
    );
    addTearDown(box.dispose);
    box.add(request, const Content('words'));
    final r = box.requests.single;
    expect(box.remove(r.key), isFalse);
    expect(box.resume(r.key), isFalse);
    expect(box.retry(r.key, file.id), isFalse);
    pending.complete(null);
    await Future<void>.delayed(Duration.zero);
    expect(box.statusOf(r), RequestStatus.unknown);
    expect(box.resume(r.key), isFalse);
    expect(count, 1);
    expect(box.requests, hasLength(1));
  });

  test('copy progress is clamped and a digest is required', () {
    final transfer = ManualTransfer();
    final box = Outbox(DraftStore(tempDir()), transfer: transfer);
    addTearDown(box.dispose);
    box.add(request, content);
    final r = box.requests.single;
    final attempt = transfer.started.single.$1;
    transfer.tell(TransferUpdate(attempt, 'transferring', progress: 2));
    expect(box.copyOf(r, file).progress, 1);
    transfer.tell(TransferUpdate(attempt, 'available'));
    expect(box.copyOf(r, file).state, CopyState.failed);
    expect(box.copyOf(r, file).reason, 'interrupted');
  });

  test('a failed revocation write is stored by the next successful write', () {
    final store = FailingStore(tempDir())..fail = false;
    final transfer = ManualTransfer();
    final box = Outbox(store, transfer: transfer);
    addTearDown(box.dispose);
    box.add(request, content);
    final r = box.requests.single;
    store.fail = true;
    box.revoke(file.id, file.version);
    expect(r.files.single.unavailable, isTrue);
    expect(transfer.cancelled, hasLength(1));
    store.fail = false;
    box.add({'clientMessageId': 'other'}, const Content('text'), send: false);
    final part = (store.outbox().first['parts'] as List).single as Map;
    expect(part['name'], isNull);
    expect(part['digest'], isNull);
  });

  const skill = Ref.reference('skill', 's', '1', 'Menu');
  const named = Content(placeholder, [], [skill]);

  for (final (reply, status) in const [
    (ChatReply('1'), RequestStatus.sent),
    (null, RequestStatus.unknown),
  ]) {
    test('a request that may have arrived never says it was not sent '
        '($status)', () async {
      final box = Outbox(DraftStore(tempDir()), onSend: (_) async => reply);
      addTearDown(box.dispose);
      box.add(request, named);
      await Future<void>.delayed(Duration.zero);
      final r = box.requests.single;
      box.revoke('s', '1');
      expect(box.statusOf(r), status);
    });
  }

  for (final (reply, status) in const [
    (ChatReply('1'), RequestStatus.sent),
    (null, RequestStatus.unknown),
  ]) {
    test('a request that may have arrived loses no item and keeps its ID '
        '($status)', () async {
      final box = Outbox(DraftStore(tempDir()), onSend: (_) async => reply);
      addTearDown(box.dispose);
      box.add(request, const Content('Use $placeholder', [], [skill]));
      await Future<void>.delayed(Duration.zero);
      final r = box.requests.single;
      box.revoke('s', '1');
      expect(box.removeFile(r.key, 's'), isFalse);
      expect(r.id, 'm');
      expect(box.statusOf(r), status);
    });
  }

  // Fault: from the third look on 27 December 2026. Old words went while
  // the person was changing them, and later messages waited behind them.
  test('an uncertain request does not go while it is being changed', () async {
    final sent = <String>[];
    final box = Outbox(
      DraftStore(tempDir()),
      onSend: (frozen) async {
        sent.add(((frozen['parts'] as List).first as Map)['text'] as String);
        return null;
      },
    );
    addTearDown(box.dispose);
    box.add(request, const Content('Order 100 boxes'));
    await Future<void>.delayed(Duration.zero);
    final first = box.requests.first;
    expect(box.beginEdit(first.key), isTrue);
    box.add({'clientMessageId': 'later'}, const Content('Later'));
    box.reached();
    await Future<void>.delayed(Duration.zero);
    expect(sent, ['Order 100 boxes']);
    box.replace('m', {
      'clientMessageId': 'changed',
    }, const Content('Order 10 boxes'));
    await Future<void>.delayed(Duration.zero);
    expect(sent, ['Order 100 boxes', 'Order 10 boxes']);
  });

  test('a request brought back waits for Send, which frees the next', () async {
    final answer = Completer<HostReply?>();
    var asked = 0;
    final box = Outbox(
      DraftStore(tempDir()),
      onSend: (_) =>
          ++asked == 1 ? answer.future : Future.value(const ChatReply('1')),
    );
    addTearDown(box.dispose);
    box.add(request, const Content('A'));
    box.add({'clientMessageId': 'b'}, const Content('B'));
    final [first, second] = box.requests;
    box.remove(second.key);
    box.undoRemove();
    answer.complete(const ChatReply('1'));
    await Future<void>.delayed(Duration.zero);
    box.add({'clientMessageId': 'c'}, const Content('C'));
    expect(box.statusOf(first), RequestStatus.sent);
    expect(box.statusOf(second), RequestStatus.saved);
    expect(box.statusOf(box.requests.last), RequestStatus.behind);
    expect(box.resume(second.key), isTrue);
    await Future<void>.delayed(Duration.zero);
    expect(asked, 3);
    expect(box.requests.map(box.statusOf), everyElement(RequestStatus.sent));
    expect(box.resume(second.key), isFalse);
  });

  test('an answered request is still sent after a restart', () async {
    final dir = tempDir();
    var asked = 0;
    Outbox open() => Outbox(
      DraftStore(dir),
      onSend: (_) async {
        asked++;
        return const ChatReply('1');
      },
    );
    final box = open();
    box.add(request, const Content('A'));
    await Future<void>.delayed(Duration.zero);
    box.dispose();
    final after = open();
    addTearDown(after.dispose);
    expect(after.statusOf(after.requests.single), RequestStatus.sent);
    // And it holds nothing behind it.
    after.add({'clientMessageId': 'b'}, const Content('B'));
    await Future<void>.delayed(Duration.zero);
    expect(asked, 2);
  });

  test('requests can still be saved after a revocation rewrote them', () {
    final box = Outbox(DraftStore(tempDir()));
    addTearDown(box.dispose);
    box.add(request, named);
    expect(box.revoke('s', '1'), isTrue);
    expect(box.add({'clientMessageId': 'b'}, const Content('B')), isTrue);
  });

  test('a name the disk still holds stays off the screen', () {
    final dir = tempDir();
    final store = _Stuck(dir);
    final box = Outbox(store);
    addTearDown(box.dispose);
    box.add(request, named);
    store.stuck = true;
    box.revoke('s', '1');
    // The process stops here, with the old list still on disk.
    final after = Outbox(DraftStore(dir));
    addTearDown(after.dispose);
    final ref = after.requests.single.content!.refs.single;
    expect(ref.unavailable, isTrue);
    expect(ref.label, isEmpty);
  });

  test('a copy belongs to the computer it was started for', () async {
    final transfer = _Moving();
    var asked = 0;
    final box = Outbox(
      DraftStore(tempDir()),
      transfer: transfer,
      onSend: (_) async {
        asked++;
        return null;
      },
    );
    addTearDown(box.dispose);
    box.add(request, content);
    transfer.computer = 'Rented';
    transfer.tell(
      TransferUpdate(transfer.started.single.$1, 'available', digest: digestA),
    );
    await Future<void>.delayed(Duration.zero);
    final r = box.requests.single;
    expect(box.copyOf(r, r.files.single).state, CopyState.stopped);
    expect(asked, 0);
  });
}

/// Takes no new list of requests, as when only that file is held.
class _Stuck extends DraftStore {
  _Stuck(super.directory);
  bool stuck = false;
  @override
  bool write(File file, String text) =>
      !(stuck && file.path.endsWith('outbox.json')) && super.write(file, text);
}

class _Moving extends ManualTransfer {
  @override
  String computer = 'Studio';
}
