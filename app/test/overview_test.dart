import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/channel.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/library.dart';
import 'package:sandy/overview.dart';
import 'package:sandy/result.dart';
import 'package:sandy/theme.dart';

GoalView goal(
  String id,
  Standing standing, {
  bool unread = false,
  bool urgent = false,
}) => GoalView(
  id: id,
  name: 'Goal $id',
  standing: standing,
  detail: 'State of $id',
  unread: unread,
  urgent: urgent,
);

ResultView file(
  String id, {
  int version = 1,
  ResultState state = ResultState.checked,
  List<Change> changes = const [],
}) => ResultView(
  id: id,
  version: version,
  title: 'File $id',
  state: state,
  items: 3,
  changes: changes,
);

void main() {
  Future<void> show(
    WidgetTester tester,
    Widget child, {
    String language = 'en',
    Size size = const Size(1000, 900),
    double textScale = 1,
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
        builder: (context, app) => MediaQuery(
          data: MediaQuery.of(context)
              .copyWith(textScaler: TextScaler.linear(textScale)),
          child: app!,
        ),
        home: Scaffold(
          body: SingleChildScrollView(
            padding: const EdgeInsets.all(16),
            child: child,
          ),
        ),
      ),
    );
    await tester.pump();
  }

  Finder key(String name) => find.byKey(Key(name));
  Future<void> tap(WidgetTester tester, String name) async {
    await tester.ensureVisible(key(name));
    await tester.tap(key(name));
    await tester.pumpAndSettle();
  }

  test('urgent comes first, then what is new, then the given order', () {
    final goals = [
      goal('a', Standing.ready),
      goal('b', Standing.ready, unread: true),
      goal('c', Standing.ready, urgent: true),
      goal('d', Standing.ready),
      goal('e', Standing.ready, unread: true, urgent: true),
    ];
    expect([for (final g in inOrder(goals)) g.id], ['c', 'e', 'b', 'a', 'd']);
  });

  testWidgets('one list says what to do first and opens it', (tester) async {
    final opened = <String>[];
    await show(
      tester,
      Recap(
        goals: [
          goal('run', Standing.underWay),
          for (var i = 0; i < 4; i++) goal('r$i', Standing.ready),
          goal('ask', Standing.needsYou),
        ],
        onOpen: (g) => opened.add(g.id),
      ),
    );
    double top(String name) => tester.getTopLeft(find.text('Goal $name')).dy;
    expect(top('ask') < top('r0'), isTrue);
    expect(find.text('Answer'), findsOneWidget);
    expect(find.text('Open file'), findsNWidgets(3));
    expect(find.text('Goal run'), findsNothing);
    await tap(tester, 'recap-all');
    expect(top('r3') < top('run'), isTrue);
    // Nothing to press while it runs.
    expect(key('goal-run'), findsNothing);
    await tap(tester, 'goal-ask');
    expect(opened, ['ask']);
  });

  testWidgets('nothing to tell means nothing on the screen', (tester) async {
    await show(tester, Recap(goals: const [], onOpen: (_) {}));
    expect(find.byType(Text), findsNothing);
    // Nor does anybody meet topics before making one.
    expect(Places.needed(topics: false, files: false), isFalse);
    await show(
      tester,
      Places(
        topics: const [],
        here: const TopicPlace('general'),
        onGo: (_) {},
        onNewTopic: () {},
      ),
    );
    expect(find.byType(Text), findsNWidgets(2));
    expect(find.text('Chat'), findsOneWidget);
    expect(find.text('My files'), findsOneWidget);
  });

  testWidgets('an update offers itself and leaves the focus alone', (
    tester,
  ) async {
    final focus = FocusNode();
    addTearDown(focus.dispose);
    Widget page({GoalView? news}) => Column(
      children: [
        if (news != null)
          UpdateLine(goal: news, onOpen: () {}, onDismiss: () {}),
        TextField(key: const Key('field'), focusNode: focus),
      ],
    );
    await show(tester, page());
    await tester.enterText(key('field'), 'half a sentence');
    await show(tester, page(news: goal('x', Standing.ready)));
    expect(focus.hasFocus, isTrue);
    expect(find.text('half a sentence'), findsOneWidget);
    expect(key('update-open'), findsOneWidget);
  });

  testWidgets('the shelf filters by topic and forgets a topic that is gone', (
    tester,
  ) async {
    LibraryItem item(String id, String topic) => LibraryItem(
      result: file(id),
      when: 'today',
      topicId: topic,
      topic: 'Topic $topic',
    );
    final opened = <String>[];
    Widget shelf(List<LibraryItem> items) =>
        LibraryView(items: items, onOpen: (i) => opened.add(i.result.id));
    await show(tester, shelf([item('1', 'home'), item('2', 'shop')]));
    await tap(tester, 'topic-shop');
    expect(key('sheet-1'), findsNothing);
    await tap(tester, 'sheet-2');
    expect(opened, ['2']);
    // Access to the shop topic ends.
    await show(tester, shelf([item('1', 'home'), item('3', 'work')]));
    expect(key('sheet-1'), findsOneWidget);
    expect(key('sheet-3'), findsOneWidget);
    expect(key('topic-shop'), findsNothing);
    await show(tester, shelf([]));
    expect(find.text('No files yet'), findsOneWidget);
  });

  testWidgets('an earlier version opens as itself and cannot be changed', (
    tester,
  ) async {
    final opened = <int>[];
    await show(
      tester,
      ResultHistory(
        versions: [
          file(
            'new',
            version: 2,
            changes: const [Change('Tea', 'Rp5.000', 'Rp6.000')],
          ),
          file('old'),
        ],
        pages: const {},
        onOpen: (v) => opened.add(v.version),
        onSave: (_) {},
        onRevise: () {},
      ),
    );
    expect(key('revise-result'), findsOneWidget);
    await tap(tester, 'version-1');
    expect(key('revise-result'), findsNothing);
    await tap(tester, 'open-result');
    await tap(tester, 'version-2');
    await tap(tester, 'open-result');
    expect(opened, [1, 2]);
  });

  testWidgets('places keep the chat first, pinned topics next', (tester) async {
    final went = <String>[];
    await show(
      tester,
      Places(
        topics: const [
          TopicView(id: 'a', name: 'Book'),
          TopicView(id: 'b', name: 'Shop', pinned: true),
        ],
        here: const TopicPlace('general'),
        waiting: 2,
        onGo: (place) => went.add(switch (place) {
          TopicPlace(:final id) => id,
          LibraryPlace() => 'library',
        }),
        onNewTopic: () => went.add('new'),
      ),
      size: const Size(360, 780),
    );
    double top(String name) => tester.getTopLeft(key(name)).dy;
    expect(top('place-general') < top('place-library'), isTrue);
    expect(top('place-b') < top('place-a'), isTrue);
    expect(find.bySemanticsLabel('Chat, Waiting for you, 2'), findsOneWidget);
    for (final name in ['place-library', 'place-a', 'new-topic']) {
      await tap(tester, name);
    }
    expect(went, ['library', 'a', 'new']);
  });

  testWidgets('everything fits a narrow phone with doubled text', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    for (final language in ['en', 'id']) {
      for (final scale in [1.0, 2.0]) {
        await show(
          tester,
          Column(
            children: [
              Recap(
                key: UniqueKey(),
                goals: [
                  goal('a', Standing.needsYou, urgent: true),
                  for (var i = 0; i < 4; i++)
                    goal('r$i', Standing.ready, unread: i.isEven),
                  goal('u', Standing.underWay),
                ],
                onOpen: (_) {},
              ),
              UpdateLine(
                goal: goal('n', Standing.ready, urgent: true),
                onOpen: () {},
                onDismiss: () {},
              ),
              Places(
                topics: const [
                  TopicView(
                    id: 'long',
                    name: 'A topic with quite a long name in it',
                    unread: true,
                  ),
                ],
                here: const LibraryPlace(),
                onGo: (_) {},
                onNewTopic: () {},
              ),
              LibraryView(
                items: [
                  for (final state in ResultState.values)
                    LibraryItem(
                      result: file(state.name, state: state),
                      when: 'yesterday',
                      topicId: state.name,
                      topic: state.name,
                    ),
                ],
                onOpen: (_) {},
              ),
              ResultHistory(
                versions: [file('v2', version: 2), file('v1')],
                pages: const {},
                onOpen: (_) {},
                onSave: (_) {},
                onRevise: () {},
              ),
            ],
          ),
          language: language,
          size: const Size(320, 640),
          textScale: scale,
        );
        expect(tester.takeException(), isNull, reason: '$language $scale');
        await expectLater(tester, meetsGuideline(labeledTapTargetGuideline));
        await expectLater(tester, meetsGuideline(androidTapTargetGuideline));
      }
    }
    handle.dispose();
  }, variant: const TargetPlatformVariant({TargetPlatform.android}));
}
