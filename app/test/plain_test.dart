import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/files.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/general.dart';
import 'package:sandy/outbox.dart';
import 'package:sandy/ports.dart';

import 'batch_data.dart';
import 'catalog_data.dart';
import 'support.dart';

Ports everything() => Ports(
  catalog: FixtureCatalog(bakerySnapshot),
  files: FixtureFiles(),
  transfer: FixtureTransfer(),
  capture: FixtureCapture(),
);

/// Icon buttons of the composer that have no word beside their icon.
List<String> unlabelled(WidgetTester tester) => [
  for (final key in ['add', 'language', 'mic', 'voice', 'format', 'expand'])
    if (find.byKey(Key(key)).evaluate().isNotEmpty &&
        find
            .descendant(of: find.byKey(Key(key)), matching: find.byType(Text))
            .evaluate()
            .isEmpty)
      key,
];

const phone = Size(360, 780);
final android = TargetPlatformVariant.only(TargetPlatform.android);
final box = find.byKey(const Key('composer'));
Finder byKey(String key) => find.byKey(Key(key));

Future<void> tapKey(WidgetTester tester, String key) async {
  await tester.ensureVisible(byKey(key));
  await tester.pumpAndSettle();
  await tester.tap(byKey(key));
  await tester.pumpAndSettle();
}

