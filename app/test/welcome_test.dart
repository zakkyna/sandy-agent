import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';

import 'support.dart';

Future<double> luminanceAt(WidgetTester tester, Offset spot) async {
  final view = tester.binding.renderViews.single;
  final layer = view.debugLayer! as OffsetLayer;
  return (await tester.runAsync(() async {
    final image = await layer.toImage(Offset.zero & view.size);
    final pixels = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
    final at = (spot.dy.floor() * image.width + spot.dx.floor()) * 4;
    final color = Color.fromARGB(
      255,
      pixels!.getUint8(at),
      pixels.getUint8(at + 1),
      pixels.getUint8(at + 2),
    );
    image.dispose();
    return color.computeLuminance();
  }))!;
}

void main() {
  // Owner: the person knows this is a trial version before relying on it.
  testWidgets('the screen says that it is an early version', (tester) async {
    for (final (language, before, after) in [
      ('en-US', 'still a trial version', 'Not sent yet'),
      ('id-ID', 'masih versi percobaan', 'Belum terkirim'),
    ]) {
      await pumpApp(tester, DraftStore(tempDir()), languages: [language]);
      expect(find.textContaining(before), findsOneWidget);
      await tester.enterText(find.byKey(const Key('composer')), 'Hello');
      await tester.pump();
      await tester.tap(find.byKey(const Key('send')));
      await tester.pumpAndSettle();
      expect(find.textContaining(after), findsOneWidget);
    }
  });

  testWidgets('the first screen shows no figures of somebody else', (
    tester,
  ) async {
    for (final language in ['en-US', 'id-ID']) {
      await pumpApp(tester, DraftStore(tempDir()), languages: [language]);
      expect(find.textContaining(RegExp('[0-9]')), findsNothing);
    }
  });

  // Use: U17. Large text and a screen reader: contrast, names, target size.
  for (final mode in [ThemeMode.light, ThemeMode.dark]) {
    testWidgets('the first screen is easy to read and press, ${mode.name}', (
      tester,
    ) async {
      final handle = tester.ensureSemantics();
      await pumpApp(
        tester,
        DraftStore(tempDir()),
        size: const Size(360, 780),
        themeMode: mode,
      );
      await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
      await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
      await expectLater(tester, meetsGuideline(textContrastGuideline));
      handle.dispose();
    }, variant: TargetPlatformVariant.only(TargetPlatform.android));
  }

  // Use: U17. A person with only the keyboard sees where they are.
  for (final mode in [ThemeMode.light, ThemeMode.dark]) {
    testWidgets('keyboard focus on the plus is easy to see, ${mode.name}', (
      tester,
    ) async {
      await pumpApp(tester, DraftStore(tempDir()), themeMode: mode);
      final plus = tester.getRect(find.byKey(const Key('add')));
      final spot = Offset(plus.left + 1, plus.center.dy);
      final rest = await luminanceAt(tester, spot);
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pumpAndSettle();
      final focused = await luminanceAt(tester, spot);
      expect(
        (max(rest, focused) + .05) / (min(rest, focused) + .05),
        greaterThanOrEqualTo(3),
      );
    });
  }

  for (final size in const [Size(360, 780), Size(320, 480)]) {
    testWidgets('large text can be scrolled to its last line at $size', (
      tester,
    ) async {
      for (final (language, last) in [
        ('en-US', 'Sandy is still a trial version'),
        ('id-ID', 'Sandy masih versi percobaan'),
      ]) {
        tester.platformDispatcher.textScaleFactorTestValue = 2;
        addTearDown(tester.platformDispatcher.clearAllTestValues);
        await pumpApp(
          tester,
          DraftStore(tempDir()),
          languages: [language],
          size: size,
        );
        Future<double> endOf(String text) async {
          await tester.drag(
            find.byType(CustomScrollView),
            const Offset(0, -5000),
          );
          await tester.pumpAndSettle();
          return tester.getRect(find.textContaining(text)).bottom;
        }

        expect(await endOf(last), lessThan(size.height), reason: last);
      }
    }, variant: TargetPlatformVariant.only(TargetPlatform.android));
  }

  for (final size in const [Size(1280, 800), Size(360, 780), Size(320, 480)]) {
    testWidgets('the editor and Send fit at $size in both languages', (
      tester,
    ) async {
      for (final language in ['en-US', 'id-ID']) {
        for (final scale in [1.0, 2.0]) {
          tester.platformDispatcher.textScaleFactorTestValue = scale;
          addTearDown(tester.platformDispatcher.clearAllTestValues);
          await pumpApp(
            tester,
            DraftStore(tempDir()),
            languages: [language],
            size: size,
          );
          expect(tester.takeException(), isNull, reason: '$language x$scale');
          await tester.ensureVisible(find.byKey(const Key('send')));
          await tester.pump();
          final send = tester.getRect(find.byKey(const Key('send')));
          expect(
            (Offset.zero & size).contains(send.center),
            isTrue,
            reason: '$language x$scale',
          );
        }
      }
    }, variant: TargetPlatformVariant.only(TargetPlatform.android));
  }

  /// A small phone, large text and an open keyboard: 460 points remain.
  Future<void> cramped(WidgetTester tester) async {
    tester.view.viewInsets = const FakeViewPadding(bottom: 320);
    addTearDown(tester.view.resetViewInsets);
    await tester.pumpAndSettle();
  }

  final long = 'Please compare both quotes. ' * 8;
  double sendBottom(WidgetTester tester) =>
      tester.getRect(find.byKey(const Key('send'))).bottom;

  // Use U17: large text on a small phone.
  testWidgets('Send stays above the keyboard at 360 wide with large text', (
    tester,
  ) async {
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    for (final (language, heading, scale) in [
      for (final scale in [1.0, 1.1, 1.3, 2.0]) ...[
        ('en-US', 'What do you need done?', scale),
        ('id-ID', 'Apa yang perlu dikerjakan?', scale),
      ],
    ]) {
      tester.platformDispatcher.textScaleFactorTestValue = scale;
      for (final text in ['', long]) {
        final reason = '$language x$scale ${text.length}';
        await pumpApp(
          tester,
          DraftStore(tempDir()),
          languages: [language],
          size: const Size(360, 780),
        );
        await cramped(tester);
        await tester.enterText(find.byKey(const Key('composer')), text);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull, reason: reason);
        expect(sendBottom(tester), lessThanOrEqualTo(460), reason: reason);
        tester.view.resetViewInsets();
        await tester.pumpAndSettle();
        expect(find.text(heading), findsOneWidget, reason: reason);
      }
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  testWidgets(
    'a long request in the conversation keeps Send above the keyboard',
    (tester) async {
      tester.platformDispatcher.textScaleFactorTestValue = 2;
      addTearDown(tester.platformDispatcher.clearAllTestValues);
      for (final language in ['en-US', 'id-ID']) {
        final state = await pumpApp(
          tester,
          DraftStore(tempDir()),
          languages: [language],
          size: const Size(360, 780),
        );
        await tester.enterText(find.byKey(const Key('composer')), 'Price list');
        await tester.pumpAndSettle();
        await tester.ensureVisible(find.byKey(const Key('send')));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('send')));
        await tester.pumpAndSettle();
        expect(state.outbox.requests, hasLength(1), reason: language);
        await cramped(tester);
        await tester.enterText(find.byKey(const Key('composer')), long);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull, reason: language);
        expect(sendBottom(tester), lessThanOrEqualTo(460), reason: language);
        expect(
          tester.getRect(find.byKey(const Key('composer'))).top,
          greaterThan(tester.getRect(find.text('Sandy')).bottom),
          reason: 'the whole editor, $language',
        );
        tester.view.resetViewInsets();
      }
    },
    variant: TargetPlatformVariant.only(TargetPlatform.android),
  );
}
