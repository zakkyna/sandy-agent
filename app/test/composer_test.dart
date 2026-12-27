import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/composer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/ports.dart';

import 'support.dart';

const macOS = TargetPlatformVariant({TargetPlatform.macOS});

/// Refuses draft writes, as a full disk or a stopped process would.
class _FailingStore extends DraftStore {
  _FailingStore(super.directory);
  bool failing = false;
  bool failAfterOutbox = false;

  @override
  bool save(DraftScope scope, ComposerDraft draft) =>
      !failing && super.save(scope, draft);

  @override
  bool saveOutbox(List<Map<String, Object?>> all) {
    final added = super.saveOutbox(all);
    failing = failing || failAfterOutbox;
    return added;
  }
}

void main() {
  // Use: the language is switched while a reply is half written (U16, U31).
  testWidgets('keeps the intended reply during a locale change', (
    tester,
  ) async {
    final dir = tempDir();
    final sent = <Map<String, Object?>>[];
    Future<HostReply?> onSend(Map<String, Object?> frozen) async {
      sent.add(frozen);
      return null;
    }

    var state = await pumpApp(tester, DraftStore(dir), onSend: onSend);
    state.setReplyTarget('m7', 'Friday menu');
    await tester.pump();
    state.composer.insertReference(
      const Ref.attachment('a1', 'prices.xlsx', '1', digestA),
    );
    await tester.pump();
    final base = state.composer.text;
    final composing = TextEditingValue(
      text: '${base}hargan',
      selection: TextSelection.collapsed(offset: base.length + 6),
      composing: TextRange(start: base.length, end: base.length + 6),
    );
    await typeValue(tester, composing);

    await chooseLanguage(tester, 'id');
    expect(state.composer.value.composing, composing.composing);
    // An update from the host arrives while the person is still composing.
    state.receive(
      decodeReply(
        (fixture('chat-exchanges.json')! as List<Object?>)
            .cast<Map<String, Object?>>()
            .first['reply'],
      ),
    );
    await tester.pump(const Duration(seconds: 1));
    expect(sent, isEmpty);

    state = await restart(tester, dir, onSend: onSend);
    expect(state.composer.text, '${base}hargan');
    expect(identities(state.composer.content), ['attachment:a1@1']);
    expect(state.snapshot().replyTo, {'kind': 'reply', 'id': 'm7'});
    expect(find.textContaining('Friday menu'), findsOneWidget);
    expect(find.text('Asisten AI Anda'), findsWidgets);
    expect(sent, isEmpty);
  });

  // Use: a half written request with a reply and files is left and taken up
  // again, offline (U31).
  testWidgets('restores a formatted reply offline, then accepts choices', (
    tester,
  ) async {
    final dir = tempDir();
    var state = await pumpApp(tester, DraftStore(dir));
    final content = formattedReply();
    state.composer.load(content, base: 4, extent: 15);
    await tester.pumpAndSettle();

    state = await restart(tester, dir);
    void unchanged() {
      expect(state.composer.text, content.text);
      expect(state.composer.content.marks, unorderedEquals(content.marks));
      expect(identities(state.composer.content), identities(content));
      expect(state.composer.selection.baseOffset, 4);
      expect(state.composer.selection.extentOffset, 15);
      expect(find.text('prices.xlsx'), findsNWidgets(2));
    }

    unchanged();
    state.composer.applyCatalog(const []);
    await tester.pump();
    unchanged();
    state.composer.applyCatalog(const [
      CatalogEntry('attachment', 'a2', '1', 'prices.xlsx'),
      CatalogEntry('attachment', 'a1', '1', 'prices.xlsx'),
      CatalogEntry('reference', 'skill-menu', '2', 'Menu layout'),
    ]);
    await tester.pump();
    unchanged();
    expect(
      [for (final r in state.composer.content.refs) r.digest],
      [null, digestA, digestB],
    );
  });

  // Use: a long draft is left and found where it was (U31).
  testWidgets('the scroll position comes back', (tester) async {
    final dir = tempDir();
    var state = await pumpApp(tester, DraftStore(dir));
    ScrollController scroll() => tester
        .widget<TextField>(find.byKey(const Key('composer')))
        .scrollController!;
    await tester.enterText(
      find.byKey(const Key('composer')),
      List.filled(80, 'line').join('\n'),
    );
    await tester.pumpAndSettle();
    state.composer.selection = const TextSelection.collapsed(offset: 0);
    await tester.pumpAndSettle();
    scroll().jumpTo(200);
    await tester.pump(const Duration(seconds: 1));
    state = await restart(tester, dir);
    expect(scroll().offset, 200);
    expect(state.composer.selection.extentOffset, 0);
  });

  // Use: the box is used with a screen reader or large touch targets (U17).
  testWidgets('controls are labelled and large enough to touch', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      size: const Size(360, 780),
    );
    state.composer.load(formattedReply());
    await tester.pumpAndSettle();
    await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
    await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
    expect(find.byTooltip('Add files, photos and more'), findsOneWidget);
    expect(find.text('Language'), findsOneWidget, reason: 'a visible word');
    expect(find.bySemanticsLabel(RegExp('Your request')), findsWidgets);
    semantics.dispose();
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  // Misuse: a file that was taken back is still named or sent (U09).
  testWidgets('a revoked reference keeps the sentence without its name', (
    tester,
  ) async {
    final dir = tempDir();
    var state = await pumpApp(tester, DraftStore(dir));
    final content = formattedReply();
    state.composer.load(content);
    await tester.pump();
    state.composer.revoke('a2', '1');
    await tester.pump(const Duration(seconds: 1));
    state = await restart(tester, dir);

    expect(state.composer.text, content.text);
    expect(identities(state.composer.content), identities(content));
    expect(find.text('prices.xlsx'), findsOneWidget);
    expect(find.text('Unavailable item'), findsOneWidget);
    final saved = File(state.widget.store.fileFor(state.scope).path)
        .readAsStringSync();
    expect(saved, isNot(contains(digestB)));
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    expect(state.composer.text, content.text);
    expect(state.outbox.requests, isEmpty);
  });

  // Fault: the draft on disk is one this version cannot read.
  testWidgets('an older draft format is preserved byte for byte', (
    tester,
  ) async {
    final dir = tempDir();
    final store = DraftStore(dir);
    final old = utf8.encode('{"formatVersion":0,"body":"harga lama"}\n');
    store.fileFor(const DraftScope()).writeAsBytesSync(old);
    await pumpApp(tester, store);
    expect(find.textContaining('could not be opened'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('composer')), 'new text');
    await tester.pump(const Duration(seconds: 1));
    final kept = dir.listSync().whereType<File>().where(
      (f) => listEquals(f.readAsBytesSync(), old),
    );
    expect(kept, hasLength(1));
    expect(store.load(const DraftScope()).draft!.content.text, 'new text');
  });

  // Fault: a draft that a newer Sandy wrote is saved again by an older one.
  test('unknown newer fields survive a round trip', () {
    final json = jsonDecode(
      jsonEncode((fixture('first-split.json')! as Map)['draft']),
    ) as Map<String, Object?>;
    json['mood'] = {'x': 1};
    ((json['parts']! as List)[0] as Map)['lang'] = 'en';
    ((json['parts']! as List)[1] as Map)['pages'] = 3;
    final out = ComposerDraft.fromJson(json).toJson();
    expect(out['mood'], {'x': 1});
    expect((out['parts']! as List).take(2), (json['parts']! as List).take(2));
    expect(
      ComposerDraft.fromJson(
        jsonDecode(jsonEncode(out)) as Map<String, Object?>,
      ).toJson(),
      out,
    );
  });

  // Use: a message with emoji and accented letters is changed beside a file
  // (U16, U36).
  testWidgets('emoji and combining characters beside a reference', (
    tester,
  ) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    const before = '👩‍🍳e\u0301';
    state.composer.load(
      const Content(
        '$before$placeholder🧾',
        [Mark('bold', 0, before.length)],
        [Ref.attachment('a1', 'prices.xlsx', '1', digestA)],
      ),
      base: 0,
      extent: 0,
    );
    await tester.pump();
    final c = state.composer;
    await typeValue(
      tester,
      TextEditingValue(
        text: 'Ya $before$placeholder🧾',
        selection: const TextSelection.collapsed(offset: 3),
      ),
    );
    expect(identities(c.content), ['attachment:a1@1']);
    expect(c.content.marks, [const Mark('bold', 3, 3 + before.length)]);
    final parts = c.content.parts();
    expect(parts.map((p) => p['kind']), ['text', 'text', 'attachment', 'text']);
    expect(parts[1]['text'], before);
    expect(parts.last['text'], '🧾');
  });

  // Use: a file in the text is deleted, brought back, cut and pasted (U36).
  testWidgets('atomic delete, undo and redo', (tester) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    final c = state.composer;
    const ref = Ref.attachment('a1', 'prices.xlsx', '1', digestA);
    await tester.enterText(find.byKey(const Key('composer')), 'see ');
    c.insertReference(ref);
    await tester.pump();
    expect(c.text, 'see $placeholder');

    await tester.sendKeyEvent(LogicalKeyboardKey.backspace);
    await tester.pump();
    expect(c.text, 'see $placeholder', reason: 'first backspace selects');
    expect(c.selection, const TextSelection(baseOffset: 4, extentOffset: 5));
    await tester.sendKeyEvent(LogicalKeyboardKey.backspace);
    await tester.pump();
    expect(c.text, 'see ');
    expect(c.content.refs, isEmpty);

    // The platform shortcut reaches the same history.
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyZ);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    await tester.pump();
    expect(c.text, 'see $placeholder');
    expect(identities(c.content), ['attachment:a1@1']);
    expect(c.selection, const TextSelection(baseOffset: 4, extentOffset: 5));
    c.redo();
    expect(c.text, 'see ');
    expect(c.content.refs, isEmpty);
    c.undo();

    // Cut and paste inside the app keeps identity and marks.
    final clipboard = <String>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (call) async {
        if (call.method == 'Clipboard.setData') {
          clipboard
            ..clear()
            ..add((call.arguments as Map)['text'] as String);
        }
        if (call.method == 'Clipboard.getData') {
          return {'text': clipboard.single};
        }
        return null;
      },
    );
    c.selection = const TextSelection(baseOffset: 0, extentOffset: 5);
    c.toggleMark('bold');
    await c.copy(cut: true);
    expect(clipboard.single, 'see prices.xlsx');
    expect(c.text, '');
    await c.paste();
    expect(c.text, 'see $placeholder');
    expect(identities(c.content), ['attachment:a1@1']);
    expect(c.content.marks, [const Mark('bold', 0, 5)]);

    c.moveReference(0, 0);
    expect(c.text, '${placeholder}see ');
    expect(identities(c.content), ['attachment:a1@1']);
  }, variant: macOS);

  // Use: Enter is pressed as in other chat apps, also while an input method
  // writes (U36).
  testWidgets('desktop Enter rules', (tester) async {
    final sent = <Map<String, Object?>>[];
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      onSend: (frozen) async {
        sent.add(frozen);
        return const ChatReply('1');
      },
    );
    Future<void> enter({LogicalKeyboardKey? with_}) async {
      if (with_ != null) await tester.sendKeyDownEvent(with_);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.enter);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.enter);
      if (with_ != null) await tester.sendKeyUpEvent(with_);
      await tester.pumpAndSettle();
    }

    await typeValue(
      tester,
      const TextEditingValue(
        text: 'ni',
        selection: TextSelection.collapsed(offset: 2),
        composing: TextRange(start: 0, end: 2),
      ),
    );
    await enter();
    expect(sent, isEmpty, reason: 'IME confirmation');

    await tester.enterText(find.byKey(const Key('composer')), 'one');
    await enter(with_: LogicalKeyboardKey.shiftLeft);
    expect(sent, isEmpty);
    expect(state.composer.text, 'one\n');

    await tester.sendKeyDownEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(sent, hasLength(1));
    expect(
      tester
          .widget<TextField>(find.byKey(const Key('composer')))
          .focusNode!
          .hasFocus,
      isTrue,
      reason: 'sending keeps the editor ready',
    );
    await tester.enterText(find.byKey(const Key('composer')), 'two');
    await tester.sendKeyRepeatEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    await tester.sendKeyUpEvent(LogicalKeyboardKey.enter);
    expect(sent, hasLength(1), reason: 'held key');
    expect(state.composer.text, 'two');

    await chooseLanguage(tester, 'enter');
    await tester.enterText(find.byKey(const Key('composer')), 'two');
    await enter();
    expect(sent, hasLength(1), reason: 'multiline preference');
    expect(state.composer.text, 'two\n');
    await enter(with_: LogicalKeyboardKey.metaLeft);
    expect(sent, hasLength(2));
  }, variant: macOS);

  // Use: a message is written and sent on a phone (U36).
  testWidgets('touch Return is a newline and Send reads current text', (
    tester,
  ) async {
    final sent = <Map<String, Object?>>[];
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      size: const Size(360, 780),
      onSend: (frozen) async {
        sent.add(frozen);
        return null;
      },
    );
    await tester.enterText(find.byKey(const Key('composer')), 'first');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.testTextInput.receiveAction(TextInputAction.newline);
    await tester.pumpAndSettle();
    expect(sent, isEmpty);
    await tester.enterText(find.byKey(const Key('composer')), 'latest');
    await tester.pump();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    expect((sent.single['parts']! as List).single['text'], 'latest');
    expect(
      find.text('Sent, but no answer. It may have arrived'),
      findsOneWidget,
    );
    final field = tester.widget<TextField>(find.byKey(const Key('composer')));
    expect(field.controller!.text, '');
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  // Fault: the app is closed right after Send (U04).
  testWidgets('a sent request is still there after restart', (tester) async {
    final dir = tempDir();
    await pumpApp(tester, DraftStore(dir));
    await tester.enterText(find.byKey(const Key('composer')), 'Price list');
    await tester.pump();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    await restart(tester, dir);
    expect(find.text('Price list'), findsOneWidget);
    expect(find.textContaining('Not sent yet'), findsOneWidget);
  });

  // Fault: the draft cannot be written, as with a full disk.
  testWidgets('a failed save keeps the text and says so', (tester) async {
    final file = File('${tempDir().path}/blocked')..writeAsStringSync('');
    final state = await pumpApp(tester, DraftStore(Directory(file.path)));
    await tester.enterText(find.byKey(const Key('composer')), 'keep me');
    await tester.pump(const Duration(seconds: 1));
    expect(find.text('Not saved yet'), findsOneWidget);
    expect(state.composer.text, 'keep me');
    await tester.pump();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    expect(state.composer.text, 'keep me', reason: 'never drop unsaved text');
  });

  // Fault: the app stops between Send and clearing the box (U04).
  testWidgets('a crash after Send never offers the same request again', (
    tester,
  ) async {
    final dir = tempDir();
    final store = _FailingStore(dir)..failAfterOutbox = true;
    await pumpApp(tester, store);
    final field = find.byKey(const Key('composer'));
    await tester.enterText(field, 'Price list');
    await tester.pump();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pumpAndSettle();
    expect(
      DraftStore(dir).load(const DraftScope()).draft?.content.text,
      'Price list',
      reason: 'the process stopped before the cleared draft was written',
    );

    var state = await restart(tester, dir);
    expect(state.composer.text, isEmpty);
    expect(find.textContaining('Not sent yet'), findsOneWidget);
    await tester.tap(find.byKey(const Key('send')), warnIfMissed: false);
    await tester.pumpAndSettle();
    expect(DraftStore(dir).outbox(), hasLength(1));

    // The next request is new work and survives its own restart.
    await tester.enterText(field, 'Another');
    await tester.pump(const Duration(seconds: 1));
    state = await restart(tester, dir);
    expect(state.composer.text, 'Another');
  });

  // Fault: the app stopped after only the sent part was kept (U04).
  testWidgets('text typed after Send stays when only the sent part was kept', (
    tester,
  ) async {
    final store = DraftStore(tempDir());
    final draft = ComposerDraft(
      draftId: 'd1',
      revision: '10',
      content: const Content('Price list, please'),
    );
    store
      ..saveOutbox([
        {
          'draft': {'draftId': 'd1', 'revision': '9'},
          'parts': <Object?>[],
        },
      ])
      ..save(const DraftScope(), draft);
    final state = await pumpApp(tester, store);
    expect(state.composer.text, 'Price list, please');
  });

  // Fault: the draft cannot be written when a reply is chosen.
  testWidgets('a failed save keeps the reply target where the text is', (
    tester,
  ) async {
    final store = _FailingStore(tempDir());
    final state = await pumpApp(tester, store);
    await tester.enterText(find.byKey(const Key('composer')), 'keep me');
    store.failing = true;
    state.setReplyTarget('m7', 'Friday menu');
    await tester.pump();
    expect(state.composer.text, 'keep me');
    expect(state.scope.replyId, isNull);
    expect(find.text('Not saved yet'), findsOneWidget);

    store.failing = false;
    state.setReplyTarget('m7', 'Friday menu');
    await tester.pump();
    expect(state.scope.replyId, 'm7');
    expect(state.composer.text, isEmpty);
    state.setReplyTarget(null);
    await tester.pump();
    expect(state.composer.text, 'keep me');
  });

  // Fault: the app is put aside or closed while something is typed (U04, U31).
  testWidgets('saves within half a second and flushes on pause', (
    tester,
  ) async {
    final store = DraftStore(tempDir());
    await pumpApp(tester, store);
    final field = find.byKey(const Key('composer'));
    await tester.enterText(field, 'a');
    await tester.pump(const Duration(milliseconds: 300));
    await tester.enterText(field, 'ab');
    await tester.pump(const Duration(milliseconds: 200));
    expect(store.load(const DraftScope()).draft?.content.text, 'ab');
    await tester.enterText(field, 'abc');
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    expect(store.load(const DraftScope()).draft?.content.text, 'abc');
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.enterText(field, 'abcd');
    await tester.pumpWidget(const SizedBox());
    expect(store.load(const DraftScope()).draft?.content.text, 'abcd');
  });

  // Use: the next thing is typed while the sent request is still on its way
  // (U34).
  test('frozen request equals the fixture and later typing leaves it', () {
    final split = fixture('first-split.json')! as Map<String, Object?>;
    final draft = ComposerDraft.fromJson((split['draft']! as Map).cast());
    final frozen = draft.freeze(
      commandId: 'c1',
      authorityGeneration: '1',
      clientMessageId: 'm1',
    );
    expect(frozen, split['frozenRequest']);
    final controller = ComposerController()..load(draft.content);
    addTearDown(controller.dispose);
    controller.value = TextEditingValue(
      text: '${controller.text} More typing.',
      selection: TextSelection.collapsed(offset: controller.text.length + 13),
    );
    draft
      ..content = controller.content
      ..revision = '4';
    expect(draft.toJson()['parts'], (split['successorDraft']! as Map)['parts']);
    expect(frozen, split['frozenRequest']);
  });

  // Misuse: typing or pasting a link sends something out though nothing was
  // sent.
  testWidgets('opening, typing, pasting and restoring uses no network', (
    tester,
  ) async {
    final attempts = <String>[];
    final previous = HttpOverrides.current;
    HttpOverrides.global = _NoHttp(attempts);
    addTearDown(() => HttpOverrides.global = previous);
    await IOOverrides.runZoned(
      () async {
        final dir = tempDir();
        final state = await pumpApp(
          tester,
          DraftStore(dir),
          ports: Ports(
            clipboard: FixtureClipboard(
              const PasteData(
                text: ' https://example.com/menu.png',
                files: [
                  IncomingFile(
                    'photo.jpg',
                    245760,
                    '/p/photo.jpg',
                    kind: 'image',
                  ),
                ],
              ),
            ),
          ),
        );
        expect(tester.testTextInput.hasAnyClients, isTrue, reason: 'focused');
        await tester.enterText(find.byKey(const Key('composer')), 'see');
        await state.composer.paste();
        await tester.pump(const Duration(seconds: 1));
        final back = await restart(tester, dir);
        expect(back.composer.text, 'see https://example.com/menu.png');
        expect(back.composer.files.single.label, 'photo.jpg');
        expect(attempts, isEmpty);
        // The guard itself works.
        expect(() => HttpClient(), throwsStateError);
        expect(() => Socket.connect('localhost', 1), throwsStateError);
      },
      socketConnect: (host, port, {sourceAddress, sourcePort = 0, timeout}) {
        attempts.add('socket $host');
        throw StateError('network');
      },
      socketStartConnect: (host, port, {sourceAddress, sourcePort = 0}) {
        attempts.add('socket $host');
        throw StateError('network');
      },
    );
  });
}

class _NoHttp extends HttpOverrides {
  _NoHttp(this.attempts);
  final List<String> attempts;
  @override
  HttpClient createHttpClient(SecurityContext? context) {
    attempts.add('http');
    throw StateError('network');
  }
}
