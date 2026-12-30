// Owner, 30 December: "misal codex untuk menulis, claude memeriksa".

import 'package:flutter_test/flutter_test.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/ports.dart';

import 'chat_test.dart' hide main;
import 'support.dart';

/// A new project that waits for the person, or with [folder] one of theirs.
Map<String, Object?> project({String name = 'Kas RT', String? folder}) => {
  'projectId': 'prj_1',
  'workId': 'wrk',
  'name': name,
  'state': 'ready',
  'folder': ?folder,
  'files': [
    {'path': 'index.html', 'change': folder == null ? 'added' : 'changed'},
    {'path': 'style.css', 'change': 'added'},
    if (folder != null) {'path': 'lama.js', 'change': 'removed'},
  ],
  'changed': folder == null ? 2 : 3,
  'doneBy': [
    {'role': 'write', 'by': 'chatgpt'},
    {'role': 'check', 'by': 'claude'},
  ],
  'door': 'closed',
};

const divided = [
  {
    'role': 'write',
    'order': ['chatgpt', 'claude'],
  },
  {
    'role': 'check',
    'order': ['claude', 'chatgpt'],
  },
  {
    'role': 'test',
    'order': ['chatgpt', 'claude'],
  },
  {
    'role': 'pictures',
    'order': ['chatgpt', 'claude'],
  },
];

void main() {
  Future<FakeHost> open(
    WidgetTester tester,
    Map<String, Object?> project, {
    String? folder,
  }) async {
    final host = FakeHost()
      ..brain = {
        ...ready,
        'assistants': <Object?>[],
        'chosen': ['chatgpt', 'claude'],
        'roles': divided,
      }
      ..projects = [project];
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['en-US'],
      host: host,
      ports: Ports(folder: () async => folder),
    );
    host.show(
      turns: [
        turn(
          'm1',
          'Buatkan catatan kas RT',
          work: work('finished'),
          reply: answer(
            'Sudah jadi.',
            did: [
              {'kind': 'run', 'times': 2, 'files': <Object?>[], 'others': true},
            ],
          ),
        ),
      ],
    );
    await tester.pumpAndSettle();
    // It would say that nothing was sent to anybody else.
    expect(byKey('did'), findsNothing);
    return host;
  }

  Future<void> press(WidgetTester tester, String key) async {
    await tester.ensureVisible(byKey(key));
    await tester.pumpAndSettle();
    await tester.tap(byKey(key));
    await tester.pumpAndSettle();
  }

  Iterable<(Object?, Object?)> asked(FakeHost host) => [
    for (final one in host.asked)
      if (one['operation'] == 'ControlProject') (one['control'], one['folder']),
  ];

  testWidgets('a new project is saved where the person says', (tester) async {
    final host = await open(tester, project(), folder: '/Users/me/Documents');
    expect(find.text('Made by ChatGPT · Checked by Claude'), findsOneWidget);
    await press(tester, 'project-open-prj_1');
    await press(tester, 'project-accept-prj_1');
    expect(asked(host), [('open', null), ('accept', '/Users/me/Documents')]);
    expect(find.text('Saved in /Users/me/Documents/Kas RT'), findsOneWidget);
  });

  // Misuse: the window that asks for a folder is closed.
  testWidgets('without a place nothing is saved', (tester) async {
    final host = await open(tester, project());
    await press(tester, 'project-accept-prj_1');
    expect(asked(host), isEmpty);
    expect(byKey('project-accept-prj_1'), findsOneWidget);
  });

  // Misuse: it is thrown away by a press that was not meant.
  testWidgets('throwing it away is asked once more', (tester) async {
    final host = await open(tester, project(folder: '/Users/me/Situs'));
    await press(tester, 'project-cancel-prj_1');
    await tester.tap(find.text('Keep'));
    await tester.pumpAndSettle();
    expect(asked(host), isEmpty);
    await press(tester, 'project-cancel-prj_1');
    await press(tester, 'project-drop');
    expect(asked(host), [('cancel', null)]);
    expect(find.text('Discarded'), findsOneWidget);
  });

  testWidgets('the person says who does what', (tester) async {
    final host = await open(tester, project());
    await press(tester, 'brain');
    await press(tester, 'roles-open');
    await press(tester, 'role-write-claude');
    final sent = host.asked.lastWhere((one) => one['roles'] != null);
    expect(sent['control'], 'roles');
    expect((sent['roles']! as List).first, {
      'role': 'write',
      'order': ['claude', 'chatgpt'],
    });
    expect(find.text('1  Claude'), findsNWidgets(2));
  });

  // Use, 30 December: the real check of a new app took minutes, in which the
  // person could only wait.
  testWidgets('it can be looked at while another AI checks it', (tester) async {
    final host = await open(tester, project());
    expect(byKey('project-accept-prj_1'), findsOneWidget);
    host.show(
      turns: [
        turn(
          'm1',
          'Buatkan catatan kas RT',
          work: work(
            'running',
            doing: {'kind': 'run', 'role': 'check', 'by': 'claude'},
          ),
        ),
      ],
    );
    await tester.pump(const Duration(seconds: 1));
    expect(byKey('project-open-prj_1'), findsOneWidget);
    expect(byKey('project-accept-prj_1'), findsNothing);
    expect(byKey('project-cancel-prj_1'), findsNothing);
  });
}
