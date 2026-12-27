import 'dart:io';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/general.dart';
import 'package:sandy/l10n/app_localizations_en.dart';
import 'package:sandy/l10n/app_localizations_id.dart';
import 'package:sandy/locale.dart';
import 'package:sandy/main.dart';

import 'support.dart';

// gen-l10n checks syntax. Opening braces alternate between arguments
// and branch text, including when a branch refers to another argument.
Set<String> _arguments(String message) {
  final names = <String>{};
  final name = RegExp(r'\s*(\w+)');
  var depth = 0;
  for (var i = 0; i < message.length; i++) {
    if (message[i] == '{') {
      if (depth.isEven) {
        names.add(name.matchAsPrefix(message, i + 1)![1]!);
      }
      depth++;
    } else if (message[i] == '}') {
      depth--;
    }
  }
  return names;
}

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
    Map<String, Object?> load(String c) =>
        jsonDecode(File('lib/l10n/app_$c.arb').readAsStringSync())
            as Map<String, Object?>;
    Set<String> keys(Map<String, Object?> m) => {
      for (final k in m.keys)
        if (!k.startsWith('@')) k,
    };
    Object? types(Map<String, Object?> m, String k) =>
        ((m['@$k'] as Map?)?['placeholders'] as Map?)?.map(
          (n, p) => MapEntry(n, (p as Map)['type']),
        );
    final en = load('en'), id = load('id');
    expect(keys(id), keys(en));
    for (final k in keys(en)) {
      expect(
        _arguments(id[k]! as String),
        _arguments(en[k]! as String),
        reason: k,
      );
      if (id['@$k'] != null && en['@$k'] != null) {
        expect(types(id, k), types(en, k), reason: k);
      }
    }
  });

  // Fault: a name used inside just one plural branch must still be checked.
  test('catalog checks distinguish branch text from arguments', () {
    expect(_arguments('{n, plural, one{Word} other{{who} said {n} words}}'), {
      'n',
      'who',
    });
    expect(
      _arguments('{n, plural, one{Word} other{{n} words}}'),
      _arguments('{n} kata'),
    );
  });

  // Use: both languages show the actual number even with different plural rules.
  test('simulation counts in English and Indonesian', () {
    final en = AppLocalizationsEn();
    final id = AppLocalizationsId();
    for (final count in [0, 1, 2, 27]) {
      final people = count == 1 ? 'person' : 'people';
      final suffix = count == 1 ? '' : 's';
      expect(en.simYes(count), 'Simulate sending to $count $people');
      expect(id.simYes(count), 'Simulasikan ke $count orang');
      expect(
        en.simEditHidden(count),
        contains('$count hidden character$suffix'),
      );
      expect(id.simEditHidden(count), contains('$count karakter tersembunyi'));
      expect(en.simEditFiles(count), '$count file$suffix');
      expect(id.simEditFiles(count), '$count file');
    }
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
