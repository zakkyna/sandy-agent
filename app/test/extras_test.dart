import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/general.dart';
import 'package:sandy/ports.dart';

import 'batch_data.dart';
import 'catalog_data.dart';
import 'support.dart';

const macOS = TargetPlatformVariant({TargetPlatform.macOS});
final field = find.byKey(const Key('composer'));
final sendButton = find.byKey(const Key('send'));
const suggested = 'Update Friday prices';

Ports suggesting() =>
    Ports(suggester: FixtureSuggester({'en': suggested, 'id': 'Perbarui'}));

Future<void> tapKey(WidgetTester tester, String key) async {
  await tester.tap(find.byKey(Key(key)).last);
  await tester.pumpAndSettle();
}

Future<void> meta(WidgetTester tester, LogicalKeyboardKey key) async {
  await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
  await tester.sendKeyEvent(key);
  await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
  await tester.pumpAndSettle();
}

Future<bool> focusMoves(WidgetTester tester) async {
  await tester.sendKeyEvent(LogicalKeyboardKey.tab);
  await tester.pumpAndSettle();
  return !tester.widget<TextField>(field).focusNode!.hasPrimaryFocus;
}

class _NoDraftWrites extends DraftStore {
  _NoDraftWrites(super.directory);
  bool failing = false;
  bool keepsList = false;
  @override
  bool saveOutbox(List<Map<String, Object?>> all) =>
      !keepsList && super.saveOutbox(all);
  @override
  bool save(DraftScope scope, ComposerDraft draft) =>
      !failing && super.save(scope, draft);
}

