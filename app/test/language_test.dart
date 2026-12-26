import 'dart:io';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/general.dart';
import 'package:sandy/locale.dart';
import 'package:sandy/main.dart';

import 'support.dart';

void main() {
  // Use: the app opens in the language of the device, or the one chosen (U16).
  test('resolveLocale', () {
    const table = <(String?, List<String>, String)>[
      (null, ['id-ID'], 'id'),
      (null, ['in'], 'id'),
      (null, ['in_ID'], 'id'),
      (null, ['id'], 'id'),
      (null, ['en-GB'], 'en'),
      (null, ['fr-FR'], 'en'),
      (null, ['fr-FR', 'ID-id'], 'id'),
      (null, [], 'en'),
      ('id', ['en-US'], 'id'),
      ('en', ['id-ID'], 'en'),
      // Returning to the device preference.
      (null, ['id-ID', 'en-US'], 'id'),
      ('zz', ['id-ID'], 'id'),
    ];
    for (final (override, device, want) in table) {
      expect(
        resolveLocale(override, device, ['en', 'id']),
        want,
        reason: '$override $device',
      );
    }
    expect(resolveLocale(null, ['zh-TW'], ['en', 'zh-Hans']), 'en');
    expect(resolveLocale(null, ['zh-CN'], ['en', 'zh-Hans']), 'zh-Hans');
    expect(resolveLocale(null, ['es-MX'], ['en', 'es']), 'es');
    expect(resolveLocale(null, ['pt-PT'], ['en', 'pt-BR']), 'en');
  });

  // Owner: English and Indonesian are first-class (docs/localization.md).
  test('both catalogs have the same keys and placeholders', () {
    Map<String, List<String>> catalog(String code) {
      final json = jsonDecode(
        File('lib/l10n/app_$code.arb').readAsStringSync(),
      ) as Map<String, Object?>;
      return {
        for (final e in json.entries)
          if (!e.key.startsWith('@'))
            e.key: [
              for (final m in RegExp(r'\{(\w+)').allMatches(e.value! as String))
                m[1]!,
            ]..sort(),
      };
    }

    expect(catalog('id'), catalog('en'));
  });

  // Use: the language is switched in one window while a request is half written
  // (U16).
  testWidgets('switching one of two views keeps the draft as it was', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1600, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final dirs = [tempDir(), tempDir()];
    await tester.pumpWidget(
      Directionality(
        textDirection: TextDirection.ltr,
        child: Row(
          children: [
            for (final dir in dirs)
              Expanded(
                child: SandyApp(
                  store: DraftStore(dir),
                  deviceLanguages: const ['en-US'],
                ),
              ),
          ],
        ),
      ),
    );
    await tester.pumpAndSettle();
    final left = tester.state<GeneralScreenState>(
      find.byType(GeneralScreen).first,
    );
    left.setReplyTarget('m7', 'Friday menu');
    await tester.pump();
    final content = formattedReply();
    left.composer.load(content, base: 4, extent: 15);
    await tester.pumpAndSettle();
    final before = left.snapshot().toJson();

    await chooseLanguage(tester, 'id');

    expect(find.text('Asisten AI Anda'), findsWidgets);
    expect(
      find.text('Your AI assistant'),
      findsWidgets,
      reason: 'other view unchanged',
    );
    final after = left.snapshot().toJson();
    expect(after, before);
    expect(left.composer.selection.baseOffset, 4);
    expect(left.composer.selection.extentOffset, 15);
    expect(left.composer.content.text, content.text);
    expect(identities(left.composer.content), identities(content));
    expect(left.snapshot().replyTo, {'kind': 'reply', 'id': 'm7'});

    await chooseLanguage(tester, 'device');
    expect(find.text('Asisten AI Anda'), findsNothing);
  });

  // Owner: more languages follow (docs/localization.md).
  testWidgets('a long mixed-direction request renders', (tester) async {
    await pumpApp(tester, DraftStore(tempDir()), size: const Size(320, 640));
    const mixed =
        'Kirim harga שלום עולם مرحبا Rp 1.250.000 ke toko@example.com '
        '/tmp/harga.xlsx ';
    await tester.enterText(find.byKey(const Key('composer')), mixed * 20);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  });
}
