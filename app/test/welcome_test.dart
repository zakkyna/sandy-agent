import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';

import 'support.dart';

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
    expect(state.composer.text, 'Naikkan harga brownies 10%');
    expect(sent, isEmpty);

    // The examples give way, so a second tap cannot add to the request.
    await tester.tap(find.byKey(const Key('example-2')), warnIfMissed: false);
    await tester.pumpAndSettle();
    expect(state.composer.text, 'Naikkan harga brownies 10%');

    state.composer.clear();
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('example-2')));
    await tester.pumpAndSettle();
    expect(state.composer.text, 'Tulis pengingat stok opname hari Jumat');
  });

  testWidgets('a screen reader hears either the examples or the next steps', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    await pumpApp(tester, DraftStore(tempDir()));
    final example = find.semantics.byLabel('Raise the brownie price by 10%');
    final step = find.semantics.byLabel(
      'The result is checked before you see it',
    );
    expect(example, findsOne);
    expect(step, findsNothing);
    // The picture of a page is not read out as if it were a real result.
    expect(find.semantics.byLabel(RegExp('Banana bread')), findsNothing);
    await tester.enterText(find.byKey(const Key('composer')), 'Hello');
    await tester.pumpAndSettle();
    expect(example, findsNothing);
    expect(step, findsOne);
    handle.dispose();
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

  for (final size in const [Size(360, 780), Size(320, 480)]) {
    testWidgets('large text can be scrolled to its last line at $size', (
      tester,
    ) async {
      for (final (language, example, last) in [
        (
          'en-US',
          "Write a reminder for Friday's stock count",
          'You open it here and can ask for changes',
        ),
        (
          'id-ID',
          'Tulis pengingat stok opname hari Jumat',
          'Anda membukanya di sini dan bisa minta diubah',
        ),
      ]) {
        tester.platformDispatcher.textScaleFactorTestValue = 2;
        addTearDown(tester.platformDispatcher.clearAllTestValues);
        final state = await pumpApp(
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
        state.composer.insertText('x');
        await tester.pumpAndSettle();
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
}
