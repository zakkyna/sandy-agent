import 'dart:math';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/ports.dart';

import 'support.dart';

class CountingFiles implements FileSource {
  int asked = 0;

  @override
  Future<List<IncomingFile>> browse({bool pictures = false}) async {
    asked++;
    return const [];
  }

  @override
  Stream<List<IncomingFile>> get drops => const Stream.empty();

  @override
  Stream<int> get over => const Stream.empty();
}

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
    await tester.tap(find.byKey(const Key('example-0')));
    await tester.pumpAndSettle();
    const words =
        'Tulis pesan sopan meminta pemilik kos memperbaiki keran yang bocor';
    expect(state.composer.text, words);
    expect(sent, isEmpty);

    // The examples give way, so a second tap cannot add to the request.
    await tester.tap(find.byKey(const Key('example-0')), warnIfMissed: false);
    await tester.pumpAndSettle();
    expect(state.composer.text, words);
  });

  // Owner: before trying an example a person reads what comes out of it.
  testWidgets('an example says what comes out, until something is written', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    await pumpApp(tester, DraftStore(tempDir()));
    final works = find.semantics.byLabel(
      RegExp(
        r'^Add up this sheet and tell me what stands out\s+From a sheet or a '
        r'document: an answer with the figures\s+Try it$',
      ),
    );
    expect(works, findsOne);
    await tester.enterText(find.byKey(const Key('composer')), 'Hello');
    await tester.pumpAndSettle();
    expect(works, findsNothing);
    handle.dispose();
  });

  // Use: a first look at Sandy.
  testWidgets('the examples ask for a file only when they need one', (
    tester,
  ) async {
    for (final (example, asks) in [(0, 0), (1, 1), (2, 1)]) {
      final files = CountingFiles();
      await pumpApp(tester, DraftStore(tempDir()), ports: Ports(files: files));
      await tester.ensureVisible(find.byKey(Key('example-$example')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(Key('example-$example')));
      await tester.pumpAndSettle();
      expect(files.asked, asks, reason: 'example $example');
    }
  });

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
      // From the editor: Add files, Send, then the first example.
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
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
        ('en-US', 'From many photos at once: smaller ones'),
        ('id-ID', 'Dari banyak foto sekaligus: foto yang lebih kecil'),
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

  /// A small phone, large text and an open keyboard: 460 points remain.
  Future<void> cramped(WidgetTester tester) async {
    tester.view.viewInsets = const FakeViewPadding(bottom: 320);
    addTearDown(tester.view.resetViewInsets);
    await tester.pumpAndSettle();
  }

  final long = 'Please compare both quotes. ' * 8;
  double sendBottom(WidgetTester tester) =>
      tester.getRect(find.byKey(const Key('send'))).bottom;

  testWidgets('Send stays above the keyboard at 360 wide with 200% text', (
    tester,
  ) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    for (final (language, heading) in [
      ('en-US', 'What do you need done?'),
      ('id-ID', 'Mau dibantu apa?'),
    ]) {
      for (final text in ['', long]) {
        final reason = '$language ${text.length}';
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
