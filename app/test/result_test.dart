import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/result.dart';
import 'package:sandy/theme.dart';

const passed = CheckState.passed;
const _checks = [
  Check('source_unchanged', passed),
  Check('instruction_grounded', passed),
  Check('amounts', passed, expected: 'Rp48.000', found: 'Rp48.000'),
  Check('names', passed),
  Check('row_count', passed, expected: '3', found: '3'),
  Check('unchanged_rows', passed, expected: 'Rp30.000', found: 'Rp30.000'),
  Check('page_count', passed, expected: '1', found: '1'),
];

ResultView result({
  ResultState state = ResultState.checked,
  List<Check> checks = _checks,
  List<Change> changes = const [
    Change(
      'Banana bread',
      'Rp45.000',
      'Rp48.000',
      at: Rect.fromLTRB(.78, .14, .9, .16),
    ),
  ],
}) => ResultView(
  id: 'r1',
  version: 2,
  title: 'Bakery Menu',
  state: state,
  source: 'prices.csv',
  items: 3,
  changes: changes,
  checks: checks,
);

void main() {
  Future<void> show(
    WidgetTester tester,
    ResultView view, {
    String language = 'en',
    Size size = const Size(1280, 800),
    double textScale = 1,
    bool arriving = false,
    bool still = false,
    VoidCallback? onOpen,
  }) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      MaterialApp(
        theme: sandyTheme(Brightness.light),
        locale: Locale(language),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: MediaQuery(
          data: MediaQueryData(
            size: size,
            textScaler: TextScaler.linear(textScale),
            disableAnimations: still,
          ),
          child: Scaffold(
            body: SingleChildScrollView(
              padding: const EdgeInsets.all(16),
              child: ResultSheet(
                result: view,
                arriving: arriving,
                onOpen: onOpen ?? () {},
                onSave: () {},
                onRevise: () {},
                onRedo: () {},
                onOlder: () {},
              ),
            ),
          ),
        ),
      ),
    );
    await tester.pump();
  }

  test('a line of the docket is only as good as its weakest check', () {
    CheckState line(CheckState state, Finding finding) =>
        docketLines([..._checks, Check('row_order', state)])
            .firstWhere((l) => l.finding == finding)
            .state;
    expect(line(passed, Finding.complete), passed);
    expect(line(CheckState.notRun, Finding.complete), CheckState.notRun);
    expect(line(CheckState.failed, Finding.complete), CheckState.failed);
    expect(line(CheckState.failed, Finding.others), passed);
  });

  test('a check this app does not know is still shown', () {
    final lines = docketLines(const [Check('watermark', CheckState.failed)]);
    expect(lines.single.finding, Finding.more);
    expect(lines.single.state, CheckState.failed);
  });

  // Use: a person opens what was checked on a new list of spending.
  testWidgets('the details of a new list name its total and nothing empty', (
    tester,
  ) async {
    await show(
      tester,
      result(
        changes: const [],
        checks: const [
          Check('amounts', passed, expected: 'Rp450.000', found: 'Rp450.000'),
          Check(
            'unchanged_rows',
            passed,
            expected: 'Rp450.000',
            found: 'Rp450.000',
          ),
          Check('row_count', passed, expected: '6', found: '6'),
          Check('total', passed, expected: 'Rp925.000', found: 'Rp925.000'),
        ],
      ),
    );
    await tester.tap(find.byKey(const Key('docket-details')));
    await tester.pumpAndSettle();
    expect(find.text('6 of 6'), findsOneWidget);
    expect(find.text('The total adds up'), findsOneWidget);
    expect(find.text('Other checks'), findsNothing);
    expect(find.text('Other prices stayed the same'), findsNothing);
    expect(find.textContaining('Rp450.000 of'), findsNothing);
  });

  testWidgets('says the answer first and the details on request', (
    tester,
  ) async {
    await show(tester, result());
    const always = [
      'Done. Banana bread is now Rp48.000, was Rp45.000',
      'Every other number still matches prices.csv',
    ];
    const details = [
      'Changed as you asked',
      'Other prices stayed the same',
      '3 of 3',
      'Version 2, made from prices.csv',
      'Save',
    ];
    for (final text in always) {
      expect(find.text(text), findsOneWidget, reason: text);
    }
    for (final text in details) {
      expect(find.text(text), findsNothing, reason: text);
    }
    await tester.tap(find.byKey(const Key('docket-details')));
    await tester.pump();
    for (final text in [...always, ...details]) {
      expect(find.text(text), findsOneWidget, reason: text);
    }
  });

  testWidgets('a list with a total leads with the total', (tester) async {
    await show(
      tester,
      const ResultView(
        id: 'r2',
        version: 1,
        title: 'December expenses',
        state: ResultState.checked,
        checks: _checks,
        answer: (label: 'Total', value: 'Rp2.320.000'),
      ),
    );
    expect(find.text('Done. Total Rp2.320.000'), findsOneWidget);
  });

  testWidgets('never offers a changed or outdated file as the checked one', (
    tester,
  ) async {
    for (final (state, offer) in [
      (ResultState.changedOutside, 'Open the checked version'),
      (ResultState.outdated, 'Make it again'),
    ]) {
      var opened = 0;
      await show(tester, result(state: state), onOpen: () => opened++);
      expect(find.text('Open file'), findsNothing);
      expect(find.text('Save'), findsNothing);
      expect(find.text(offer), findsOneWidget);
      await tester.tapAt(
        tester.getTopLeft(find.byType(ResultSheet)) + const Offset(80, 60),
      );
      expect(opened, 0, reason: 'the page itself opens nothing either');
    }
  });

  testWidgets('an earlier version opens as itself and cannot be changed', (
    tester,
  ) async {
    final opened = <int>[];
    Finder key(String name) => find.byKey(Key(name));
    Future<void> tap(String name) async {
      await tester.ensureVisible(key(name));
      await tester.tap(key(name));
      await tester.pumpAndSettle();
    }

    await tester.pumpWidget(
      MaterialApp(
        theme: sandyTheme(Brightness.light),
        localizationsDelegates: AppLocalizations.localizationsDelegates,
        supportedLocales: AppLocalizations.supportedLocales,
        home: Scaffold(
          body: SingleChildScrollView(
            child: ResultHistory(
              versions: const [
                ResultView(
                  id: 'new',
                  version: 2,
                  title: 'Menu',
                  state: ResultState.checked,
                ),
                ResultView(
                  id: 'old',
                  version: 1,
                  title: 'Menu',
                  state: ResultState.checked,
                ),
              ],
              pages: const {},
              onOpen: (v) => opened.add(v.version),
              onSave: (_) {},
              onRevise: () {},
            ),
          ),
        ),
      ),
    );
    expect(key('revise-result'), findsOneWidget);
    await tap('version-1');
    expect(key('revise-result'), findsNothing);
    await tap('open-result');
    await tap('version-2');
    await tap('open-result');
    expect(opened, [1, 2]);
  });

  testWidgets('a check that could not run is named in words', (tester) async {
    await show(
      tester,
      result(
        state: ResultState.incomplete,
        checks: [
          ..._checks.take(6),
          const Check('page_count', CheckState.notRun),
        ],
      ),
    );
    expect(find.text('Not everything could be checked'), findsOneWidget);
    expect(find.text('not checked'), findsOneWidget);
    expect(find.text('Open file'), findsOneWidget);
  });

  testWidgets('a failed check shows both values', (tester) async {
    await show(
      tester,
      result(
        state: ResultState.changedOutside,
        checks: const [
          Check('unchanged_rows', CheckState.failed, expected: '2', found: '1'),
        ],
      ),
    );
    expect(find.text('should be 2, is 1'), findsOneWidget);
  });

  testWidgets('fits a narrow phone with doubled text in both languages', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    for (final language in ['en', 'id']) {
      for (final state in ResultState.values) {
        await show(
          tester,
          result(
            state: state,
            changes: const [
              Change('Brownies panggang kacang mede', 'Rp9.000', 'Rp1.250.000'),
            ],
          ),
          language: language,
          size: const Size(320, 640),
          textScale: 2,
        );
        expect(tester.takeException(), isNull, reason: '$language $state');
        await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
      }
    }
    handle.dispose();
  });

  testWidgets('is laid down once, or simply there with less motion', (
    tester,
  ) async {
    Finder faded() => find.descendant(
      of: find.byType(ResultSheet),
      matching: find.byWidgetPredicate((w) => w is Opacity && w.opacity < 1),
    );
    await show(tester, result(), arriving: true);
    expect(faded(), findsOneWidget);
    await tester.pumpAndSettle();
    expect(faded(), findsNothing);
    await tester.pumpWidget(const SizedBox());
    await show(tester, result(), arriving: true, still: true);
    expect(faded(), findsNothing);
  });
}
