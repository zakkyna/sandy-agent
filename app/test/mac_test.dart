import 'dart:io';

import 'package:file_selector/file_selector.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:sandy/computer.dart';
import 'package:sandy/mac.dart';
import 'package:sandy/ports.dart';

void main() {
  final messenger =
      TestWidgetsFlutterBinding.ensureInitialized().defaultBinaryMessenger;
  const channel = MethodChannel('sandy/mac');

  /// What the Swift side answers, and what it was asked.
  final asked = <MethodCall>[];
  Object? answer;
  setUp(() {
    asked.clear();
    answer = null;
    messenger.setMockMethodCallHandler(channel, (call) async {
      asked.add(call);
      return answer;
    });
  });

  // Fault: the app is closed while a pasted picture is in a draft or waits to
  // be sent, and others were removed again.
  test('at start only what a draft or a waiting request holds stays', () async {
    final root = Directory.systemTemp.createTempSync('sandy-inbox');
    addTearDown(() => root.deleteSync(recursive: true));
    final inbox = Directory('${root.path}/inbox');
    final drafts = Directory('${root.path}/drafts')..createSync();
    File put(String folder) =>
        File('${inbox.path}/$folder/Picture.png')..createSync(recursive: true);
    final drafted = put('AAAA-1');
    final waiting = put('BBBB-2');
    final left = put('CCCC-3');
    File('${drafts.path}/draft-x.json')
        .writeAsStringSync('{"handle":"${drafted.path}"}');
    File('${drafts.path}/outbox.json')
        .writeAsStringSync('[{"handle":"${waiting.path}"}]');

    await openInbox(inbox, drafts);

    expect(drafted.existsSync(), isTrue);
    expect(waiting.existsSync(), isTrue);
    expect(left.parent.existsSync(), isFalse);
    expect(inbox.statSync().modeString(), 'rwx------');
    expect(asked.single.method, 'inbox');
    expect(asked.single.arguments, inbox.path);
  });

  // Use: a request with a pasted picture arrived while the app stays open. A
  // picture of the screen just being taken is named nowhere yet.
  test('after a request only its own unneeded copies go', () {
    final root = Directory.systemTemp.createTempSync('sandy-inbox');
    addTearDown(() => root.deleteSync(recursive: true));
    final inbox = Directory('${root.path}/inbox');
    final drafts = Directory('${root.path}/drafts')..createSync();
    File put(String folder) =>
        File('${inbox.path}/$folder/Picture.png')..createSync(recursive: true);
    final sent = put('AAAA-1');
    final drafted = put('BBBB-2');
    final coming = put('CCCC-3');
    File('${drafts.path}/draft-x.json')
        .writeAsStringSync('{"handle":"${drafted.path}"}');

    tidyInbox(inbox, drafts, [sent.path, drafted.path]);

    expect(sent.parent.existsSync(), isFalse);
    expect(drafted.existsSync(), isTrue);
    expect(coming.existsSync(), isTrue);
  });

  // Use: a picture copied elsewhere and pasted, and words with formatting.
  test('the clipboard of the Mac becomes what the composer takes', () async {
    answer = {
      'files': [
        {'name': 'Picture.png', 'size': 7, 'path': '/in/Picture.png'},
      ],
    };
    final picture = (await const MacClipboard().read())!;
    expect(picture.files.single.handle, '/in/Picture.png');
    expect(picture.files.single.size, 7);
    expect(picture.text, isNull);

    answer = {'text': 'pos', 'html': '<b>pos</b>'};
    final words = (await const MacClipboard().read())!;
    expect((words.text, words.html), ('pos', '<b>pos</b>'));
    expect(words.files, isEmpty);

    answer = null;
    expect(await const MacClipboard().read(), isNull);
  });

  // Use: files dragged onto the window, and dictation.
  test('what the Mac reports arrives at the ports', () async {
    void report(String name, Object event) => messenger.handlePlatformMessage(
      name,
      const StandardMethodCodec().encodeSuccessEnvelope(event),
      null,
    );
    for (final name in ['sandy/drops', 'sandy/capture']) {
      messenger.setMockMethodCallHandler(
        MethodChannel(name),
        (_) async => null,
      );
    }
    final files = MacFiles();
    final capture = MacCapture();
    final over = <int>[];
    final dropped = <IncomingFile>[];
    final states = <CaptureState>[];
    final levels = <double>[];
    files.over.listen(over.add);
    files.drops.listen(dropped.addAll);
    capture.states.listen(states.add);
    capture.levels.listen(levels.add);
    await pumpEventQueue();

    report('sandy/drops', {'over': 2});
    report('sandy/drops', {
      'files': [
        {'name': 'a.pdf', 'size': 3, 'path': '/a.pdf'},
      ],
    });
    report('sandy/capture', {
      'kind': 'dictation',
      'phase': 'recording',
      'transcript': 'beli beras',
      'settled': 4,
    });
    report('sandy/capture', {'level': 0.5});
    final left = <int>[];
    files.leftOut.listen(left.add);
    await pumpEventQueue();
    report('sandy/drops', {'left': 1});
    await pumpEventQueue();

    expect(over, [2]);
    expect(dropped.single.name, 'a.pdf');
    expect(states.single.phase, CapturePhase.recording);
    expect(
      (states.single.transcript, states.single.settled),
      ('beli beras', 4),
    );
    expect(levels, [0.5]);
    expect(left, [1]);
    expect(capture.kinds, {CaptureKind.dictation, CaptureKind.screen});
  });

  // Owner: "Foto" offers pictures, from where pictures are.
  test('choosing photos offers pictures only', () async {
    final asks = <(List<String>?, String?)>[];
    final files = LocalFiles(
      pick: ({acceptedTypeGroups = const [], initialDirectory}) async {
        asks.add((
          acceptedTypeGroups.firstOrNull?.uniformTypeIdentifiers,
          initialDirectory,
        ));
        return <XFile>[];
      },
    );
    await files.browse(pictures: true);
    await files.browse();
    expect(asks.first.$1, ['public.image']);
    expect(asks.first.$2, endsWith('/Pictures'));
    expect(asks.last, (null, null));
  });
}