void main() {
  testWidgets('a request taken back stays listed until the text is saved', (
    tester,
  ) async {
    final store = _NoDraftWrites(tempDir());
    final state = await pumpApp(tester, store);
    await tester.enterText(field, 'Price list');
    await tester.pump();
    await tapKey(tester, 'send');
    await tester.enterText(field, 'For Monday');
    await tester.pumpAndSettle();
    store.failing = true;
    await tapKey(tester, 'edit-0');
    await tapKey(tester, 'edit-0');
    expect(store.outbox(), hasLength(1));
    expect(state.composer.text, 'For Monday', reason: 'nothing moved yet');
    expect(find.text('Not saved yet'), findsOneWidget);

    store.failing = false;
    await tapKey(tester, 'edit-0');
    expect(state.composer.text, 'For Monday\nPrice list');
    expect(store.outbox(), isEmpty);
    await tester.pump(const Duration(seconds: 1));
    expect(find.text('Not saved yet'), findsNothing);
    state.composer.undo();
    expect(state.composer.text, 'For Monday', reason: 'one undo');
  });

  testWidgets('a request that cannot leave the list is not copied out of it', (
    tester,
  ) async {
    final store = _NoDraftWrites(tempDir());
    final state = await pumpApp(tester, store);
    await tester.enterText(field, 'Price list');
    await tester.pump();
    await tapKey(tester, 'send');
    store.keepsList = true;
    await tapKey(tester, 'edit-0');
    await tapKey(tester, 'edit-0');
    expect(state.composer.text, isEmpty);
    await tester.pump(const Duration(seconds: 1));
    final again = await restart(tester, store.directory);
    expect(again.composer.text, isEmpty);
    expect(DraftStore(store.directory).outbox(), hasLength(1));
  });

  testWidgets('a suggestion is apart from the text and never sends', (
    tester,
  ) async {
    final sent = <Object>[];
    Future<void> pump(DraftStore store) => pumpApp(
      tester,
      store,
      ports: suggesting(),
      onSend: (f) async {
        sent.add(f);
        return null;
      },
    );
    final store = DraftStore(tempDir());
    await pump(store);
    GeneralScreenState state() => tester.state(find.byType(GeneralScreen));
    expect(find.text(suggested), findsOneWidget);
    expect(state().composer.text, isEmpty);
    expect(await focusMoves(tester), isTrue, reason: 'Tab is not taken');
    state().composer.selection = const TextSelection.collapsed(offset: 0);
    await tester.showKeyboard(field);
    await tester.pumpAndSettle();

    await meta(tester, LogicalKeyboardKey.keyJ);
    expect(state().composer.text, suggested);
    expect(sent, isEmpty);
    state().composer.load(const Content());
    await tester.enterText(field, 'mine');
    await tester.enterText(field, '');
    await tester.pumpAndSettle();
    expect(find.text(suggested), findsNothing, reason: 'typing dismisses');

    // A new request offers it again, by touch too.
    await tester.enterText(field, 'first');
    await tester.pumpAndSettle();
    await tapKey(tester, 'send');
    await tapKey(tester, 'take-suggestion');
    expect(state().composer.text, suggested);
    expect(sent, hasLength(1));

    state().composer.load(const Content());
    await tapKey(tester, 'language');
    await tapKey(tester, 'lang-suggestions');
    expect(store.settings().suggestions, isFalse);
    await pump(DraftStore(store.directory));
    expect(find.byKey(const Key('take-suggestion')), findsNothing);
  }, variant: macOS);

  testWidgets('a saved request is edited back, or removed with undo', (
    tester,
  ) async {
    final dir = tempDir();
    final ports = Ports(catalog: FixtureCatalog(bakerySnapshot));
    var state = await pumpApp(tester, DraftStore(dir), ports: ports);
    state.composer.load(formattedReply());
    await tester.pumpAndSettle();
    await tapKey(tester, 'send');
    await tester.enterText(field, 'second');
    await tester.pumpAndSettle();
    await tapKey(tester, 'send');
    List<Object?> ids() => [
      for (final r in DraftStore(dir).outbox()) r['clientMessageId'],
    ];
    final both = ids();
    expect(both, hasLength(2));

    await tapKey(tester, 'remove-0');
    expect(ids(), [both[1]]);
    expect(find.text('Request removed'), findsOneWidget);
    await tapKey(tester, 'undo-request');
    expect(ids(), both);

    state = await restart(tester, dir);
    await tapKey(tester, 'edit-0');
    expect(ids(), [both[1]]);
    final back = state.composer.content;
    final original = formattedReply();
    expect(back.text, original.text);
    expect(back.marks, unorderedEquals(original.marks));
    expect(identities(back), identities(original));
    expect(back.refs.first.label, 'Menu layout');
  });

  testWidgets('a saved request offers no Reply', (tester) async {
    await pumpApp(tester, DraftStore(tempDir()));
    await tester.enterText(field, 'Price list');
    await tester.pump();
    await tapKey(tester, 'send');
    await tapKey(tester, 'more-0');
    expect(find.byKey(const Key('quote-0')), findsOneWidget);
    expect(
      find.byWidgetPredicate(
        (w) =>
            w.key is ValueKey<String> &&
            (w.key! as ValueKey<String>).value.startsWith('reply-'),
      ),
      findsNothing,
    );
  });

  testWidgets('quote a selected message; choose and cancel a reply', (
    tester,
  ) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    await tester.enterText(field, 'Price list for Friday');
    await tester.pump();
    await tapKey(tester, 'send');
    final message = tester.widget<SelectableText>(find.byType(SelectableText));
    message.onSelectionChanged!(
      const TextSelection(baseOffset: 0, extentOffset: 10),
      null,
    );
    expect(find.byKey(const Key('reply-0')), findsNothing);
    await tapKey(tester, 'more-0');
    await tapKey(tester, 'quote-0');
    expect(state.composer.text, 'Price list\n');
    expect(state.composer.content.marks, [const Mark('quote', 0, 10)]);
    await typeValue(
      tester,
      const TextEditingValue(
        text: 'Price list\nok',
        selection: TextSelection.collapsed(offset: 13),
      ),
    );
    expect(state.composer.content.marks, [const Mark('quote', 0, 10)]);

    state.setReplyTarget('m1', 'Price list for Friday');
    await tester.pumpAndSettle();
    expect(state.snapshot().replyTo, {'kind': 'reply', 'id': 'm1'});
    expect(find.text('Replying to Price list for Friday'), findsOneWidget);
    await tapKey(tester, 'cancel-reply');
    expect(state.snapshot().replyTo, isNull);
    expect(state.composer.text, 'Price list\nok');
  });

  testWidgets('capture states, from fixtures only', (tester) async {
    final capture = FixtureCapture(
      transcript: 'two loaves',
      files: [const IncomingFile('shot.png', 2048, '/shot.png')],
    );
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(capture: capture),
    );
    await tapKey(tester, 'mic');
    expect(find.text('Dictate: Recording'), findsOneWidget);
    await tapKey(tester, 'capture-pause');
    expect(find.text('Dictate: Paused'), findsOneWidget);
    await tapKey(tester, 'capture-resume');
    await tapKey(tester, 'capture-finish');
    expect(state.composer.text, isEmpty, reason: 'edit it first');
    await tester.enterText(find.byKey(const Key('transcript')), 'three');
    await tapKey(tester, 'capture-insert');
    expect(state.composer.text, 'three');
    expect(find.byKey(const Key('capture')), findsNothing);

    state.composer.load(const Content());
    await tester.pumpAndSettle();
    await tapKey(tester, 'voice');
    expect(find.text('Live voice: Recording'), findsOneWidget);
    await tapKey(tester, 'capture-cancel');
    expect(find.text('Cancelled. Nothing was kept'), findsOneWidget);
    expect(state.composer.text, isEmpty);
    await tapKey(tester, 'capture-dismiss');

    capture.deny = true;
    await tapKey(tester, 'mic');
    expect(find.textContaining('Microphone access'), findsOneWidget);
    await tapKey(tester, 'capture-dismiss');
    capture.deny = false;

    await tapKey(tester, 'add');
    await tapKey(tester, 'menu-screen');
    await tapKey(tester, 'capture-finish');
    expect(state.composer.files.single.label, 'shot.png');
  });

  testWidgets('attach, mention, reorder and send with the keyboard alone', (
    tester,
  ) async {
    final sent = <Map<String, Object?>>[];
    final files = FixtureFiles(batch.sublist(2, 4));
    final transfer = FixtureTransfer();
    addTearDown(transfer.dispose);
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(
        catalog: FixtureCatalog(bakerySnapshot),
        files: files,
        transfer: transfer,
      ),
      onSend: (f) async {
        sent.add(f);
        return null;
      },
    );
    await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await meta(tester, LogicalKeyboardKey.keyA);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    expect(state.composer.files, hasLength(2));

    await typeValue(
      tester,
      const TextEditingValue(
        text: '@',
        selection: TextSelection.collapsed(offset: 1),
      ),
    );
    await tester.pumpAndSettle();
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(identities(state.composer.content), ['reference:skill-menu-old@1']);

    final second = state.composer.files[1].id;
    for (var i = 0; i < 40; i++) {
      if (FocusManager.instance.primaryFocus?.debugLabel == 'file $second') {
        break;
      }
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pump();
    }
    await tester.sendKeyDownEvent(LogicalKeyboardKey.altLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.altLeft);
    await tester.pumpAndSettle();
    expect(state.composer.files.first.id, second);

    for (var i = 0; i < 40; i++) {
      if (tester.widget<TextField>(field).focusNode!.hasPrimaryFocus) break;
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pump();
    }
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    for (var i = 0; i < 6; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    await tester.pumpAndSettle();
    expect(sent, hasLength(1));
    expect(
      [
        for (final p in sent.single['parts']! as List)
          (p as Map)['name'] ?? p['id'] ?? p['text'],
      ],
      ['skill-menu-old', 'oven.bin', 'NOTES'],
    );
  }, variant: macOS);

  testWidgets('nothing the composer does touches the network', (tester) async {
    final attempts = <String>[];
    final previous = HttpOverrides.current;
    HttpOverrides.global = _NoHttp(attempts);
    addTearDown(() => HttpOverrides.global = previous);
    await IOOverrides.runZoned(
      () async {
        final transfer = FixtureTransfer();
        addTearDown(transfer.dispose);
        final files = FixtureFiles([batch[9]]);
        final state = await pumpApp(
          tester,
          DraftStore(tempDir()),
          ports: Ports(
            catalog: FixtureCatalog(bakerySnapshot),
            files: files,
            transfer: transfer,
            clipboard: FixtureClipboard(
              const PasteData(
                text: 'menu',
                html:
                    '<a href="https://example.com">menu</a>'
                    '<img src="https://example.com/a.png">',
              ),
            ),
            capture: FixtureCapture(transcript: 'hello'),
            suggester: FixtureSuggester({'en': suggested}),
          ),
          onSend: (_) async => null,
        );
        await tapKey(tester, 'take-suggestion');
        await state.composer.paste();
        files.drop([batch[0]]);
        await tapKey(tester, 'add');
        await tapKey(tester, 'menu-files');
        state.composer.insertText(' ');
        await typeValue(
          tester,
          TextEditingValue(
            text: '${state.composer.text}@',
            selection: TextSelection.collapsed(
              offset: state.composer.text.length + 1,
            ),
          ),
        );
        await tester.pumpAndSettle();
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pumpAndSettle();
        await tapKey(tester, 'add');
        await tapKey(tester, 'menu-dictate');
        await tapKey(tester, 'capture-finish');
        await tapKey(tester, 'capture-insert');
        await tapKey(tester, 'send');
        for (var i = 0; i < 6; i++) {
          await tester.pump(const Duration(milliseconds: 100));
        }
        await tester.pumpAndSettle();
        expect(state.widget.store.outbox(), hasLength(1));
        await tapKey(tester, 'edit-0');
        await tester.pump(const Duration(seconds: 1));
        expect(attempts, isEmpty);
        expect(() => HttpClient(), throwsStateError);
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
  }, variant: macOS);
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
