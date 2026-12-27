// Use U35 and Fault. A note picked on this computer stays in the draft until
// Send. These bytes are fictional and never reach a real speech service.
import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/computer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/outbox.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/transcript.dart';
import 'package:sandy/work.dart';

import 'support.dart';

const _bytes = [4, 5, 6];
final _digest = 'sha256:${sha256.convert(_bytes)}';
const _corrected = 'Lima puluh ribu.';

class _Receiver extends FixtureHostClient {
  _Receiver() : super([]);
  int calls = 0;
  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    calls++;
    return const InputReply('v', '1', 3, true);
  }
}

class _Local implements Transcriber {
  final calls = <Transcript>[];

  @override
  Future<Transcribed> transcribe({
    required Uint8List bytes,
    required String name,
    required String itemId,
    required String version,
    required String digest,
    required String language,
  }) async {
    expect(bytes, _bytes);
    expect(name, 'memo.wav');
    expect(digest, _digest);
    final note = Transcript(
      itemId: itemId,
      version: version,
      digest: digest,
      language: language,
      text: 'Lima belas ribu.',
    );
    calls.add(note);
    return Transcribed.words(note);
  }

  @override
  void cancel() {}
}

Future<void> _press(WidgetTester tester, String key) async {
  final target = find.byKey(Key(key));
  expect(target, findsOneWidget, reason: key);
  await tester.ensureVisible(target);
  await tester.pumpAndSettle();
  await tester.tap(target);
  await tester.pumpAndSettle();
}

void main() {
  // Use U35: correct the words, quit, return in another language and send.
  testWidgets('a newly attached note can be checked before sending', (
    tester,
  ) async {
    final dir = tempDir();
    final clock = workClock;
    addTearDown(() => workClock = clock);
    var now = clock();
    workClock = () => now;
    final path = '${dir.path}/memo.wav';
    final voice = _Local();
    final transfer = ManualTransfer();
    final ports = Ports(voice: voice, transfer: transfer);
    final delivered = <Map<String, Object?>>[];
    final app = await pumpApp(tester, DraftStore(dir), ports: ports);
    app.ingest([IncomingFile('memo.wav', _bytes.length, path)]);
    await tester.pumpAndSettle();
    final id = app.composer.files.single.id;
    await _press(tester, 'voice-$id');
    await _press(tester, 'voice-language-id');
    // The file did not even exist until this point.
    expect(voice.calls, isEmpty);
    expect(transfer.started, isEmpty);
    File(path).writeAsBytesSync(_bytes);
    await _press(tester, 'voice-start');
    // The file stream needs real turns. Its callbacks run in the test clock.
    for (var i = 0; i < 100 && voice.calls.isEmpty; i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 10)),
      );
      await tester.pump();
    }
    await tester.pumpAndSettle();
    expect(voice.calls.single.language, 'id');
    expect(app.composer.files.single.transcript, isNull);
    await tester.enterText(find.byKey(const Key('voice-words')), _corrected);
    await _press(tester, 'voice-use');
    final original = app.composer.files.single;
    expect(original.needsCopy, isTrue);
    expect(original.transcript?.text, _corrected);
    expect(app.composer.content.unsentTranscripts, isEmpty);
    expect(app.composer.content.measure().text, utf8.encode(_corrected).length);
    expect(transfer.started, isEmpty);
    app.flush();
    await tester.pumpWidget(const SizedBox());
    final next = await pumpApp(
      tester,
      DraftStore(dir),
      ports: ports,
      languages: ['id'],
      onSend: (frozen) async {
        delivered.add(frozen);
        return null;
      },
    );
    expect(next.composer.files.single.transcript, original.transcript);
    await _press(tester, 'voice-$id');
    expect(
      tester
          .widget<TextField>(find.byKey(const Key('voice-words')))
          .controller!
          .text,
      _corrected,
    );
    await _press(tester, 'voice-close');
    expect(voice.calls, hasLength(1));
    // The second tap on Close must not send the message underneath.
    next.send();
    expect(transfer.started, isEmpty);
    now = now.add(const Duration(seconds: 1));
    next.send();
    await tester.pump();
    final (attempt, file) = transfer.started.single;
    expect(file.expectedDigest, _digest);
    expect(delivered, isEmpty);
    transfer.tell(TransferUpdate(attempt, 'available', digest: _digest));
    await tester.pumpAndSettle();
    final part = (delivered.single['parts']! as List).single as Map;
    expect(part['transcript'], original.transcript!.toJson());
    expect(part['digest'], _digest);
    expect(part, isNot(contains('handle')));
  });

  // Fault: compare the actual bytes before even the first chunk is sent.
  test('transfer checks the recording before contacting the host', () async {
    final audio = File('${tempDir().path}/memo.wav')
      ..writeAsBytesSync([0, 1, 2]);
    final host = _Receiver();
    final transfer = HostTransfer(host);
    final input = IncomingFile(
      'memo.wav',
      3,
      audio.path,
      id: 'v',
      version: '1',
      expectedDigest: _digest,
    );
    final first = transfer.updates.first;
    transfer.start('changed', input);
    expect((await first).detail, 'changed');
    expect(host.calls, 0);
    audio.writeAsBytesSync(_bytes);
    final next = transfer.updates.first;
    transfer.start('original', input);
    expect((await next).digest, _digest);
    expect(host.calls, 1);
  });

  // Fault: bytes changed after review, even to another file of the same size.
  test('a changed copy cannot silently leave without the confirmed words', () {
    final transfer = ManualTransfer();
    final delivered = <Map<String, Object?>>[];
    final box = Outbox(
      DraftStore(tempDir()),
      transfer: transfer,
      onSend: (frozen) async {
        delivered.add(frozen);
        return null;
      },
    );
    addTearDown(box.dispose);
    final file = Ref(
      kind: 'attachment',
      id: 'v',
      version: '1',
      label: 'memo.wav',
      size: 3,
      handle: 'here',
      transcript: Transcript(
        itemId: 'v',
        version: '1',
        digest: _digest,
        language: 'id',
        text: _corrected,
      ),
    );
    box.add({
      'commandId': 'one',
      'clientMessageId': 'm',
    }, Content('', [], [], [file]));
    transfer.tell(
      TransferUpdate(transfer.started.single.$1, 'available', digest: digestB),
    );
    expect(delivered, isEmpty);
    final waiting = box.requests.single;
    expect(box.statusOf(waiting), RequestStatus.needsYou);
    expect(box.copyOf(waiting, waiting.files.single).reason, 'changed');
    expect(waiting.files.single.transcript?.text, _corrected);
    box.reached();
    expect(delivered, isEmpty);
  });
}
