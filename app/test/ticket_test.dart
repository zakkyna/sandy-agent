import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/theme.dart';
import 'package:sandy/ticket.dart';

final until = DateTime(2026, 12, 24, 12, 10);
const main_ = Key('ticket-main');

const letter = LetterPage(
  from: (name: 'Rina', address: 'rina@contoh.example'),
  to: [
    (name: 'Ayu', address: 'ayu@contoh.example'),
    (name: 'Bima', address: 'bima.l1l1@contoh.example'),
  ],
  cc: [(name: '', address: 'ibu@contoh.example')],
  bcc: [(name: '', address: 'arsip@contoh.example')],
  body: 'Family lunch this Sunday at 11.',
  enclosures: [(name: 'Map.pdf', note: 'version 3, 1 page')],
);

TicketView send({
  String id = 'p1',
  TicketState state = TicketState.open,
  String? body,
}) => TicketView(
  id: id,
  ask: Ask.send,
  title: 'Send this invitation?',
  action: 'Send to 4 people',
  page: body == null
      ? letter
      : LetterPage(from: letter.from, to: letter.to, body: body),
  terms: const [(label: 'Cost', value: 'Free')],
  until: until,
  state: state,
  answered: until.subtract(const Duration(minutes: 4)),
  reason: 'This phone may not approve.',
);

final install = TicketView(
  id: 'p2',
  ask: Ask.install,
  title: 'Add a video tool?',
  action: 'Install and continue',
  page: const PartsPage(
    purpose: 'So your 6 photos can become a short video on this computer.',
    parts: [
      (name: 'Video maker 2.1', from: 'by Example Studio', size: '84 MB'),
    ],
    can: ['Read the 6 photos you chose'],
    cannot: ['Open other files', 'Use the internet'],
  ),
  terms: const [(label: 'Installs on', value: 'MacBook')],
  until: until,
);

final share = TicketView(
  id: 'p3',
  ask: Ask.share,
  title: 'May ChatGPT read this?',
  action: 'Allow once',
  page: const ExcerptPage(
    purpose: 'To check whether it reads well.',
    source: 'Invitation, version 3',
    words: 'Family lunch this Sunday at 11.',
  ),
  terms: const [(label: 'Cost', value: 'At most Rp0')],
  until: until,
);

void main() {
  late DateTime now;
  late int approved;
  setUp(() {
    now = until.subtract(const Duration(minutes: 5));
    approved = 0;
  });

  Future<void> show(
    WidgetTester tester,
    TicketView view, {
    String language = 'en',
    Size size = const Size(800, 1000),
    double textScale = 1,
    VoidCallback? onReview,
    Key? key,
  }) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      MaterialApp(
        key: key,
        theme: sandyTheme(Brightness.dark),
        locale: Locale(language),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        builder: (context, app) => MediaQuery(
          data: MediaQuery.of(context)
              .copyWith(textScaler: TextScaler.linear(textScale)),
          child: app!,
        ),
        home: Scaffold(
          body: SingleChildScrollView(
            padding: const EdgeInsets.all(16),
            child: Ticket(
              view: view,
              onApprove: () => approved++,
              onDecline: () {},
              onEdit: () {},
              onOptions: () {},
              onReview: onReview,
              now: () => now,
            ),
          ),
        ),
      ),
    );
    await tester.pump();
  }

  Future<void> settle(WidgetTester tester) => tester.pump(Ticket.settle);
  FilledButton button(WidgetTester tester) => tester.widget(find.byKey(main_));

  testWidgets('a press meant for something else cannot approve', (
    tester,
  ) async {
    await show(tester, send());
    await tester.tap(find.byKey(main_));
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pump();
    expect(approved, 0);

    await settle(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    expect(approved, 0, reason: 'the button never takes the focus itself');
    await tester.tap(find.byKey(main_));
    await tester.tap(find.byKey(main_));
    await tester.pump();
    expect(approved, 1);
    expect(button(tester).onPressed, isNull);
    expect(find.text('Saving your answer'), findsOneWidget);
  });

  testWidgets('nothing out of sight can be approved', (tester) async {
    await show(
      tester,
      send(body: [for (var i = 0; i < 90; i++) 'Line $i'].join('\n')),
    );
    await tester.pump();
    await settle(tester);
    expect(find.text('Send to 4 people'), findsNothing);
    await tester.ensureVisible(find.byKey(main_));
    await tester.tap(find.byKey(main_));
    await tester.pump();
    expect(approved, 0);

    // The same place now approves, so a double press must not reach it.
    await tester.ensureVisible(find.byKey(main_));
    await tester.tap(find.byKey(main_));
    expect(approved, 0);
    await settle(tester);
    await tester.tap(find.byKey(main_));
    expect(approved, 1);
  });

  testWidgets('a changed preview starts over', (tester) async {
    await show(tester, send());
    await settle(tester);
    await tester.tap(find.byKey(main_));
    await show(tester, send(id: 'p2'));
    await tester.tap(find.byKey(main_));
    expect(approved, 1, reason: 'the old answer and the old wait are gone');
    await settle(tester);
    await tester.tap(find.byKey(main_));
    expect(approved, 2);
  });

  testWidgets('it cannot be approved once its time is over', (tester) async {
    var reviews = 0;
    now = until.subtract(const Duration(seconds: 3));
    await show(tester, send(), onReview: () => reviews++);
    await settle(tester);
    expect(button(tester).onPressed, isNotNull);
    now = until;
    await tester.pump(const Duration(seconds: 3));
    expect(find.byKey(main_), findsNothing);
    expect(find.text('Too late'), findsOneWidget);
    expect(find.textContaining('Nothing was sent.'), findsOneWidget);
    await tester.tap(find.byKey(const Key('ticket-next')));
    expect((reviews, approved), (1, 0));
  });

  testWidgets('only an open ticket has an approve button', (tester) async {
    for (final (state, words) in [
      (TicketState.approved, 'It has not been sent yet.'),
      (TicketState.declined, 'Nothing was sent.'),
      (TicketState.changed, 'Nothing was sent.'),
      (TicketState.blocked, 'This phone may not approve. Nothing was sent.'),
      (TicketState.unsure, 'you do not need to press again'),
    ]) {
      await show(tester, send(state: state), key: ValueKey(state));
      await tester.pump(const Duration(seconds: 1));
      expect(find.byKey(main_), findsNothing, reason: '$state');
      expect(find.textContaining(words), findsOneWidget, reason: '$state');
      expect(find.byKey(const Key('ticket-decline')), findsNothing);
    }
  });

  testWidgets('is complete and readable in every size and language', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    for (final language in ['en', 'id']) {
      for (final (size, scale) in [
        (const Size(800, 1000), 1.0),
        (const Size(360, 780), 1.0),
        (const Size(320, 640), 2.0),
      ]) {
        for (final view in [send(), install, share]) {
          await show(
            tester,
            view,
            language: language,
            size: size,
            textScale: scale,
            key: UniqueKey(),
          );
          await settle(tester);
          await tester.pump(const Duration(seconds: 1));
          final reason = '$language $size x$scale ${view.id}';
          expect(tester.takeException(), isNull, reason: reason);
          if (view.ask == Ask.send) {
            for (final party in [...letter.to, ...letter.cc, ...letter.bcc]) {
              expect(find.text(party.address), findsOneWidget, reason: reason);
            }
          }
          await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
          await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
          await expectLater(tester, meetsGuideline(textContrastGuideline));
        }
      }
    }
    handle.dispose();
  }, variant: const TargetPlatformVariant({TargetPlatform.android}));
}
