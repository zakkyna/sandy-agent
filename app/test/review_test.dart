import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/review.dart';
import 'package:sandy/theme.dart';

const _states = {
  'missing': Review('1', false, Brain(BrainStatus.missing)),
  'waiting': Review('2', false, Brain(BrainStatus.signingIn)),
  'off': Review(
    '3',
    false,
    Brain(BrainStatus.ready, maker: BrainMaker.openrouter),
  ),
  'on': Review(
    '4',
    true,
    Brain(BrainStatus.ready, maker: BrainMaker.openrouter),
  ),
  'signed out': Review(
    '5',
    false,
    Brain(
      BrainStatus.signedOut,
      maker: BrainMaker.openrouter,
      problem: SignInProblem.timedOut,
    ),
  ),
};

/// A phone width at twice the text size, in [locale].
Future<void> show(
  WidgetTester tester,
  Widget child, {
  String locale = 'en',
  Brightness brightness = Brightness.light,
}) => tester.pumpWidget(
  MaterialApp(
    locale: Locale(locale),
    localizationsDelegates: AppLocalizations.localizationsDelegates,
    supportedLocales: AppLocalizations.supportedLocales,
    theme: sandyTheme(brightness),
    builder: (context, app) => MediaQuery(
      data: MediaQuery.of(context)
          .copyWith(textScaler: const TextScaler.linear(2)),
      child: app!,
    ),
    home: Scaffold(
      body: Align(
        alignment: Alignment.topLeft,
        child: SizedBox(width: 360, child: SingleChildScrollView(child: child)),
      ),
    ),
  ),
);

ReviewCard card(
  Review review, {
  BrainMaker primary = BrainMaker.chatgpt,
  bool pending = false,
  void Function(ReviewControl, [BrainMaker?])? onControl,
}) => ReviewCard(
  review: review,
  primary: primary,
  pending: pending,
  onControl: onControl ?? (_, [_]) {},
);

AppLocalizations words(WidgetTester tester) =>
    AppLocalizations.of(tester.element(find.byType(Scaffold)));

Future<void> tapControl(WidgetTester tester, String key) async {
  final control = find.byKey(Key(key));
  await tester.ensureVisible(control);
  await tester.pumpAndSettle();
  expect(control.hitTestable(), findsOneWidget);
  await tester.tap(control);
}

