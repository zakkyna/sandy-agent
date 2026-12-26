import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/catalog.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/general.dart';
import 'package:sandy/ports.dart';

import 'catalog_data.dart';
import 'support.dart';

const macOS = TargetPlatformVariant({TargetPlatform.macOS});
final field = find.byKey(const Key('composer'));
final panel = find.byKey(const Key('suggestions'));

/// Types [chars] one at a time, as a keyboard does.
Future<void> typeKeys(
  WidgetTester tester,
  GeneralScreenState state,
  String chars,
) async {
  for (final char in chars.characters) {
    final c = state.composer;
    final at = c.selection.isValid ? c.selection : null;
    final start = at?.start ?? c.text.length;
    final end = at?.end ?? c.text.length;
    await typeValue(
      tester,
      TextEditingValue(
        text: c.text.replaceRange(start, end, char),
        selection: TextSelection.collapsed(offset: start + char.length),
      ),
    );
  }
  await tester.pumpAndSettle();
}

Future<void> press(WidgetTester tester, LogicalKeyboardKey key) async {
  await tester.sendKeyEvent(key);
  await tester.pumpAndSettle();
}

String? chosen(GeneralScreenState s) => s.picker.highlighted?.key;

List<String> offered(GeneralScreenState s) => [
  for (final item in s.picker.items) item.key,
];

