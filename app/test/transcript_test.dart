import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/outbox.dart';
import 'package:sandy/transcript.dart';

import 'support.dart';

final digest = 'sha256:${'a' * 64}';
const spoken = 'Lima belas ribu.\nKirim sekarang.';

Ref voice({
  String id = 'note',
  String name = 'note.wav',
  String? hash,
  String state = 'available',
}) => Ref(
  kind: 'attachment',
  id: id,
  version: '1',
  label: name,
  digest: hash ?? digest,
  state: state,
);

Transcript words({
  String id = 'note',
  String version = '1',
  String? hash,
  String language = 'id',
  String text = spoken,
}) => Transcript(
  itemId: id,
  version: version,
  digest: hash ?? digest,
  language: language,
  text: text,
);

Content holding(Ref file, [String text = '']) => Content(text, [], [], [file]);

const request = {'commandId': 'c', 'clientMessageId': 'm'};

void main() {
  // Use, U35: a person corrected the words of a voice note and sends them.
  test('confirmed words go to the host with their file and no more', () {
    final ref = voice().withTranscript(words())!;
    expect(ref.toPart(forHost: true), {
      'kind': 'attachment',
      'itemId': 'note',
      'name': 'note.wav',
      'version': '1',
      'digest': digest,
      'transcript': words().toJson(),
    });
    final sent = holding(ref, 'What did they say?').parts(forHost: true);
    expect(sent.last['transcript'], words().toJson());
  });

  // Use, U35: the app is closed and opened again before sending.
  test('confirmed words survive a draft on disk', () {
    final draft = ComposerDraft(
      draftId: 'd',
      content: holding(voice().withTranscript(words())!),
    );
    final json = (jsonDecode(jsonEncode(draft.toJson())) as Map)
        .cast<String, Object?>();
    final back = ComposerDraft.fromJson(json).content.files.single;
    expect(back.transcript, words());
    expect(back.sendableTranscript, words());
  });

  // Misuse, U09: words for another file, language, size or kind of file.
  test('words that do not belong to the uploaded file are refused', () {
    final file = voice();
    final refused = <String, Ref?>{
      'item': file.withTranscript(words(id: 'other')),
      'version': file.withTranscript(words(version: '2')),
      'digest': file.withTranscript(words(hash: 'sha256:${'b' * 64}')),
      'language': file.withTranscript(words(language: 'fr')),
      'blank': file.withTranscript(words(text: ' \n\t ')),
      'nul': file.withTranscript(words(text: 'a\u0000b')),
      'surrogate': file.withTranscript(words(text: 'a\ud800')),
      'long': file.withTranscript(words(text: 'x' * (maxTranscriptBytes + 1))),
      // 2 bytes each: the limit counts bytes, not characters.
      'bytes': file.withTranscript(words(text: 'é' * 8193)),
      'not audio': voice(name: 'note.txt').withTranscript(words()),
      'no extension': voice(name: 'wav').withTranscript(words()),
      'not on the computer': voice(state: 'attached').withTranscript(words()),
      'taken back': voice().revoked().withTranscript(words()),
      'upper case hash': voice(hash: 'sha256:${'A' * 64}')
          .withTranscript(words(hash: 'sha256:${'A' * 64}')),
      'reference': const Ref.reference(
        'skill',
        'note',
        '1',
        'x',
      ).withTranscript(words()),
    };
    for (final MapEntry(:key, :value) in refused.entries) {
      expect(value, isNull, reason: key);
    }
    expect(
      file.withTranscript(words(text: 'x' * maxTranscriptBytes)),
      isNotNull,
    );
    expect(voice(name: 'NOTE.M4A').withTranscript(words()), isNotNull);
  });

  // Fault: a changed file keeps the old words in a draft saved earlier.
  test('words stay home when the file is no longer the confirmed one', () {
    final ref = voice().withTranscript(words())!;
    final changed = Ref(
      kind: 'attachment',
      id: 'note',
      version: '1',
      label: 'note.wav',
      digest: 'sha256:${'b' * 64}',
      state: 'available',
      transcript: ref.transcript,
    );
    final renamed = ref.renamed('note.txt');
    final other = Ref(
      kind: 'attachment',
      id: 'note',
      version: '2',
      label: 'note.wav',
      digest: digest,
      state: 'available',
      transcript: ref.transcript,
    );
    for (final r in [changed, renamed, other, ref.revoked()]) {
      expect(r.toPart(forHost: true).containsKey('transcript'), isFalse);
      expect(
        holding(r).unsentTranscripts,
        r.transcript == null ? isEmpty : [r],
      );
    }
    expect(holding(ref).unsentTranscripts, isEmpty);
  });

  // Misuse, U09: a copy under a new ID is another item.
  test('a copy of a file does not carry the words', () {
    final ref = voice().withTranscript(words())!;
    final again = ref.again();
    expect(again.id, isNot(ref.id));
    expect(again.transcript, isNull);
    expect(jsonEncode(again.toPart()), isNot(contains('Lima')));
    // Words that the host cannot read stay with the original too.
    final foreign = Ref.fromPart({
      ...voice().toPart(),
      'transcript': {...words().toJson(), 'x': 1},
    });
    expect(jsonEncode(foreign.again().toPart()), isNot(contains('Lima')));
  });

  // Misuse, U09: the host refuses the same copy twice when it has words.
  test('the same name and digest twice sends no words', () {
    final ref = voice().withTranscript(words())!;
    final twin = voice(id: 'twin');
    final content = Content('', [], [], [ref, twin]);
    expect(
      content.parts(forHost: true).any((p) => p.containsKey('transcript')),
      isFalse,
    );
    expect(content.unsentTranscripts, [ref]);
  });

  // Fault: a newer client wrote words in a shape this one cannot send.
  test('words and fields of a newer client are kept and never sent', () {
    final raw = <String, Object?>{
      'kind': 'attachment',
      'itemId': 'note',
      'name': 'note.wav',
      'version': '1',
      'digest': digest,
      'state': 'available',
      'transcript': {...words().toJson(), 'allowApple': true},
      'future': [1, 2],
    };
    final ref = Ref.fromPart(raw);
    expect(ref.transcript, isNull);
    expect(ref.toPart(), raw);
    expect(ref.toPart(forHost: true).containsKey('transcript'), isFalse);
    // The person's own words replace them; clearing leaves nothing behind.
    final mine = ref.withTranscript(words())!;
    expect(mine.toPart()['transcript'], words().toJson());
    expect(mine.toPart()['future'], [1, 2]);
    expect(ref.withoutTranscript().toPart().containsKey('transcript'), isFalse);
    expect(
      mine.withoutTranscript().toPart().containsKey('transcript'),
      isFalse,
    );
  });

  // Use, U35: words and text share the same 48 KiB in one request.
  test('measure counts words with the text', () {
    final ref = voice().withTranscript(words(text: 'é' * 4))!;
    expect(holding(ref, 'abc').measure().text, 3 + 8);
    final files = <Ref>[];
    for (var i = 0; i < 3; i++) {
      final hash = 'sha256:${'$i' * 64}';
      files.add(
        voice(id: 'n$i', name: 'n$i.wav', hash: hash).withTranscript(
          words(id: 'n$i', hash: hash, text: 'x' * maxTranscriptBytes),
        )!,
      );
    }
    final content = Content('x', [], [], files);
    expect(content.measure().text, 3 * 16384 + 1);
    expect(content.measure().text, greaterThan(maxTextBytes));
  });

  // Use, U35: the content applies and clears words on an uploaded file.
  test('content applies and clears words by file', () {
    final content = holding(voice());
    expect(content.withTranscript('other', words()), isNull);
    expect(content.withTranscript('note', words(version: '2')), isNull);
    final set = content.withTranscript('note', words())!;
    expect(set.files.single.transcript, words());
    expect(set.withoutTranscript('note').files.single.transcript, isNull);
  });

  // Misuse, U09: a taken-back source leaves no words in any stored file.
  test('taking a file back removes its words from disk', () {
    final store = DraftStore(tempDir());
    const scope = DraftScope();
    final file = voice().withTranscript(words())!;
    store.save(scope, ComposerDraft(draftId: 'd', content: holding(file)));
    final box = Outbox(store);
    addTearDown(box.dispose);
    box.add(request, holding(file), send: false);
    expect(store.fileFor(scope).readAsStringSync(), contains('Lima'));
    expect(jsonEncode(store.outbox()), contains('Lima'));
    box.revoke('note', '1');
    expect(store.fileFor(scope).readAsStringSync(), isNot(contains('Lima')));
    expect(jsonEncode(store.outbox()), isNot(contains('Lima')));
    expect(jsonEncode(box.requests.single.frozen), isNot(contains('Lima')));
  });

  // Use, U35: the request is saved, the app restarts, then it is sent.
  test('the outbox sends confirmed words after a restart', () async {
    final store = DraftStore(tempDir());
    final first = Outbox(store);
    first.add(request, holding(voice().withTranscript(words())!), send: false);
    first.dispose();
    final sent = <Map<String, Object?>>[];
    final box = Outbox(
      store,
      onSend: (frozen) async {
        sent.add(frozen);
        return const SentReply('c', 'message');
      },
    );
    addTearDown(box.dispose);
    expect(box.resume(box.requests.single.key), isTrue);
    await Future<void>.delayed(Duration.zero);
    final part = (sent.single['parts']! as List).single as Map;
    expect(part['transcript'], words().toJson());
    expect(
      part.keys,
      unorderedEquals([
        'kind',
        'itemId',
        'name',
        'version',
        'digest',
        'transcript',
      ]),
    );
  });

  // Fault, Misuse: a saved list that was edited or came from elsewhere.
  test('the outbox filters words that do not belong when it sends', () {
    final store = DraftStore(tempDir());
    Map<String, Object?> saved(Object? note) => {
      ...request,
      'parts': [
        {...voice().toPart(forHost: true), 'transcript': note},
      ],
    };
    final stale = {...words().toJson(), 'digest': 'sha256:${'b' * 64}'};
    for (final note in [
      stale,
      'text',
      {...words().toJson(), 'x': 1},
    ]) {
      expect(store.saveOutbox([saved(note)]), isTrue);
      final r = Outbox(store).requests.single;
      expect(jsonEncode(r.frozen), isNot(contains('Lima')));
      // What was saved stays as it is.
      expect(r.json['parts'], saved(note)['parts']);
    }
    expect(store.saveOutbox([saved(words().toJson())]), isTrue);
    final ok = Outbox(store).requests.single.frozen['parts']! as List;
    expect((ok.single as Map)['transcript'], words().toJson());
  });

  // Use, U35: the parent confirms words on a file already in a request.
  test('the outbox applies, refuses and clears words on a saved file', () {
    final store = DraftStore(tempDir());
    final box = Outbox(store);
    addTearDown(box.dispose);
    box.add(request, holding(voice()), send: false);
    final key = box.requests.single.key;
    expect(box.setTranscript(key, 'note', words(id: 'other')), isFalse);
    expect(box.setTranscript(key, 'missing', words()), isFalse);
    expect(jsonEncode(store.outbox()), isNot(contains('Lima')));
    expect(box.setTranscript(key, 'note', words()), isTrue);
    expect(box.requests.single.files.single.transcript, words());
    expect(jsonEncode(store.outbox()), contains('Lima'));
    expect(box.setTranscript(key, 'note', null), isTrue);
    expect(box.requests.single.files.single.transcript, isNull);
    expect(jsonEncode(store.outbox()), isNot(contains('Lima')));
  });
}
