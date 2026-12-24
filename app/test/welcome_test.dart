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
  testWidgets('an example becomes an editable request, never a sent one', (
    tester,
  ) async {
    final sent = <Object?>[];
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['id-ID'],
      onSend: (frozen) async {
        sent.add(frozen);
        return null;
      },
    );
    expect(find.text('Mau dibantu apa?'), findsOneWidget);
    await tester.tap(find.byKey(const Key('example-1')));
    await tester.pumpAndSettle();
    expect(state.composer.text, 'Bandingkan dua penawaran harga');
    expect(sent, isEmpty);

    // The examples give way, so a second tap cannot add to the request.
    await tester.tap(find.byKey(const Key('example-2')), warnIfMissed: false);
    await tester.pumpAndSettle();
    expect(state.composer.text, 'Bandingkan dua penawaran harga');

    state.composer.clear();
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('example-2')));
    await tester.pumpAndSettle();
    expect(state.composer.text, 'Buat undangan kumpul keluarga');
  });

  testWidgets('an example says that it can be tried, until something is '
      'written', (tester) async {
    final handle = tester.ensureSemantics();
    await pumpApp(tester, DraftStore(tempDir()));
    final example = find.semantics.byLabel(
      RegExp(r'^Compare two price quotes\s+Try it$'),
    );
    expect(example, findsOne);
    await tester.enterText(find.byKey(const Key('composer')), 'Hello');
    await tester.pumpAndSettle();
    expect(example, findsNothing);
    handle.dispose();
  });

  testWidgets('the screen says that Sandy cannot do the work yet', (
    tester,
  ) async {
    for (final (language, line) in [
      ('en-US', 'cannot do the work yet'),
      ('id-ID', 'belum bisa mengerjakannya'),
    ]) {
      await pumpApp(tester, DraftStore(tempDir()), languages: [language]);
      final says = find.textContaining(RegExp(line, caseSensitive: false));
      expect(says, findsOneWidget, reason: '$language before Send');
      await tester.enterText(find.byKey(const Key('composer')), 'Hello');
      await tester.pump();
      await tester.tap(find.byKey(const Key('send')));
      await tester.pumpAndSettle();
      expect(says, findsOneWidget, reason: '$language after Send');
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

  for (final mode in [ThemeMode.light, ThemeMode.dark]) {
    testWidgets('examples are readable and easy to press, ${mode.name}', (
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

  for (final mode in [ThemeMode.light, ThemeMode.dark]) {
    testWidgets('keyboard focus on an example is easy to see, ${mode.name}', (
      tester,
    ) async {
      await pumpApp(tester, DraftStore(tempDir()), themeMode: mode);
      // Just outside the card, where the counter shows around it.
      final card = tester.getRect(find.byKey(const Key('example-0')));
      final spot = Offset(card.left - 1, card.center.dy);
      final rest = await luminanceAt(tester, spot);
      // From the editor: Add files, then the first example.
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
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
      for (final (language, example) in [
        ('en-US', 'Write a family lunch invitation'),
        ('id-ID', 'Buat undangan kumpul keluarga'),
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
          return tester.getRect(find.text(text)).bottom;
        }

        expect(await endOf(example), lessThan(size.height), reason: example);
      }
    }, variant: TargetPlatformVariant.only(TargetPlatform.android));
  }

  testWidgets('the plus keeps its word for people who read large letters', (
    tester,
  ) async {
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    for (final (language, word) in [
      ('en-US', 'Add files'),
      ('id-ID', 'Tambah file'),
    ]) {
      for (final (width, scale) in [
        (320.0, 1.0),
        (320.0, 1.15),
        (320.0, 1.3),
        (360.0, 1.3),
        (360.0, 1.5),
        (375.0, 1.5),
        (390.0, 1.5),
        (320.0, 2.0),
      ]) {
        tester.platformDispatcher.textScaleFactorTestValue = scale;
        await pumpApp(
          tester,
          DraftStore(tempDir()),
          languages: [language],
          size: Size(width, 780),
        );
        final reason = '$language $width x$scale';
        expect(tester.takeException(), isNull, reason: reason);
        expect(find.text(word), findsOneWidget, reason: reason);
      }
      // With room to spare, the word and Send share one line.
      tester.platformDispatcher.textScaleFactorTestValue = 1;
      await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: [language],
        size: const Size(480, 780),
      );
      expect(
        tester.getCenter(find.byKey(const Key('add'))).dy,
        tester.getCenter(find.byKey(const Key('send'))).dy,
      );
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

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
}