void main() {
  // Use: the second service reports its own allowance.
  testWidgets('ready second OpenRouter shows its latest allowance', (
    tester,
  ) async {
    await show(
      tester,
      card(
        const Review(
          '6',
          false,
          Brain(
            BrainStatus.ready,
            maker: BrainMaker.openrouter,
            freeLeft: 25,
            freeLimit: 50,
          ),
        ),
      ),
    );
    final t = words(tester);
    expect(find.text(t.usingFreeLeft(25)), findsOneWidget);
    expect(find.text(t.allowanceLeft('50')), findsOneWidget);
    expect(find.text(t.unknownAllowance), findsNothing);
    final bar = tester.widget<LinearProgressIndicator>(
      find.byType(LinearProgressIndicator),
    );
    expect(bar.value, 0.5);
  });

  // Fault U04. A press started on one translation must not approve new terms.
  testWidgets('stale review confirmation cannot cross a language change', (
    tester,
  ) async {
    final asked = <ReviewControl>[];
    Widget terms() =>
        card(_states['off']!, onControl: (value, [_]) => asked.add(value));
    await show(tester, terms());
    await tapControl(tester, 'review-ask');
    await tester.pump();
    final yes = find.byKey(const Key('review-confirm'));
    await tester.ensureVisible(yes);
    await tester.pumpAndSettle();
    final old = tester.widget<TextButton>(yes).onPressed!;
    final gesture = await tester.startGesture(tester.getCenter(yes));
    await show(tester, terms(), locale: 'id');
    await tester.pumpAndSettle();
    await gesture.up();
    await tester.pumpAndSettle();
    expect(asked, isEmpty);
    old();
    expect(asked, isEmpty);
    await tapControl(tester, 'review-confirm');
    expect(asked, [ReviewControl.automatic]);
  });

  // Owner U13. Two models of the same service cannot review each other here.
  testWidgets('one service cannot be enabled as a second reader', (
    tester,
  ) async {
    await show(tester, card(_states['off']!, primary: BrainMaker.openrouter));
    expect(find.byKey(const Key('review-ask')), findsNothing);
    expect(find.byKey(const Key('review-confirm')), findsNothing);
  });

  // Owner, U13: every state is readable on a phone at twice the text size, in
  // both languages and both themes, and no address is ever shown.
  for (final locale in ['en', 'id']) {
    for (final brightness in Brightness.values) {
      for (final MapEntry(key: state, value: review) in _states.entries) {
        testWidgets('$state fits at 360 and 200%, $locale, $brightness', (
          tester,
        ) async {
          await show(
            tester,
            card(review),
            locale: locale,
            brightness: brightness,
          );
          expect(tester.takeException(), isNull);
          expect(tester.getSize(find.byKey(const Key('review'))).width, 360);
          expect(find.textContaining('://'), findsNothing);
          expect(find.textContaining('www.'), findsNothing);
        });
      }
    }
  }

  // Owner, U13: signing in is its own step and names the other service.
  testWidgets('connecting asks for the service that is not the first', (
    tester,
  ) async {
    final asked = <(ReviewControl, BrainMaker?)>[];
    await show(
      tester,
      card(
        _states['missing']!,
        onControl: (control, [maker]) => asked.add((control, maker)),
      ),
    );
    await tapControl(tester, 'review-sign-in');
    expect(asked, [(ReviewControl.signIn, BrainMaker.openrouter)]);
    expect(find.text('Connect OpenRouter'), findsOneWidget);
    await show(
      tester,
      card(_states['missing']!, primary: BrainMaker.openrouter),
    );
    expect(find.text('Connect ChatGPT'), findsOneWidget);
  });

  // Owner, U13: a tap in flight cannot be repeated.
  testWidgets('nothing can be pressed while a request is pending', (
    tester,
  ) async {
    var asked = 0;
    for (final review in _states.values) {
      await show(
        tester,
        card(review, pending: true, onControl: (_, [_]) => asked++),
      );
      for (final button in tester.widgetList<ButtonStyleButton>(
        find.byWidgetPredicate((w) => w is ButtonStyleButton),
      )) {
        expect(button.onPressed, isNull);
      }
    }
    expect(asked, 0);
  });

  // Owner, U13: the terms come first. Nothing is sent to the host until the
  // person agrees, and "not now" sends nothing.
  testWidgets('turning on shows the terms and asks only after agreeing', (
    tester,
  ) async {
    final asked = <ReviewControl>[];
    await show(
      tester,
      card(_states['off']!, onControl: (control, [_]) => asked.add(control)),
    );
    await tapControl(tester, 'review-ask');
    await tester.pump();
    expect(asked, isEmpty);
    final t = words(tester);
    expect(find.text(t.reviewAskTitle('OpenRouter')), findsOneWidget);
    for (final line in [
      t.reviewReads('OpenRouter', 'ChatGPT'),
      t.reviewPrivate('OpenRouter'),
      t.reviewKept('OpenRouter'),
      t.reviewQuota,
    ]) {
      expect(find.text(line), findsOneWidget);
    }
    await tapControl(tester, 'review-not-now');
    await tester.pump();
    expect(asked, isEmpty);
    expect(find.byKey(const Key('review-ask')), findsOneWidget);
    await tapControl(tester, 'review-ask');
    await tester.pump();
    await tapControl(tester, 'review-confirm');
    expect(asked, [ReviewControl.automatic]);
  });

  // Owner, U13: what the person agreed to belongs to one account. A new
  // revision from the host closes terms that were read for the old one.
  testWidgets('terms close when the host shows something new', (tester) async {
    await show(tester, card(_states['off']!));
    await tapControl(tester, 'review-ask');
    await tester.pump();
    expect(find.byKey(const Key('review-terms')), findsOneWidget);
    await show(
      tester,
      card(
        const Review(
          '9',
          false,
          Brain(BrainStatus.ready, maker: BrainMaker.openrouter),
        ),
      ),
    );
    expect(find.byKey(const Key('review-terms')), findsNothing);
  });

  // Owner, U13: a stalled reviewer can only be signed out.
  testWidgets('a stalled reviewer offers only sign out', (tester) async {
    final asked = <ReviewControl>[];
    const unavailable = Review(
      '6',
      false,
      Brain(
        BrainStatus.unavailable,
        maker: BrainMaker.openrouter,
        availability: Availability.billingUnknown,
      ),
    );
    await show(
      tester,
      card(unavailable, onControl: (control, [_]) => asked.add(control)),
    );
    expect(find.byKey(const Key('review-ask')), findsNothing);
    expect(find.byKey(const Key('review-sign-in')), findsNothing);
    await tapControl(tester, 'review-sign-out');
    expect(asked, [ReviewControl.signOut]);
  });

  // Owner, U13: when the host reports on, off and sign out are offered
  // and the terms are not.
  testWidgets('on offers off and sign out, and no terms', (tester) async {
    final asked = <ReviewControl>[];
    await show(
      tester,
      card(_states['on']!, onControl: (control, [_]) => asked.add(control)),
    );
    expect(find.byKey(const Key('review-ask')), findsNothing);
    await tapControl(tester, 'review-off');
    await tapControl(tester, 'review-sign-out');
    expect(asked, [ReviewControl.off, ReviewControl.signOut]);
  });

  // Owner, U13: a stand-in is no second service and makes no claim.
  testWidgets('a test service shows nothing', (tester) async {
    await show(tester, card(_states['missing']!, primary: BrainMaker.test));
    expect(find.byKey(const Key('review')), findsNothing);
  });

  // Owner, U13: each answer says only what is known, in both languages.
  for (final locale in ['en', 'id']) {
    testWidgets('the line under an answer, $locale', (tester) async {
      await show(
        tester,
        const Column(
          children: [
            ReviewedLine(Reviewed(BrainMaker.openrouter, ReviewStatus.revised)),
            ReviewedLine(
              Reviewed(BrainMaker.openrouter, ReviewStatus.unchanged),
            ),
            ReviewedLine(Reviewed(BrainMaker.openrouter, ReviewStatus.skipped)),
            ReviewedLine(Reviewed(BrainMaker.test, ReviewStatus.revised)),
          ],
        ),
        locale: locale,
      );
      expect(tester.takeException(), isNull);
      final t = words(tester);
      for (final status in ReviewStatus.values) {
        expect(
          reviewedWords(t, Reviewed(BrainMaker.openrouter, status)),
          isNotNull,
        );
        expect(
          find.text(reviewedWords(t, Reviewed(BrainMaker.openrouter, status))!),
          findsOneWidget,
        );
      }
      expect(
        reviewedWords(t, const Reviewed(BrainMaker.test, ReviewStatus.revised)),
        isNull,
      );
      expect(find.byType(Icon), findsNWidgets(3));
    });
  }

  // Owner, U13: the sentence for a one-message choice names who reads it.
  testWidgets('a one-message choice is described', (tester) async {
    await show(tester, const SizedBox());
    final t = words(tester);
    final review = _states['off']!;
    expect(
      reviewChoiceWords(
        t,
        const ReviewOnce('3'),
        review: review,
        primary: BrainMaker.chatgpt,
      ),
      t.reviewChoiceOnce('OpenRouter'),
    );
    expect(
      reviewChoiceWords(
        t,
        const ReviewSingle(),
        review: review,
        primary: BrainMaker.chatgpt,
      ),
      t.reviewChoiceSingle('ChatGPT'),
    );
    expect(
      reviewChoiceWords(
        t,
        const ReviewSingle(),
        review: review,
        primary: BrainMaker.test,
      ),
      isNull,
    );
  });
}
