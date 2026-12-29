import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';

import 'chat_test.dart' hide main;

const _claude = {'assistant': 'claude', 'state': 'ready', 'cost': 'plan'};

Skill _skill(
  String name, {
  bool kept = false,
  bool tooBig = false,
  int? holds,
  bool connects = false,
  List<String> services = const [],
}) => (
  name: name,
  about: 'What $name is for.',
  kept: kept,
  tooBig: tooBig,
  holds: holds,
  connects: connects,
  services: services,
);

Future<void> _wait(WidgetTester tester) async {
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 300));
  }
}

Future<void> _press(WidgetTester tester, String key) async {
  await tester.ensureVisible(byKey(key));
  await tester.pump(const Duration(milliseconds: 300));
  await tester.tap(byKey(key));
  await _wait(tester);
}

/// The AI was chosen, and the page for its memory is open.
Future<FakeHost> _chosen(WidgetTester tester, List<Skill>? skills) async {
  final (host, _) = await start(tester, brain: ready);
  host
    ..memory = []
    ..skills = skills
    ..programs = [_claude]
    ..show(
      brain: {
        'state': 'missing',
        'ways': offeredWays,
        'guestOffer': 'kilo-free-text-v1:${'0123456789abcdef' * 2}',
        'assistants': <Object?>[],
      },
    );
  await _wait(tester);
  await _press(tester, 'guest-agree');
  expect(byKey('memory'), findsOneWidget);
  expect(byKey('skills'), findsNothing);
  return host;
}

List<Object?> _kept(FakeHost host) => [
  for (final request in host.asked)
    if (request['operation'] == 'ControlSkills' && request['keep'] != null)
      request['keep'],
];

bool? _ticked(WidgetTester tester, String name) {
  final box = find.descendant(
    of: byKey('skill-$name'),
    matching: find.byType(Checkbox),
  );
  return tester.widget<Checkbox>(box).value;
}

void main() {
  // Owner, 28 December: "lanjut impor skill, taruh di onboarding setelah impor
  // memory".
  testWidgets('the skills come after the memory, all of them chosen', (
    tester,
  ) async {
    final host = await _chosen(tester, [
      _skill('laporan'),
      _skill('pustaka', tooBig: true),
      _skill('surat'),
    ]);
    await _press(tester, 'memory-done');
    expect(byKey('skills'), findsOneWidget);
    expect(
      [
        for (final name in ['laporan', 'pustaka', 'surat'])
          _ticked(tester, name),
      ],
      [true, false, true],
    );
    expect(find.text('Bring 2 skills'), findsOneWidget);
    await _press(tester, 'skill-surat');
    expect(find.text('Bring 1 skill'), findsOneWidget);
    expect(_kept(host), isEmpty);
    await _press(tester, 'skill-keep');
    expect(_kept(host), [
      ['laporan'],
    ]);
    expect(byKey('skills'), findsNothing);
    expect(byKey('composer'), findsOneWidget);
    // Later one can be taken away again.
    await _press(tester, 'brain');
    await _press(tester, 'skills-open');
    expect(_ticked(tester, 'laporan'), isTrue);
    expect(byKey('skill-keep'), findsNothing);
    await _press(tester, 'skill-laporan');
    await _press(tester, 'skill-keep');
    expect(_kept(host).last, isEmpty);
    expect(byKey('skills'), findsNothing);
  });

  // Owner, 28 December: "lanjut impor plugin, taruh di onboarding disatukan dengan
  // skill import".
  testWidgets('plugins come on the same page, by one press', (tester) async {
    final host = await _chosen(tester, [
      _skill('basis-data', holds: 0, connects: true),
      _skill('hukum', holds: 9, connects: true),
      _skill('surat', holds: 1, connects: true, services: ['notion']),
      _skill('laporan'),
      _skill('surat'),
    ]);
    await _press(tester, 'memory-done');
    // Both kinds can be seen, and neither is a long list yet.
    expect(find.text('basis-data, hukum, surat'), findsOneWidget);
    expect(find.text('laporan, surat'), findsOneWidget);
    expect(byKey('plugin-hukum'), findsNothing);
    expect(find.text('Bring 2 plugins, 2 skills'), findsOneWidget);
    await _press(tester, 'plugin-open');
    expect(find.text('9 skills, no connection'), findsOneWidget);
    expect(find.text('Not supported yet'), findsOneWidget);
    expect(find.text('1 skill, Notion'), findsOneWidget);
    await _press(tester, 'plugin-basis-data');
    expect(find.text('Bring 2 plugins, 2 skills'), findsOneWidget);
    // A skill of the same name is another one.
    await _press(tester, 'plugin-surat');
    await _press(tester, 'skill-all');
    await _press(tester, 'skill-open');
    await _press(tester, 'skill-surat');
    expect(find.text('Bring 1 plugin, 1 skill'), findsOneWidget);
    await _press(tester, 'skill-keep');
    final asked = host.asked.lastWhere((one) => one['keep'] != null);
    expect(
      [asked['keepPlugins'], asked['keep']],
      [
        ['hukum'],
        ['surat'],
      ],
    );
    expect(byKey('composer'), findsOneWidget);
  });

  // Owner: it can be skipped, and a computer without any is not asked about them.
  testWidgets('it can be skipped, and is not asked for in vain', (
    tester,
  ) async {
    final host = await _chosen(tester, [_skill('laporan')]);
    await _press(tester, 'memory-done');
    await _press(tester, 'skill-skip');
    expect(byKey('composer'), findsOneWidget);
    expect(_kept(host), isEmpty);
  });
  for (final skills in [<Skill>[], null]) {
    testWidgets(
      '${skills == null ? 'an older program' : 'a computer without skills'} goes on to the chat',
      (tester) async {
        await _chosen(tester, skills);
        await _press(tester, 'memory-done');
        expect(byKey('skills'), findsNothing);
        expect(byKey('composer'), findsOneWidget);
        await _press(tester, 'brain');
        expect(
          byKey('skills-open'),
          skills == null ? findsNothing : findsOneWidget,
        );
      },
    );
  }

  // Fault: one was removed or closed to Sandy since it was found.
  testWidgets('one that did not come is named', (tester) async {
    final host = await _chosen(tester, [_skill('laporan'), _skill('surat')]);
    host.unreadable = 'surat';
    await _press(tester, 'memory-done');
    await _press(tester, 'skill-keep');
    expect(find.text('Not brought: surat. Try again.'), findsOneWidget);
    expect(byKey('skills'), findsOneWidget);
  });
}
