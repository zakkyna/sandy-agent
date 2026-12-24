import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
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

void main() {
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
    for (final name in ['Dictate', 'Live voice']) {
      expect(find.byTooltip(name), findsOneWidget, reason: name);
    }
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
      for (final (width, scale, named) in [
        (320.0, 1.0, true),
        (360.0, 1.3, true),
        (390.0, 1.5, true),
        (320.0, 2.0, false),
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
        expect(unlabelled(tester).contains('add'), !named, reason: reason);
      }
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  testWidgets('a held request says what to press and offers one next step', (
    tester,
  ) async {
    final transfer = FixtureTransfer(
      outcomes: {'invoice.pdf': const FixtureOutcome.failed('damaged')},
    );
    addTearDown(transfer.dispose);
    final files = FixtureFiles();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(files: files, transfer: transfer),
    );
    files.drop([batch[5]]);
    await tester.pumpAndSettle();
    bool enabled() =>
        tester.widget<ButtonStyleButton>(find.byKey(const Key('send'))).enabled;
    await tester.tap(find.byKey(const Key('send')));
    await tester.pump();
    expect(enabled(), isFalse, reason: 'already waiting to send');
    for (var i = 0; i < 6; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    await tester.pumpAndSettle();
    expect(
      find.text('Replace or remove the file, then press Send'),
      findsOneWidget,
    );
    expect(enabled(), isFalse);
  });
}