void main() {
  late FixtureCatalog catalog;
  setUp(() => catalog = FixtureCatalog(bakerySnapshot));

  Future<GeneralScreenState> open(
    WidgetTester tester, {
    List<String> languages = const ['en-US'],
    Size size = const Size(1280, 800),
  }) => pumpApp(
    tester,
    DraftStore(tempDir()),
    languages: languages,
    size: size,
    ports: Ports(catalog: catalog),
  );

  // Fault: newer results arrive while a choice is being made.
  testWidgets(
    'keeps the highlighted choice when results arrive in another order',
    (tester) async {
      final state = await open(tester);
      await typeKeys(tester, state, '@menu');
      expect(panel, findsOneWidget);
      await press(tester, LogicalKeyboardKey.arrowDown);
      final picked = chosen(state);
      expect(picked, 'skill:skill-menu-old@1');

      // A newer index ranks the other one first and adds another match.
      catalog.push(
        CatalogSnapshot(
          items: [
            const CatalogItem('skill', 'skill-aaa', {
              'en': 'Menu audit',
            }, recent: 9),
            ...bakery.reversed,
          ],
          actions: bakerySnapshot.actions,
        ),
      );
      await tester.pumpAndSettle();
      expect(chosen(state), picked);
      await press(tester, LogicalKeyboardKey.enter);
      expect(identities(state.composer.content), [
        'reference:skill-menu-old@1',
      ]);
    },
    variant: macOS,
  );

  // Use: an address, a path or a quote with @ or / in it is typed (U36).
  testWidgets('only deliberate typing at a token boundary opens it', (
    tester,
  ) async {
    final state = await open(tester);
    Future<void> fresh([String text = '']) async {
      state.composer.load(Content(text));
      await tester.pumpAndSettle();
    }

    for (final (before, typed) in [
      ('mail me at toko', '@menu'),
      ('see https:', '//example.com/menu'),
      ('open /tmp', '/menu'),
      ('```\n', '@menu'),
      ('run `cat ', '/menu'),
      ('she said "', '@menu'),
      ('> ', '@menu'),
    ]) {
      await fresh(before);
      await typeKeys(tester, state, typed);
      expect(panel, findsNothing, reason: '$before$typed');
      expect(state.composer.text, '$before$typed');
    }
    // A path typed from the start stops being a command at its second slash.
    await fresh();
    await typeKeys(tester, state, '/tmp/prices.xlsx');
    expect(panel, findsNothing);
    expect(state.composer.text, '/tmp/prices.xlsx');

    // Inserted and pasted text stays as it is.
    await fresh();
    state.composer.insertText('@');
    await tester.pumpAndSettle();
    expect(panel, findsNothing);
    state.composer.clipboard = FixtureClipboard(
      const PasteData(text: '/create @menu'),
    );
    await fresh();
    await state.composer.paste();
    await tester.pumpAndSettle();
    expect(panel, findsNothing);
    expect(state.composer.text, '/create @menu');

    // Never while the input method is composing the sign itself.
    await fresh();
    await typeValue(
      tester,
      const TextEditingValue(
        text: '@',
        selection: TextSelection.collapsed(offset: 1),
        composing: TextRange(start: 0, end: 1),
      ),
    );
    expect(panel, findsNothing);

    for (final before in ['', 'use ', '(', 'roti 🍞']) {
      await fresh(before);
      await typeKeys(tester, state, '@');
      expect(panel, findsOneWidget, reason: before);
    }
  });

  testWidgets('groups, narrowing, aliases, duplicates and empty results', (
    tester,
  ) async {
    final state = await open(tester);
    await typeKeys(tester, state, '@menu');
    expect(offered(state).map((k) => k.split(':').first), [
      'skill',
      'skill',
      'result',
      'project',
      'conversation',
    ]);
    // Equal names are told apart by source and version.
    expect(find.text('Bakery kit, version 2'), findsOneWidget);
    expect(find.text('My skills, version 1'), findsOneWidget);

    await typeKeys(tester, state, ' zzz');
    expect(panel, findsNothing, reason: 'no match after a space closes it');

    state.composer.load(const Content());
    await typeKeys(tester, state, '@skill menu');
    expect(offered(state), ['skill:skill-menu@2', 'skill:skill-menu-old@1']);
    state.composer.load(const Content());
    await typeKeys(tester, state, '@zzz');
    expect(find.text('No matches'), findsOneWidget);
    // With nothing to accept, Enter is still the send key.
    expect(state.picker.highlighted, isNull);

    await press(tester, LogicalKeyboardKey.escape);
    await chooseLanguage(tester, 'id');
    for (final query in ['@inventaris', '@keahlian hitung']) {
      state.composer.load(const Content());
      await typeKeys(tester, state, query);
      expect(offered(state), ['skill:skill-stock@1'], reason: query);
    }
    state.composer.load(const Content());
    await typeKeys(tester, state, '/penjadwalan');
    expect(offered(state), isEmpty, reason: 'schedule is not available');
    state.composer.load(const Content());
    await typeKeys(tester, state, '/review');
    expect(offered(state), ['tool:review@1'], reason: 'every language');
  });

  // Use: a choice is made with the keyboard (U17).
  testWidgets('arrows, Enter and Escape never send or move the caret', (
    tester,
  ) async {
    final sent = <Object>[];
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(catalog: catalog),
      onSend: (frozen) async {
        sent.add(frozen);
        return null;
      },
    );
    await typeKeys(tester, state, 'Use @menu');
    await press(tester, LogicalKeyboardKey.escape);
    expect(panel, findsNothing);
    expect(state.composer.text, 'Use @menu');
    expect(state.composer.selection, const TextSelection.collapsed(offset: 9));

    await typeKeys(tester, state, ' @stock');
    await tester.sendKeyDownEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyRepeatEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(sent, isEmpty);
    expect(state.composer.text, 'Use @menu $placeholder');
    expect(identities(state.composer.content), ['reference:skill-stock@1']);
    expect(tester.widget<TextField>(field).focusNode!.hasFocus, isTrue);
  }, variant: macOS);

  // Use: a choice is made with a screen reader (U17).
  testWidgets('screen readers hear the option, its group and the count', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    final state = await open(tester);
    await typeKeys(tester, state, '@menu');
    expect(
      find.bySemanticsLabel(
        'Menu layout, Bakery kit, version 2, Skills, 1 of 5',
      ),
      findsWidgets,
    );
    await press(tester, LogicalKeyboardKey.arrowUp);
    expect(
      find.bySemanticsLabel('Supplier menu talk, Conversations, 5 of 5'),
      findsWidgets,
    );
    semantics.dispose();
  }, variant: macOS);

  // Fault: the list is slow, while an input method is still writing (U16).
  testWidgets('delayed results and results during composition', (tester) async {
    catalog = FixtureCatalog(bakerySnapshot, delay: const Duration(seconds: 2));
    final state = await open(tester);
    await typeKeys(tester, state, '@');
    await typeValue(
      tester,
      const TextEditingValue(
        text: '@menu',
        selection: TextSelection.collapsed(offset: 5),
        composing: TextRange(start: 1, end: 5),
      ),
    );
    await tester.pump();
    await tester.pump();
    expect(find.text('Looking…'), findsOneWidget);
    await tester.pump(const Duration(seconds: 2));
    await tester.pumpAndSettle();
    expect(offered(state), hasLength(5));
    expect(state.composer.value.composing, const TextRange(start: 1, end: 5));
  });

  testWidgets('Create and Skills lead to their own choices', (tester) async {
    final state = await open(tester);
    await typeKeys(tester, state, '/');
    expect(offered(state), isNot(contains('tool:schedule@1')));
    expect(offered(state), isNot(contains('tool:research@1')));
    await typeKeys(tester, state, 'create');
    await press(tester, LogicalKeyboardKey.enter);
    await typeKeys(tester, state, 'pdf');
    await press(tester, LogicalKeyboardKey.enter);
    await typeKeys(tester, state, ' from /skills');
    await press(tester, LogicalKeyboardKey.enter);
    await typeKeys(tester, state, 'stock');
    await press(tester, LogicalKeyboardKey.enter);
    expect(state.composer.text, '$placeholder from $placeholder');
    expect(identities(state.composer.content), [
      'reference:create.pdf@1',
      'reference:skill-stock@1',
    ]);
    expect(find.text('Create PDF'), findsOneWidget);
  }, variant: macOS);

  // Use: something is added by touch with the plus button (U36).
  testWidgets('the plus menu picks the same things by touch', (tester) async {
    final state = await open(tester, size: const Size(360, 780));
    await tester.enterText(field, 'Use  today');
    state.composer.selection = const TextSelection.collapsed(offset: 4);
    await tester.pump();

    // Dismissing puts the caret back exactly where it was.
    await tester.tap(find.byKey(const Key('add')));
    await tester.pumpAndSettle();
    expect(find.byType(BottomSheet), findsOneWidget);
    expect(find.text('Needs your computer connected'), findsNothing);
    await tester.tapAt(const Offset(10, 10));
    await tester.pumpAndSettle();
    expect(state.composer.selection, const TextSelection.collapsed(offset: 4));
    expect(tester.widget<TextField>(field).focusNode!.hasFocus, isTrue);

    await tester.tap(find.byKey(const Key('add')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('menu-search')), 'stock');
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('choice-skill:skill-stock@1')));
    await tester.pumpAndSettle();
    expect(state.composer.text, 'Use $placeholder today');
    expect(identities(state.composer.content), ['reference:skill-stock@1']);
    expect(state.composer.selection, const TextSelection.collapsed(offset: 5));
    expect(tester.widget<TextField>(field).focusNode!.hasFocus, isTrue);

    // Actions that do not work now are explained, not hidden.
    await tester.tap(find.byKey(const Key('add')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('menu-search')), 'sched');
    await tester.pumpAndSettle();
    expect(find.text('When your computer is connected'), findsOneWidget);
    expect(
      find.bySemanticsLabel('Schedule, Needs your computer connected'),
      findsOneWidget,
    );
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  testWidgets('on desktop the plus menu is anchored to its button', (
    tester,
  ) async {
    final state = await open(tester);
    await tester.tap(find.byKey(const Key('add')));
    await tester.pumpAndSettle();
    expect(find.byType(BottomSheet), findsNothing);
    final menu = tester.getRect(find.byKey(const Key('menu-list')));
    final button = tester.getRect(find.byKey(const Key('add')));
    // Against the button, on whichever side has the room.
    expect(
      menu.top - button.bottom < 80 || button.top - menu.bottom < 80,
      isTrue,
    );
    expect(menu.overlaps(button), isFalse);
    await press(tester, LogicalKeyboardKey.escape);
    expect(find.byKey(const Key('menu-list')), findsNothing);
    expect(tester.widget<TextField>(field).focusNode!.hasFocus, isTrue);
    expect(state.composer.text, isEmpty);
  }, variant: macOS);

  // What was chosen stands against what the host lists now.

  Ref menu(String version) =>
      Ref.reference('skill', 'skill-menu', version, 'Menu layout');
  Content using(Ref ref) => Content('Use $placeholder now', const [], [ref]);
  CatalogSnapshot listing(List<CatalogItem> items) =>
      CatalogSnapshot(items: items, actions: bakerySnapshot.actions);
  bool canSend(WidgetTester tester) =>
      tester.state<GeneralScreenState>(find.byType(GeneralScreen)).canSend;
  Future<void> tap(WidgetTester tester, String key) async {
    await tester.tap(find.byKey(Key(key)));
    await tester.pumpAndSettle();
  }

  // Fault: something that was chosen is gone before the request is sent.
  testWidgets(
    'a removed skill is marked and blocks Send, also after a restart',
    (tester) async {
      final dir = tempDir();
      Future<GeneralScreenState> start() =>
          pumpApp(tester, DraftStore(dir), ports: Ports(catalog: catalog));
      var state = await start();
      state.composer.load(using(menu('2')));
      await tester.pumpAndSettle();
      expect(canSend(tester), isTrue);

      catalog.current = listing(bakery.sublist(1));
      catalog.push(catalog.current);
      await tester.pumpAndSettle();
      for (var run = 0; run < 2; run++) {
        expect(find.text('Not available: Menu layout'), findsOneWidget);
        expect(find.text('Menu layout is no longer available'), findsOneWidget);
        expect(find.byKey(const Key('use-new')), findsNothing);
        expect(canSend(tester), isFalse);
        state.flush();
        await tester.pumpWidget(const SizedBox());
        state = await start();
      }
      expect(identities(state.composer.content), ['reference:skill-menu@2']);
      await tap(tester, 'remove-item');
      expect(state.composer.text, 'Use  now');
      expect(canSend(tester), isTrue);
    },
  );

  // Fault: something that was chosen changed before the request is sent.
  testWidgets('a changed skill is sent only in the version the person keeps', (
    tester,
  ) async {
    final sent = <Map<String, Object?>>[];
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(catalog: catalog),
      onSend: (frozen) async {
        sent.add(frozen);
        return null;
      },
    );
    state.composer.load(
      Content('$placeholder and $placeholder', const [], [
        menu('1'),
        menu('1'),
      ]),
    );
    await tester.pumpAndSettle();
    expect(find.text('Changed: Menu layout'), findsNWidgets(2));
    expect(
      find.text('Menu layout has changed since you chose it'),
      findsOneWidget,
    );
    expect(canSend(tester), isFalse);
    state.send();
    expect(sent, isEmpty);

    await tap(tester, 'use-new');
    expect(identities(state.composer.content), [
      'reference:skill-menu@2',
      'reference:skill-menu@2',
    ]);
    expect(find.textContaining('Changed'), findsNothing);
    state.composer.undo();
    await tester.pumpAndSettle();
    expect(find.text('Changed: Menu layout'), findsNWidgets(2));

    await tap(tester, 'remove-item');
    expect(state.composer.text, ' and ');
    state.composer.undo();
    await tester.pumpAndSettle();
    expect(state.composer.refs, hasLength(2), reason: 'one undo');

    await tap(tester, 'use-new');
    await tap(tester, 'send');
    expect(
      [
        for (final part in sent.single['parts']! as List)
          if ((part as Map)['kind'] == 'reference') part['version'],
      ],
      ['2', '2'],
    );
  });

  // Fault: something that was chosen is renamed before the request is sent.
  testWidgets('a renamed item keeps its identity and shows the new name', (
    tester,
  ) async {
    final state = await open(tester);
    state.composer.load(using(menu('2')));
    await tester.pumpAndSettle();
    await typeKeys(tester, state, '.');

    catalog.push(
      listing(const [
        CatalogItem('skill', 'skill-menu', {
          'en': 'Menu design',
          'id': 'Desain menu',
        }, version: '2'),
      ]),
    );
    await tester.pumpAndSettle();
    expect(find.text('Menu design'), findsOneWidget);
    expect(identities(state.composer.content), ['reference:skill-menu@2']);
    state.composer.undo();
    await tester.pumpAndSettle();
    expect(state.composer.refs.single.label, 'Menu design');
    expect(canSend(tester), isTrue);

    await chooseLanguage(tester, 'id');
    expect(state.composer.refs.single.label, 'Menu design');
  });

  // Fault: the list has not arrived.
  testWidgets('an empty catalog judges nothing', (tester) async {
    final state = await open(tester);
    catalog.push(const CatalogSnapshot());
    state.composer.load(using(menu('7')));
    await tester.pumpAndSettle();
    expect(find.text('Menu layout'), findsOneWidget);
    expect(canSend(tester), isTrue);
  });

  testWidgets('one line at a time in the header, in both languages', (
    tester,
  ) async {
    for (final (language, unavailable, length, changed) in [
      (
        'en-US',
        'Remove the unavailable item to send.',
        'One request can hold',
        'Menu layout has changed since you chose it',
      ),
      (
        'id-ID',
        'Hapus item yang tidak tersedia agar bisa mengirim.',
        'Satu permintaan muat',
        'Menu layout sudah berubah sejak Anda pilih',
      ),
    ]) {
      final state = await open(tester, languages: [language]);
      final long = 'a' * (maxTextBytes + 1);
      state.composer.load(
        Content('$placeholder $placeholder $long', const [], [
          menu('1'),
          const Ref.reference('skill', 'skill-stock', '1', 'Stock count'),
        ]),
      );
      state.revoke('skill-stock', '1');
      await tester.pumpAndSettle();
      expect(find.text(unavailable), findsOneWidget);
      expect(find.textContaining(length), findsNothing);
      expect(find.text(changed), findsNothing);

      state.composer.removeReference(state.composer.refs.last);
      await tester.pumpAndSettle();
      expect(find.text(unavailable), findsNothing);
      expect(find.textContaining(length), findsOneWidget);
      expect(find.text(changed), findsNothing);

      final at = state.composer.text.length - long.length;
      state.composer.replaceRange(at, at + long.length, const Content('ok'));
      await tester.pumpAndSettle();
      expect(find.textContaining(length), findsNothing);
      expect(find.text(changed), findsOneWidget);
    }
  });
}