/// Lets fixture copies run.
Future<void> settle(WidgetTester tester) async {
  for (var i = 0; i < 6; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
  await tester.pumpAndSettle();
}

Future<void> sendWords(WidgetTester tester, String words) async {
  await tester.enterText(box, words);
  await tester.pumpAndSettle();
  await tapKey(tester, 'send');
  await settle(tester);
}

/// A request whose one copy the person stopped.
Future<GeneralScreenState> openStopped(
  WidgetTester tester, {
  List<String> languages = const ['en-US'],
  Size size = phone,
}) async {
  final transfer = FixtureTransfer(
    outcomes: {'NOTES': const FixtureOutcome.stuck()},
  );
  addTearDown(transfer.dispose);
  final state = await pumpApp(
    tester,
    DraftStore(tempDir()),
    languages: languages,
    size: size,
    ports: Ports(transfer: transfer),
  );
  state.ingest([batch[2]]);
  await sendWords(tester, 'Price list');
  final file = state.outbox.requests.single.files.single;
  await tapKey(tester, 'stop-${file.id}');
  return state;
}

void select(WidgetTester tester, Finder card, int end) => tester
    .widget<SelectableText>(card)
    .onSelectionChanged!(TextSelection(baseOffset: 0, extentOffset: end), null);

void main() {
  testWidgets('Send with nothing written puts the cursor in the box', (
    tester,
  ) async {
    final state = await pumpApp(tester, DraftStore(tempDir()), size: phone);
    FocusManager.instance.primaryFocus!.unfocus();
    await tester.pumpAndSettle();
    expect(tester.testTextInput.isVisible, isFalse);
    await tapKey(tester, 'send');
    expect(FocusManager.instance.primaryFocus?.debugLabel, 'composer');
    expect(tester.testTextInput.isVisible, isTrue);
    // The person put the keyboard away without leaving the box.
    tester.testTextInput.hide();
    await tapKey(tester, 'send');
    expect(tester.testTextInput.isVisible, isTrue);
    expect(state.outbox.requests, isEmpty);
  }, variant: android);

  testWidgets('Send while a line says what is wrong keeps the words and says '
      'it again', (tester) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    final long = 'a' * (maxTextBytes + 1);
    state.composer.load(Content(long));
    await tester.pumpAndSettle();
    tester.takeAnnouncements();
    await tapKey(tester, 'send');
    expect(state.composer.text, long);
    expect(state.outbox.requests, isEmpty);
    expect(tester.takeAnnouncements().map((a) => a.message), [
      'This is 48.1 KB long. One request can hold 48.0 KB',
    ]);
  });

  testWidgets('the empty box has one microphone, and live voice is in the Add '
      'menu', (tester) async {
    for (final size in const [phone, Size(1280, 800)]) {
      await pumpApp(
        tester,
        DraftStore(tempDir()),
        size: size,
        ports: everything(),
      );
      expect(find.byIcon(Icons.mic_none), findsOneWidget, reason: '$size');
      expect(find.byIcon(Icons.graphic_eq), findsNothing, reason: '$size');
      expect(byKey('send'), findsOneWidget);
      await tapKey(tester, 'add');
      expect(byKey('menu-voice'), findsOneWidget);
      await tester.tapAt(const Offset(5, 5));
      await tester.pumpAndSettle();
      await tester.enterText(box, 'Hello');
      await tester.pumpAndSettle();
      expect(byKey('mic'), findsNothing, reason: '$size');
    }
  });

  testWidgets('a phone shows Format only for a selection or formatted words', (
    tester,
  ) async {
    final state = await pumpApp(tester, DraftStore(tempDir()), size: phone);
    await tester.enterText(box, 'Price list');
    await tester.pumpAndSettle();
    expect(byKey('format'), findsNothing);
    state.composer.selection = const TextSelection(
      baseOffset: 0,
      extentOffset: 5,
    );
    await tester.pumpAndSettle();
    expect(byKey('format'), findsOneWidget);
    state.composer.selection = const TextSelection.collapsed(offset: 5);
    await tester.pumpAndSettle();
    expect(byKey('format'), findsNothing);
    state.composer.load(const Content('Price list', [Mark('bold', 0, 5)]));
    await tester.pumpAndSettle();
    expect(byKey('format'), findsOneWidget);
  }, variant: android);

  testWidgets('a waiting request shows Edit and Remove as words and no menu', (
    tester,
  ) async {
    await pumpApp(tester, DraftStore(tempDir()), size: phone);
    await sendWords(tester, 'Price list');
    expect(
      find.text('Not sent yet. Your computer is not connected'),
      findsOneWidget,
    );
    for (final (key, word) in [('edit-0', 'Edit'), ('remove-0', 'Remove')]) {
      expect(
        find.descendant(of: byKey(key), matching: find.text(word)),
        findsOneWidget,
      );
      expect(tester.getSize(byKey(key)).height, greaterThanOrEqualTo(48));
    }
    expect(find.byIcon(Icons.more_horiz), findsNothing);
    for (final key in ['quote-0', 'continue-0', 'submit-0']) {
      expect(byKey(key), findsNothing, reason: key);
    }
  }, variant: android);

  testWidgets('a request whose file stopped shows Continue, Edit and Remove', (
    tester,
  ) async {
    await openStopped(tester);
    final places = [
      for (final key in ['continue-0', 'edit-0', 'remove-0'])
        tester.getCenter(byKey(key)),
    ];
    // Read in that order, across and then down.
    for (var i = 1; i < places.length; i++) {
      final (before, after) = (places[i - 1], places[i]);
      expect(
        after.dy > before.dy || (after.dy == before.dy && after.dx > before.dx),
        isTrue,
        reason: '$places',
      );
    }
    await tapKey(tester, 'edit-0');
    expect(find.text('Changing your request'), findsOneWidget);
  }, variant: android);

  testWidgets('Quote appears with a selection and leaves with it', (
    tester,
  ) async {
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await pumpApp(tester, DraftStore(tempDir()), size: phone);
    await sendWords(tester, 'Price list');
    final words = find.byType(SelectableText);
    final onWord = tester.getTopLeft(words) + const Offset(20, 10);
    Future<void> choose() async {
      await tester.longPressAt(onWord);
      await tester.pumpAndSettle();
      expect(byKey('quote-0'), findsOneWidget);
    }

    expect(byKey('quote-0'), findsNothing);
    await choose();
    // A tap in the words only places the cursor.
    await tester.pump(const Duration(seconds: 1));
    await tester.tapAt(tester.getTopRight(words) + const Offset(-4, 10));
    await tester.pumpAndSettle();
    expect(byKey('quote-0'), findsNothing);
    await tester.pump(const Duration(seconds: 1));
    await choose();
    // Writing elsewhere takes the highlight away, and Quote with it.
    await tester.tap(box);
    await tester.pumpAndSettle();
    expect(byKey('quote-0'), findsNothing);
  }, variant: android);

  testWidgets('Cancel is a word on a phone, for a change and for a reply', (
    tester,
  ) async {
    for (final (language, word) in [('en-US', 'Cancel'), ('id-ID', 'Batal')]) {
      final state = await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: [language],
        size: phone,
      );
      Finder said(String key) =>
          find.descendant(of: byKey(key), matching: find.text(word));
      await sendWords(tester, 'Price list');
      await tapKey(tester, 'edit-0');
      expect(said('cancel-edit'), findsOneWidget);
      await tapKey(tester, 'cancel-edit');
      state.setReplyTarget('m1', 'Menu');
      await tester.pumpAndSettle();
      expect(said('cancel-reply'), findsOneWidget);
    }
  }, variant: android);

  testWidgets('a request being changed or sent offers nothing it cannot do', (
    tester,
  ) async {
    await pumpApp(tester, DraftStore(tempDir()));
    await sendWords(tester, 'first');
    await sendWords(tester, 'second');
    await tapKey(tester, 'edit-0');
    for (final key in ['edit-0', 'remove-0', 'edit-1', 'remove-1']) {
      expect(byKey(key), findsNothing, reason: key);
    }
    final second = find.widgetWithText(SelectableText, 'second');
    select(tester, second, 3);
    await tester.pumpAndSettle();
    expect(byKey('quote-0'), findsNothing);
    expect(byKey('quote-1'), findsOneWidget);
    expect(byKey('remove-1'), findsNothing);
    expect(byKey('edit-1'), findsNothing);

    await pumpApp(
      tester,
      DraftStore(tempDir()),
      onSend: (_) => Completer<HostReply?>().future,
    );
    await sendWords(tester, 'third');
    expect(find.text('Sending'), findsOneWidget);
    for (final key in ['edit-0', 'remove-0']) {
      expect(byKey(key), findsNothing, reason: key);
    }
  });

  testWidgets('the line under a waiting request fits a 360 wide phone with 200 '
      'percent text in Indonesian', (tester) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    await openStopped(tester, languages: ['id-ID']);
    expect(tester.takeException(), isNull);
    await tester.ensureVisible(byKey('remove-0'));
    await tester.pumpAndSettle();
    for (final finder in [
      find.text('Belum terkirim. Pengiriman file berhenti'),
      byKey('continue-0'),
      byKey('edit-0'),
      byKey('remove-0'),
    ]) {
      final rect = tester.getRect(finder);
      expect(rect.left, greaterThanOrEqualTo(0), reason: '$finder');
      expect(rect.right, lessThanOrEqualTo(360), reason: '$finder');
    }
    // With no button beside it, a long file name stops short of the edge.
    final row = find.ancestor(
      of: find.byType(FileSummary),
      matching: find.byType(Stack),
    );
    expect(
      tester.getRect(row.first).right -
          tester.getRect(find.byType(FileSummary)).right,
      16,
    );
  }, variant: android);

  test('no word a person sees says that a file is copied', () {
    final copied = RegExp(
      r'\bcop(y|ies|ying|ied)\b|salin',
      caseSensitive: false,
    );
    for (final code in ['en', 'id']) {
      final catalog = jsonDecode(
        File('lib/l10n/app_$code.arb').readAsStringSync(),
      ) as Map<String, Object?>;
      expect([
        for (final MapEntry(:key, :value) in catalog.entries)
          if (!key.startsWith('@') && copied.hasMatch('$value')) value,
      ], isEmpty);
    }
  });

  test('no technical words in either language', () {
    final banned = RegExp(
      r'\b(host|hosts|outbox|draft|drafts|draf|sync|token|tokens|path)\b',
      caseSensitive: false,
    );
    for (final code in ['en', 'id']) {
      final catalog = jsonDecode(
        File('lib/l10n/app_$code.arb').readAsStringSync(),
      ) as Map<String, Object?>;
      expect({
        for (final e in catalog.entries)
          if (!e.key.startsWith('@') && banned.hasMatch('${e.value}'))
            e.key: e.value,
      }, isEmpty);
    }
  });

  testWidgets('wide layouts put a word beside every composer icon', (
    tester,
  ) async {
    for (final languages in [
      ['en-US'],
      ['id-ID'],
    ]) {
      final state = await pumpApp(
        tester,
        DraftStore(tempDir()),
        ports: everything(),
        languages: languages,
      );
      expect(unlabelled(tester), isEmpty);
      await tester.enterText(find.byKey(const Key('composer')), 'a\nb');
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('format')), findsOneWidget);
      expect(unlabelled(tester), isNot(contains('format')));
      expect(unlabelled(tester), isNot(contains('expand')));
      state.composer.load(const Content());
      (state.widget.ports.files! as FixtureFiles).drop([batch.first]);
      await tester.pumpAndSettle();
      final id = state.composer.files.single.id;
      expect(
        find.descendant(
          of: find.byKey(Key('options-$id')),
          matching: find.byType(Text),
        ),
        findsOneWidget,
      );
      state.setReplyTarget('m1', 'Menu');
      await tester.pumpAndSettle();
      expect(
        find.descendant(
          of: find.byKey(const Key('cancel-reply')),
          matching: find.byType(Text),
        ),
        findsOneWidget,
      );
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  testWidgets('a phone names Add in words and the rest on long press', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: everything(),
      size: const Size(360, 780),
    );
    expect(find.text('Add files'), findsOneWidget);
    expect(find.text('Language'), findsOneWidget);
    expect(find.byTooltip('Dictate'), findsOneWidget);
    expect(find.byTooltip('Live voice'), findsNothing);
    await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
    await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
    // At most three controls wait in an empty editor.
    expect(
      find
          .descendant(
            of: find.byKey(const Key('toolbar')),
            matching: find.byWidgetPredicate(
              (w) =>
                  w.key != null && (w is IconButton || w is ButtonStyleButton),
            ),
          )
          .evaluate(),
      hasLength(3),
    );
    semantics.dispose();
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  testWidgets('the plus keeps its word for people who read large letters', (
    tester,
  ) async {
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    for (final language in ['en-US', 'id-ID']) {
      for (final (width, scale) in [
        (320.0, 1.0),
        (360.0, 1.3),
        (390.0, 1.5),
        (320.0, 2.0),
      ]) {
        tester.platformDispatcher.textScaleFactorTestValue = scale;
        await pumpApp(
          tester,
          DraftStore(tempDir()),
          ports: everything(),
          languages: [language],
          size: Size(width, 780),
        );
        final reason = '$language $width x$scale';
        expect(tester.takeException(), isNull, reason: reason);
        expect(unlabelled(tester), isNot(contains('add')), reason: reason);
      }
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  testWidgets('a saved request says in words what happens next', (
    tester,
  ) async {
    for (final (language, saved, goes, behind, stopped, resume, needs) in [
      (
        'en-US',
        'Sent',
        'Goes when the files are on Studio Mac (example)',
        'Goes after the request above',
        'Not sent yet. Sending the file stopped',
        'Continue',
        'Not sent. 1 file needs you',
      ),
      (
        'id-ID',
        'Terkirim',
        'Terkirim setelah file sampai di Studio Mac (example)',
        'Terkirim setelah permintaan di atas',
        'Belum terkirim. Pengiriman file berhenti',
        'Lanjutkan',
        'Belum terkirim. 1 file perlu dicek',
      ),
    ]) {
      final transfer = FixtureTransfer(
        outcomes: {
          'NOTES': const FixtureOutcome.stuck(),
          'invoice.pdf': const FixtureOutcome.failed('damaged'),
        },
      );
      addTearDown(transfer.dispose);
      final files = FixtureFiles();
      final state = await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: [language],
        ports: Ports(files: files, transfer: transfer),
        onSend: (_) async => const OverviewReply('view', '1'),
      );
      Future<void> send(String words, [IncomingFile? file]) async {
        await tester.enterText(find.byKey(const Key('composer')), words);
        if (file != null) files.drop([file]);
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('send')));
        for (var i = 0; i < 6; i++) {
          await tester.pump(const Duration(milliseconds: 100));
        }
        await tester.pumpAndSettle();
      }

      await send('Hello');
      expect(find.text(saved), findsOneWidget);
      await send('Copy this', batch[2]);
      expect(find.text(goes), findsOneWidget);
      await send('Then this');
      expect(find.text(behind), findsOneWidget);
      await send('Check this', batch[5]);
      expect(find.text(needs), findsOneWidget);
      final file = SavedRequest(state.widget.store.outbox()[1]).files.single;
      await tester.ensureVisible(find.byKey(Key('stop-${file.id}')));
      await tester.tap(find.byKey(Key('stop-${file.id}')));
      await tester.pumpAndSettle();
      expect(find.text(stopped), findsOneWidget);
      expect(find.text(resume), findsOneWidget);
    }
  });

  testWidgets('the saved request is easy to press on a phone', (tester) async {
    final semantics = tester.ensureSemantics();
    final transfer = FixtureTransfer(
      outcomes: {
        'NOTES': const FixtureOutcome.stuck(),
        'invoice.pdf': const FixtureOutcome.failed('damaged'),
        'oven.bin': const FixtureOutcome.stuck(),
      },
    );
    addTearDown(transfer.dispose);
    final files = FixtureFiles();
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(files: files, transfer: transfer),
      size: const Size(360, 780),
    );
    for (final file in [batch[3], batch[2], batch[5]]) {
      files.drop([file]);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('send')));
      for (var i = 0; i < 6; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
      await tester.pumpAndSettle();
    }
    final first = SavedRequest(state.widget.store.outbox().first).files.single;
    await tester.ensureVisible(find.byKey(Key('stop-${first.id}')));
    await tester.tap(find.byKey(Key('stop-${first.id}')));
    await tester.pumpAndSettle();
    await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
    await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
    semantics.dispose();
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  testWidgets('with a computer connected, a request that waits for the person '
      'says so and has Send', (tester) async {
    for (final (language, waits, send) in [
      ('en-US', 'Not sent yet', 'Send'),
      ('id-ID', 'Belum terkirim', 'Kirim'),
    ]) {
      var sent = 0;
      final state = await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: [language],
        onSend: (_) async {
          sent++;
          return const OverviewReply('view', '1');
        },
      );
      state.outbox.add(
        {'clientMessageId': 'm'},
        const Content('Brought back'),
        send: false,
      );
      await tester.pumpAndSettle();
      expect(find.text(waits), findsOneWidget);
      final button = find.byKey(const Key('submit-0'));
      expect(
        find.descendant(of: button, matching: find.text(send)),
        findsOneWidget,
      );
      await tester.tap(button);
      await tester.pumpAndSettle();
      expect(sent, 1);
      expect(button, findsNothing);
    }
  });

  testWidgets('a request this version cannot read offers no Send and no Edit', (
    tester,
  ) async {
    final dir = tempDir();
    DraftStore(dir).saveOutbox([
      {
        'clientMessageId': 'm',
        'parts': [
          {'kind': 'future'},
        ],
      },
    ]);
    await pumpApp(tester, DraftStore(dir), onSend: (_) async => null);
    expect(find.text('Not sent. Sandy needs an update first'), findsOneWidget);
    expect(byKey('submit-0'), findsNothing);
    expect(byKey('edit-0'), findsNothing);
    expect(byKey('remove-0'), findsOneWidget);
  });

  testWidgets('a replacement that cannot be saved is said, and stays out of '
      'the draft', (tester) async {
    final transfer = FixtureTransfer(
      outcomes: {batch[5].name: const FixtureOutcome.failed('damaged')},
    );
    addTearDown(transfer.dispose);
    final store = _Full(tempDir());
    final state = await pumpApp(
      tester,
      store,
      ports: Ports(files: FixtureFiles([batch[0]]), transfer: transfer),
    );
    await tester.enterText(find.byKey(const Key('composer')), 'A');
    state.ingest([batch[5]]);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('composer')), 'unrelated');
    await tester.pumpAndSettle();
    store.full = true;
    final file = state.outbox.requests.single.files.single;
    await tester.tap(find.byKey(Key('replace-${file.id}')));
    await tester.pumpAndSettle();
    expect(state.composer.files, isEmpty);
    expect(find.text('Not saved yet'), findsOneWidget);
  });
}

class _Full extends DraftStore {
  _Full(super.directory);
  bool full = false;
  @override
  bool saveOutbox(List<Map<String, Object?>> all) =>
      !full && super.saveOutbox(all);
}
