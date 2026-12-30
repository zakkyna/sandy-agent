import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/computer.dart';
import 'package:sandy/chat.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/markdown.dart';
import 'package:sandy/theme.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/result.dart';
import 'package:sandy/sheets.dart';

import 'support.dart';

const _protocol = {'major': 1, 'minor': 0};
const ready = {'state': 'ready', 'with': 'chatgpt'};
// A synthetic host that explicitly offers both connections.
const offeredWays = {
  'chatgpt': <String, Object?>{},
  'openrouter': <String, Object?>{},
};
const missing = {'state': 'missing', 'ways': offeredWays};

/// A program that speaks the JSON of the contract.
class FakeHost implements HostClient {
  final news = StreamController<HostReply>.broadcast();
  final asked = <Map<String, Object?>>[];
  Completer<HostReply> receipt = Completer();
  Map<String, Object?> brain = ready;

  /// The AI programs on the computer. Null as for a phone, which is refused.
  List<Object?>? programs;

  /// Whether a window can be opened to install a program or to sign in to it.
  bool opensWindow = true;

  /// Null from a program that cannot search.
  Map<String, Object?>? search;
  List<Object?> schedules = [];
  List<Object?> turns = const [];

  /// Another one after a restore.
  String authority = '1';
  int _revision = 0;
  List<Object?> ways = [];

  /// What AI programs worked on, and why nothing comes of a press.
  List<Map<String, Object?>> projects = [];
  String? projectProblem;

  /// Null from a program that cannot remember.
  List<Object?>? memory;

  /// The programs that are asked what they kept, or were in vain.
  List<Object?> recalls = const [];

  /// What is on this computer. Null from a program that cannot bring them.
  List<Skill>? skills;

  /// The services of the plugins. Null from a program that has none, or where
  /// they cannot be signed in at.
  List<Map<String, Object?>>? services;

  /// One that cannot be read when it is to be brought.
  String? unreadable;

  /// The answer to a sign-in.
  Completer<HostReply>? delayedSignIn;
  Map<String, Object?> signIn = {
    'state': 'signing_in',
    'address': 'https://auth.openai.com/api/accounts/authorize?state=example',
  };

  @override
  Stream<HostReply> get updates => news.stream;

  HostReply _chat() => decodeReply({
    'protocol': _protocol,
    'status': 'ok',
    'chat': {
      'channelId': 'general',
      'revision': '$_revision',
      'authorityGeneration': authority,
      'brain': brain,
      'search': ?search,
      'schedules': schedules,
      'turns': turns,
      'ways': ways,
      'projects': projects,
      'memory': ?memory,
      'recalls': recalls,
      'skills': ?skills?.where((one) => one.kept).length,
    },
  });

  void show({List<Object?>? turns, Map<String, Object?>? brain}) {
    this.turns = turns ?? this.turns;
    this.brain = brain ?? this.brain;
    _revision++;
    news.add(_chat());
  }

  /// What was pressed. The app looks for programs by itself.
  Iterable<Object?> get controls => [
    for (final r in asked)
      if (r['operation'] case 'ControlWork' || 'ControlBrain')
        if (r['control'] != 'look') r['control'],
  ];

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    asked.add(request);
    switch (request['operation']) {
      case 'SubmitMessage':
        return receipt.future;
      case 'GetChat':
        return _chat();
      case 'ControlBrain':
        if (request['control'] == 'sign_in' && delayedSignIn != null) {
          return delayedSignIn!.future;
        }
        if (request['control'] == 'look') {
          if (programs == null) return const RefusedReply('unavailable');
          brain = {...brain, 'assistants': programs};
          return BrainReply((_chat() as ChatReply).brain);
        }
        if (request['control'] case 'open_sign_in' || 'install') {
          return opensWindow
              ? BrainReply((_chat() as ChatReply).brain)
              : const RefusedReply('unavailable');
        }
        if (request['roles'] case final List<Object?> roles) {
          brain = {...brain, 'roles': roles};
          return BrainReply((_chat() as ChatReply).brain);
        }
        if (request['assistants'] case final List<Object?> chosen) {
          brain = {
            'state': chosen.isEmpty ? 'missing' : 'ready',
            'with': 'installed',
            'ways': ?brain['ways'],
            'assistants': programs,
            'chosen': chosen,
          };
          return BrainReply((_chat() as ChatReply).brain);
        }
        final ways = brain['ways'];
        brain = switch (request['control']) {
          'sign_in' => {'ways': ?ways, ...signIn},
          _ => {'state': 'missing', 'ways': ?ways},
        };
        return BrainReply((_chat() as ChatReply).brain);
      case 'ControlProject':
        if (projectProblem == null) {
          for (final one in projects) {
            if (one['projectId'] != request['projectId']) continue;
            if (request['control'] == 'accept') {
              one
                ..['state'] = 'accepted'
                ..['folder'] ??= '${request['folder']}/${one['name']}'
                ..['changed'] = 0
                ..remove('files');
            }
            if (request['control'] == 'cancel') one['state'] = 'cancelled';
          }
        }
        return decodeReply({
          'protocol': _protocol,
          'status': 'ok',
          'projects': projects,
          'problem': ?projectProblem,
        });
      case 'ControlSkills':
        final all = skills;
        if (all == null) return const RefusedReply('unavailable');
        if (request case {
          'keep': final List<Object?> keep,
          'keepPlugins': final List<Object?> plugins,
        }) {
          skills = [
            for (final one in all)
              (
                name: one.name,
                about: one.about,
                kept:
                    one.name != unreadable &&
                    (one.isPlugin ? plugins : keep).contains(one.name),
                tooBig: one.tooBig,
                holds: one.holds,
                connects: one.connects,
                services: one.services,
              ),
          ];
        }
        return SkillsReply(skills!);
      case 'ControlServices':
        final all = services;
        if (all == null) return const RefusedReply('unavailable');
        for (final one in all) {
          if (one['address'] != request['address']) continue;
          one
            ..remove('problem')
            ..['state'] = request['control'] == 'connect'
                ? 'signing_in'
                : 'off';
        }
        return decodeReply({
          'protocol': _protocol,
          'status': 'ok',
          'services': all,
        });
      case 'ControlMemory':
        if (request['ask'] != null) {
          recalls = [
            ...recalls,
            {'source': request['source'], 'state': 'working'},
          ];
          return _chat();
        }
        final text = request['text']! as String;
        memory = [
          for (final one in memory!.cast<Map<String, Object?>>())
            if (one['source'] != request['source'] ||
                one['id'] != request['id'])
              one,
          if (text.isNotEmpty)
            {'source': request['source'], 'text': text, 'at': 1},
        ];
        return _chat();
      case 'ReadFile':
        final bytes = request['page'] != null
            ? onePixel
            : Uint8List.fromList(utf8.encode('name,amount\n'));
        final offset = request['offset']! as int;
        return ArtifactReply(
          Uint8List.sublistView(bytes, offset.clamp(0, bytes.length)),
        );
      default:
        return const RefusedReply('unavailable');
    }
  }
}

/// A program that draws something else when it is first asked for a picture.
class _BusyOnce extends FakeHost {
  bool _busy = true;

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    if (request['operation'] == 'ReadFile' && _busy) {
      _busy = false;
      return const RefusedReply('expired');
    }
    return super.exchange(request);
  }
}

/// A picture of one white dot.
final onePixel = base64.decode(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8/58BAwAI'
  '/AL+hc2rNAAAAABJRU5ErkJggg==',
);

Map<String, Object?> turn(
  String id,
  String words, {
  Map<String, Object?>? work,
  Map<String, Object?>? reply,
}) => {
  'messageId': id,
  'parts': [
    {'kind': 'text', 'text': words, 'marks': <Object?>[]},
  ],
  'work': ?work,
  'reply': ?reply,
};

Map<String, Object?> work(
  String state, {
  Map<String, Object?>? doing,
  Map<String, Object?>? trouble,
  int? since,
}) => {
  'workId': 'wrk',
  'state': state,
  'revision': '1',
  'doing': ?doing,
  'since': ?since,
  'trouble': ?trouble,
};

Map<String, Object?> answer(
  String words, {
  List<Object?> files = const [],
  List<Object?> did = const [],
}) => {'text': words, 'files': files, 'did': did};

Map<String, Object?> file(
  String name,
  String type, {
  int version = 1,
  int? pages,
  String? folder,
}) => {
  'fileId': 'file_${folder == null ? '' : '$folder/'}$name',
  'folder': ?folder,
  'name': name,
  'version': version,
  'mediaType': type,
  'size': 14041,
  'pages': ?pages,
};

Finder byKey(String key) => find.byKey(Key(key));

/// What the app opened in the person's browser and on their computer.
class Opened {
  final pages = <Uri>[];
  final files = <(String, bool)>[];

  /// What was put on the computer each time: the folder for the answer, and
  /// each file with the folder it lies in.
  final sets = <(String, List<String>)>[];

  Ports get ports => Ports(
    browse: (address) async => pages.add(address),
    open: (set, copies, {pick, reveal = false, share}) async {
      sets.add((
        set,
        [
          for (final c in copies)
            c.folder.isEmpty ? c.name : '${c.folder}/${c.name}',
        ],
      ));
      files.add((pick == null ? '*' : copies[pick].name, reveal));
    },
  );
}

Future<(FakeHost, Opened)> start(
  WidgetTester tester, {
  String language = 'en-US',
  Map<String, Object?> brain = ready,
  List<Object?> turns = const [],
  Size size = const Size(1000, 1400),
}) async {
  final host = FakeHost()
    ..brain = brain
    ..turns = turns;
  final opened = Opened();
  await pumpApp(
    tester,
    DraftStore(tempDir()),
    languages: [language],
    host: host,
    ports: opened.ports,
    size: size,
  );
  host.show();
  // Not until all is still: a line that shows work never is.
  await tester.pump();
  await tester.pump(const Duration(seconds: 1));
  return (host, opened);
}

/// Chooses a way to connect, reads on and opens the browser.
Future<void> open(WidgetTester tester, String way) async {
  for (final key in [way, 'open-browser']) {
    await tester.ensureVisible(byKey(key));
    await tester.pumpAndSettle();
    await tester.tap(byKey(key));
    await tester.pumpAndSettle();
  }
}

Future<void> say(WidgetTester tester, String words) async {
  await tester.enterText(byKey('composer'), words);
  await tester.pump();
  await tester.tap(byKey('send'));
  await tester.pump();
}

/// Puts one file that lies in no folder on the computer.
Future<void> Function(String, Uint8List, {bool reveal}) opener(
  Directory folder, {
  required Future<void> Function(List<String>) run,
}) {
  final open = opensIn(folder, run: run);
  return (name, bytes, {reveal = false}) => open(
    'a',
    [(folder: '', name: name, bytes: bytes)],
    pick: 0,
    reveal: reveal,
  );
}

void main() {
  // Use: a drawing is handed over while Sandy draws a page for another request.
  test('a picture that had to wait is asked for again', () async {
    final host = _BusyOnce()
      ..turns = [
        turn(
          'm1',
          'Draw it',
          work: work('finished'),
          reply: answer(
            'Here.',
            files: [file('chart.svg', 'image/svg+xml', pages: 1)],
          ),
        ),
      ];
    final chat = Chat(host);
    final reply = await host.exchange({'operation': 'GetChat'}) as ChatReply;
    chat.take(reply);
    await pumpEventQueue();
    expect(chat.pictures, isEmpty);
    chat.take(reply);
    await pumpEventQueue();
    expect(chat.pictures.values.single, isA<MemoryImage>());
  });

  // Fault: a restored file can have an ID that was already pictured.
  test('restored pictures are requested again', () async {
    final host = FakeHost()
      ..turns = [
        turn(
          'm1',
          'Draw it',
          work: work('finished'),
          reply: answer(
            'Here.',
            files: [file('chart.svg', 'image/svg+xml', pages: 1)],
          ),
        ),
      ];
    final chat = Chat(host);
    addTearDown(chat.dispose);
    final reply = await host.exchange({'operation': 'GetChat'}) as ChatReply;
    chat.take(reply);
    await pumpEventQueue();
    expect(chat.pictures, isNotEmpty);
    chat.restored();
    expect(chat.pictures, isEmpty);
    chat.take(reply);
    await pumpEventQueue();
    expect(host.asked.where((r) => r['operation'] == 'ReadFile'), hasLength(2));
    expect(chat.pictures, isNotEmpty);
  });

  // Use: the first start. The box, and the one step to connect, are in view on
  // a laptop and on a phone, and nothing is opened or asked for by itself.
  testWidgets('the first screen shows the box and two short ways', (
    tester,
  ) async {
    for (final size in const [Size(1280, 800), Size(390, 844)]) {
      for (final (language, free, plan) in [
        ('en-US', 'Start free', 'Use my ChatGPT plan'),
        ('id-ID', 'Mulai gratis', 'Pakai paket ChatGPT saya'),
      ]) {
        final (host, opened) = await start(
          tester,
          language: language,
          brain: missing,
          size: size,
        );
        final why = '$language $size';
        expect(find.text(free), findsOneWidget, reason: why);
        expect(find.text(plan), findsOneWidget, reason: why);
        expect(
          tester.getBottomLeft(byKey('composer')).dy,
          lessThanOrEqualTo(size.height),
          reason: why,
        );
        expect(
          tester.getBottomLeft(byKey('sign-in')).dy,
          lessThan(tester.getTopLeft(byKey('composer')).dy),
          reason: why,
        );
        expect(find.textContaining('OpenAI'), findsNothing, reason: why);
        expect(opened.pages, isEmpty);
        expect(host.controls, isEmpty);
      }
    }
  });

  // Owner: before anything is sent the person reads who reads it, whether it
  // is kept, what it costs and what they need, as the program says it.
  testWidgets('each way says its facts before the browser opens', (
    tester,
  ) async {
    final brain = {
      'state': 'missing',
      'ways': {
        'openrouter': {
          'readers': ['Model Co', 'Other Co'],
          'kept': 'unstated',
          'learned': 'no',
          'jobsADay': 7,
        },
        'chatgpt': {
          'readers': ['OpenAI'],
          'kept': 'unstated',
          'learned': 'unstated',
        },
      },
    };
    for (final (language, facts, plan) in [
      (
        'en-US',
        [
          'through OpenRouter to the company that runs it, Model Co or Other Co.',
          'not used to train AI',
          'so leave out anything very private.',
          'No card is needed, so do not enter one.',
          'original files stay unchanged',
          'free account at OpenRouter',
          'For people 18 and older. Enough for about 7 small requests a day.',
        ],
        [
          'sent to OpenAI to be read',
          'do not clearly say whether it is kept',
          'rule out extra charges',
          'original files stay unchanged',
          'Plus or Pro',
        ],
      ),
      (
        'id-ID',
        [
          'lewat OpenRouter ke perusahaan yang menjalankannya, Model Co atau Other Co.',
          'tidak dipakai untuk melatih AI',
          'jadi jangan sertakan hal yang sangat pribadi.',
          'Kartu tidak diperlukan, jadi jangan diisi.',
          'File asli Anda tetap utuh',
          'akun gratis di OpenRouter',
          '18 tahun ke atas. Cukup untuk sekitar 7 permintaan kecil sehari.',
        ],
        [
          'dikirim ke OpenAI untuk dibaca',
          'tidak menyebutkan dengan jelas apakah itu disimpan',
          'tidak ada biaya tambahan',
          'File asli Anda tetap utuh',
          'Plus atau Pro',
        ],
      ),
    ]) {
      final (host, opened) = await start(
        tester,
        language: language,
        brain: brain,
      );
      for (final (way, expected, rules) in [
        ('start-free', facts, 'https://openrouter.ai/privacy'),
        ('sign-in', plan, 'https://openai.com/policies/privacy-policy/'),
      ]) {
        await tester.tap(byKey(way));
        await tester.pumpAndSettle();
        for (final words in expected) {
          expect(find.textContaining(words), findsOneWidget, reason: words);
        }
        expect(byKey('open-browser'), findsOneWidget);
        await tester.tap(byKey('rules'));
        expect(opened.pages.removeLast(), Uri.parse(rules));
        await tester.tap(byKey('back'));
        await tester.pumpAndSettle();
      }
      expect(host.controls, isEmpty);
      expect(opened.pages, isEmpty);
    }
  });

  // Owner: before connecting, the person reads how long it is kept and that the
  // free AI does not see pictures, in words the program's list gives.
  testWidgets('the days kept and the pictures not seen are said', (
    tester,
  ) async {
    Map<String, Object?> told(Map<String, Object?> facts) => {
      'state': 'missing',
      'ways': {
        'openrouter': {
          'readers': ['Model Co'],
          'kept': 'unstated',
          'learned': 'no',
          ...facts,
        },
      },
    };
    const blind = {'keptDays': 30, 'seesPictures': false};
    for (final (language, brain, expected, absent) in [
      (
        'en-US',
        told(blind),
        [
          'Kept for at most 30 days',
          'up to 20 scanned pages of a file',
          'the free AI cannot see the pictures',
        ],
        ['not clearly said'],
      ),
      (
        'id-ID',
        told(blind),
        [
          'Disimpan paling lama 30 hari',
          'paling banyak 20 halaman pindaian',
          'AI gratis tidak bisa melihat gambar',
        ],
        ['tidak dijelaskan'],
      ),
      (
        'en-US',
        told({'keptDays': 1, 'seesPictures': true}),
        ['Kept for at most 1 day,'],
        ['cannot see the pictures'],
      ),
      (
        'en-US',
        told({'learned': 'unstated', 'keptDays': 30}),
        ['Kept for at most 30 days', 'whether it is used to train AI'],
        ['whether it is kept', 'cannot see the pictures'],
      ),
    ]) {
      await start(tester, language: language, brain: brain);
      await tester.tap(byKey('start-free'));
      await tester.pumpAndSettle();
      for (final words in expected) {
        expect(find.textContaining(words), findsOneWidget, reason: words);
      }
      for (final words in absent) {
        expect(find.textContaining(words), findsNothing, reason: words);
      }
    }
  });

  // Owner: with everything there is to say before connecting, the button that
  // opens the browser is still in view, on a phone and on a small window.
  testWidgets('the facts leave the button in view', (tester) async {
    // The letters of the app: the test letters are far wider than any of them.
    await tester.runAsync(() async {
      final loader = FontLoader('Atkinson');
      for (final weight in ['Regular', 'Medium', 'SemiBold']) {
        loader.addFont(
          File('assets/fonts/AtkinsonHyperlegibleNext-$weight.ttf')
              .readAsBytes()
              .then(ByteData.sublistView),
        );
      }
      await loader.load();
    });
    for (final size in const [Size(390, 844), Size(800, 600)]) {
      for (final language in ['en-US', 'id-ID']) {
        await start(
          tester,
          language: language,
          size: size,
          brain: {
            'state': 'missing',
            'ways': {
              'openrouter': {
                'readers': ['Decart', 'Google', 'Recursive'],
                'kept': 'unstated',
                'learned': 'no',
                'jobsADay': 7,
                'keptDays': 55,
                'seesPictures': true,
              },
            },
          },
        );
        await tester.tap(byKey('start-free'));
        await tester.pumpAndSettle();
        final why = '$language $size';
        final button = byKey('open-browser');
        expect(
          tester.getRect(button).bottom,
          lessThanOrEqualTo(size.height),
          reason: why,
        );
      }
    }
  });

  // Fault: a program that says nothing about a way. No company is named and
  // nothing is promised.
  testWidgets('without facts nothing is promised', (tester) async {
    await start(tester, brain: missing);
    await tester.tap(byKey('start-free'));
    await tester.pumpAndSettle();
    expect(find.textContaining('the company that runs it'), findsOneWidget);
    expect(
      find.textContaining('do not clearly say whether it is kept'),
      findsOneWidget,
    );
    expect(find.textContaining('requests a day'), findsNothing);
  });

  // Use, U45: a finished answer can be copied or shared; writing cannot.
  testWidgets('answer actions hand on plain words only after completion', (
    tester,
  ) async {
    String? copied, shared;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (call) async {
        if (call.method == 'Clipboard.setData') {
          copied = (call.arguments as Map)['text'] as String?;
        }
        return null;
      },
    );
    addTearDown(
      () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        null,
      ),
    );
    final host = FakeHost()
      ..turns = [
        turn(
          'm1',
          'Show the times',
          work: {...work('running'), 'writing': 'Still writing'},
        ),
      ];
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      size: const Size(1000, 1400),
      ports: Ports(
        share: (at, {text, path}) async {
          shared = text;
        },
      ),
    );
    host.show();
    await tester.pump();
    expect(find.byType(TextActions), findsNothing);
    host.show(
      turns: [
        turn(
          'm1',
          'Show the times',
          work: work('finished'),
          reply: answer(
            '# Times\n\n| Day | Time |\n| --- | --- |\n| **Monday** | 7:30 |',
          ),
        ),
      ],
    );
    await tester.pumpAndSettle();
    await tester.tap(find.text('Copy'));
    await tester.pump();
    expect(copied, 'Times\n\nDay\tTime\nMonday\t7:30');
    await tester.tap(find.text('Share…'));
    expect(shared, copied);
    await tester.pump(const Duration(seconds: 2));

    // A message to hand on has its own buttons, and alone it needs no others.
    const message = '```text\nSee you at 7.\n```';
    for (final (text, all) in [
      (message, findsNothing),
      ('For Rina:\n\n$message', findsOneWidget),
    ]) {
      host.show(
        turns: [
          turn('m1', 'Write', work: work('finished'), reply: answer(text)),
        ],
      );
      await tester.pumpAndSettle();
      expect(find.text('Copy'), findsOneWidget);
      expect(find.text('Copy all'), all);
    }
  });

  // Use, U45: the share menu opens where the button of the file is.
  testWidgets('a made file is shared from its card', (tester) async {
    final asked = <Object?>[];
    final host = FakeHost()
      ..turns = [
        turn(
          'm1',
          'Running times',
          work: work('finished'),
          reply: answer('Here.', files: [file('times.csv', 'text/csv')]),
        ),
      ];
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      size: const Size(1000, 1400),
      ports: Ports(
        open: (set, files, {pick, reveal = false, share}) async =>
            asked.addAll([files[pick!].name, reveal, share]),
        share: (at, {text, path}) async {},
      ),
    );
    host.show();
    await tester.pumpAndSettle();
    final button = find.byKey(const Key('share-file_times.csv'));
    await tester.ensureVisible(button);
    await tester.tap(button);
    await tester.pumpAndSettle();
    expect(asked, ['times.csv', false, tester.getRect(button)]);
  });

  // Use, U08: the free limit appears before it interrupts a request.
  testWidgets('free steps near the message box', (tester) async {
    final (host, _) = await start(tester);
    for (final left in [11, 10, 0]) {
      host.show(
        brain: {
          'state': 'ready',
          'with': 'openrouter',
          'free': {'used': 50 - left, 'left': left},
        },
      );
      await tester.pumpAndSettle();
      expect(
        find.textContaining('left. Full again at'),
        left == 10 ? findsOneWidget : findsNothing,
      );
      expect(
        find.textContaining('Requests are kept and go on at'),
        left == 0 ? findsOneWidget : findsNothing,
      );
    }
    host.show(brain: ready);
    await tester.pumpAndSettle();
    expect(find.textContaining('Requests are kept and go on at'), findsNothing);
  });

  // Use: the free AI menu shows a percent only for a confirmed daily total.
  for (final (name, free, percent, steps) in const [
    (
      'valid 3/47/50',
      {'used': 3, 'left': 47, 'limit': 50},
      '94% left today',
      null,
    ),
    (
      'no total',
      {'used': 3, 'left': 47},
      null,
      'Free AI, steps left today: 47',
    ),
    (
      'inconsistent total',
      {'used': 3, 'left': 47, 'limit': 60},
      null,
      'Free AI, steps left today: 47',
    ),
    (
      'valid none left 50/0/50',
      {'used': 50, 'left': 0, 'limit': 50},
      '0% left today',
      null,
    ),
    ('fresh', {'used': 0, 'left': 500, 'limit': 500}, '100% left today', null),
    (
      'positive fraction',
      {'used': 499, 'left': 1, 'limit': 500},
      '<1% left today',
      null,
    ),
    (
      'no use count',
      {'left': 18, 'limit': 50},
      null,
      'Free AI, steps left today: 18',
    ),
    (
      'bad total',
      {'used': 3, 'left': 47, 'limit': 'unknown'},
      null,
      'Free AI, steps left today: 47',
    ),
    ('invalid total 0/0/0', {'used': 0, 'left': 0, 'limit': 0}, null, null),
  ]) {
    testWidgets('free AI menu total: $name', (tester) async {
      final (host, opened) = await start(
        tester,
        brain: {'state': 'ready', 'with': 'openrouter', 'free': free},
      );
      final asked = host.asked.length;
      await tester.tap(byKey('brain'));
      await tester.pumpAndSettle();
      // Opening the menu has no side effects.
      expect(host.controls, isEmpty);
      expect(host.asked.length, asked);
      expect(opened.pages, isEmpty);
      expect(find.textContaining('OpenRouter'), findsWidgets);
      expect(find.text('AI Agents'), findsWidgets);
      if (percent != null) {
        expect(find.text(percent), findsOneWidget);
      } else {
        expect(find.textContaining('% left today'), findsNothing);
      }
      if (steps != null) {
        expect(find.text(steps), findsOneWidget);
      }
      expect(tester.takeException(), isNull);
    });
  }

  // Use: a person starts free, sees what is left of the day, and signs out.
  testWidgets('starting free is followed until it is connected', (
    tester,
  ) async {
    final (host, opened) = await start(tester, brain: missing);
    // Misuse: an address of the other way, or of nobody, is not opened.
    for (final address in [
      'https://auth.openai.com/api/accounts/authorize',
      'https://openrouter.ai.example.net/auth?x=1',
    ]) {
      host.signIn = {'state': 'signing_in', 'address': address};
      await open(tester, 'start-free');
      await tester.tap(byKey('cancel-sign-in'));
      await tester.pumpAndSettle();
    }
    expect(opened.pages, isEmpty);
    host.signIn = {
      'state': 'signing_in',
      'address': 'https://openrouter.ai/auth?code_challenge=example',
    };
    await open(tester, 'start-free');
    expect(host.asked.last['with'], 'openrouter');
    expect(opened.pages.single.host, 'openrouter.ai');
    host.show(
      brain: {
        'state': 'ready',
        'with': 'openrouter',
        'free': {'used': 3, 'left': 47},
      },
    );
    await tester.pumpAndSettle();
    expect(find.text('Connected to a free AI'), findsOneWidget);
    await tester.tap(byKey('brain'));
    await tester.pumpAndSettle();
    expect(find.text('Free AI, steps left today: 47'), findsOneWidget);
    await tester.tap(byKey('usage'));
    await tester.pumpAndSettle();
    expect(opened.pages.last, Uri.parse('https://openrouter.ai/activity'));
    await tester.tap(byKey('brain'));
    await tester.pumpAndSettle();
    await tester.tap(byKey('sign-out'));
    await tester.pumpAndSettle();
    expect(host.asked.last.containsKey('with'), isFalse);
    host.show(brain: {'state': 'missing', 'problem': 'key_remains'});
    await tester.pumpAndSettle();
    await tester.ensureVisible(byKey('keys'));
    await tester.tap(byKey('keys'));
    expect(opened.pages.last, Uri.parse('https://openrouter.ai/settings/keys'));
  });

  // Fault: each way the free models say no, in words that do not name ChatGPT.
  testWidgets('trouble of the free models is said plainly', (tester) async {
    final later = DateTime.now()
        .add(const Duration(days: 2))
        .millisecondsSinceEpoch;
    for (final (trouble, words) in [
      ({'code': 'limit', 'until': later}, 'used today'),
      ({'code': 'minute_limit', 'until': later}, 'in one minute'),
      ({'code': 'busy', 'until': later}, 'is busy'),
      ({'code': 'no_model'}, 'No free AI can take this'),
      ({'code': 'no_credit'}, 'wants money'),
      ({'code': 'blocked'}, 'would not answer'),
      ({'code': 'charged'}, 'reported a price'),
      ({'code': 'offline'}, 'cannot reach the free AI'),
    ]) {
      await start(
        tester,
        brain: {'state': 'ready', 'with': 'openrouter'},
        turns: [turn('m1', 'Hi', work: work('needs_review', trouble: trouble))],
      );
      expect(find.textContaining(words), findsOneWidget, reason: '$trouble');
      expect(find.textContaining('ChatGPT'), findsNothing, reason: '$trouble');
      expect(byKey('retry'), findsOneWidget, reason: '$trouble');
    }
  });

  // Owner, U08: a possible charge is different from a price already reported.
  testWidgets('uncertain billing pauses work in both languages', (
    tester,
  ) async {
    for (final (language, words) in [
      ('en-US', 'Sandy cannot confirm'),
      ('id-ID', 'Sandy belum bisa memastikan'),
    ]) {
      await start(
        tester,
        language: language,
        brain: {'state': 'ready', 'with': 'openrouter'},
        turns: [
          turn(
            'm1',
            'Hi',
            work: work('needs_review', trouble: {'code': 'billing_unknown'}),
          ),
        ],
      );
      expect(find.textContaining(words), findsOneWidget);
      expect(byKey('retry'), findsOneWidget);
    }
  });

  // Use: signing in, changing one's mind, saying no, and then yes.
  testWidgets('the sign-in is followed until it is connected', (tester) async {
    final (host, opened) = await start(tester, brain: missing);
    await open(tester, 'sign-in');
    expect(opened.pages.single.host, 'auth.openai.com');
    expect(
      find.text('Waiting for you to finish in the browser'),
      findsOneWidget,
    );
    await tester.tap(byKey('cancel-sign-in'));
    await tester.pumpAndSettle();
    expect(find.text('Use my ChatGPT plan'), findsOneWidget);
    await open(tester, 'sign-in');
    host.show(brain: {...missing, 'problem': 'declined'});
    await tester.pumpAndSettle();
    expect(find.textContaining('you said no in the browser'), findsOneWidget);
    // The way that was chosen stays on the screen, one press from trying again.
    await tester.tap(byKey('open-browser'));
    await tester.pumpAndSettle();
    host.show(brain: {...ready, 'ways': offeredWays});
    await tester.pumpAndSettle();
    expect(find.text('Connected to ChatGPT'), findsOneWidget);
    expect(find.textContaining('until you connect'), findsNothing);
    await tester.tap(byKey('brain'));
    await tester.pumpAndSettle();
    expect(find.text('Using your ChatGPT plan'), findsOneWidget);
    await tester.tap(byKey('usage'));
    await tester.pumpAndSettle();
    expect(opened.pages.last, Uri.parse('https://chatgpt.com/settings/usage'));
    await tester.tap(byKey('brain'));
    await tester.pumpAndSettle();
    await tester.tap(byKey('sign-out'));
    await tester.pumpAndSettle();
    expect(host.controls.last, 'sign_out');
    expect(find.text('Use my ChatGPT plan'), findsOneWidget);
    expect(find.text('Using your ChatGPT plan'), findsNothing);
  });

  // Misuse: a sign-in address that leads somewhere else.
  testWidgets('only an OpenAI sign-in address is opened', (tester) async {
    final (host, opened) = await start(tester, brain: missing);
    for (final address in [
      'https://auth.openai.com.example.net/authorize',
      'http://auth.openai.com/authorize',
      'file:///Applications/Calculator.app',
    ]) {
      host.signIn = {'state': 'signing_in', 'address': address};
      await open(tester, 'sign-in');
      await tester.tap(byKey('cancel-sign-in'));
      await tester.pumpAndSettle();
    }
    expect(opened.pages, isEmpty);
  });

  // Use: writing the request first and connecting afterwards.
  testWidgets('what is written before connecting is kept and waits', (
    tester,
  ) async {
    final (host, _) = await start(tester, brain: missing);
    await say(tester, 'Make this more polite');
    expect(find.text('Make this more polite'), findsOneWidget);
    host.receipt.complete(
      SentReply(host.asked.last['commandId']! as String, 'm1'),
    );
    await tester.pump();
    host.show(
      turns: [
        turn(
          'm1',
          'Make this more polite',
          work: work('needs_review', trouble: {'code': 'needs_brain'}),
        ),
      ],
    );
    await tester.pumpAndSettle();
    expect(find.text('Make this more polite'), findsOneWidget);
    expect(
      find.textContaining('once an AI is connected. Your request'),
      findsOneWidget,
    );
    expect(find.text('Use my ChatGPT plan'), findsOneWidget);
    expect(byKey('retry'), findsNothing);
  });

  // Use: an answer with a page to print and a sheet of figures.
  testWidgets('an answer stands with its files and what Sandy did', (
    tester,
  ) async {
    for (final (language, open, version, did) in [
      (
        'en-US',
        'View',
        'Version 2',
        'What Sandy did: read notes.txt and ran a small program 2 times, '
            'making Ana.pdf. Nothing was sent to anyone but the AI service you use',
      ),
      (
        'id-ID',
        'Lihat isinya',
        'Versi 2',
        'Yang Sandy lakukan: membaca notes.txt dan menjalankan program kecil 2 '
            'kali untuk membuat Ana.pdf. Tidak ada yang dikirim ke siapa pun '
            'selain layanan AI yang Anda pakai',
      ),
    ]) {
      final (_, opened) = await start(
        tester,
        language: language,
        turns: [
          turn(
            'm1',
            'Split the trip costs',
            work: work('finished'),
            reply: answer(
              'Ana owes **Budi**:\n\n- taxi\n- lunch\n\n'
              '| who | pays |\n|---|---|\n| Ana | 120,000 |',
              files: [
                file('Ana.pdf', 'application/pdf', version: 2, pages: 1),
                file('costs.csv', 'text/csv'),
              ],
              did: [
                {
                  'kind': 'read',
                  'times': 1,
                  'files': ['notes.txt'],
                },
                {
                  'kind': 'run',
                  'times': 2,
                  'files': ['Ana.pdf'],
                },
              ],
            ),
          ),
        ],
      );
      expect(find.text('Ana owes Budi:', findRichText: true), findsOneWidget);
      expect(find.text('lunch', findRichText: true), findsOneWidget);
      expect(find.byType(Table), findsOneWidget);
      expect(find.text('Ana.pdf'), findsOneWidget);
      expect(find.text(version), findsOneWidget);
      expect(find.byType(Image), findsOneWidget);
      expect(find.text(did), findsOneWidget);
      expect(find.text(open), findsNWidgets(2));
      await tester.tap(byKey('open-file_Ana.pdf'));
      await tester.tap(byKey('reveal-file_costs.csv'));
      await tester.pumpAndSettle();
      expect(opened.files, [('Ana.pdf', false), ('costs.csv', true)]);
    }
  });

  // Misuse: a file hides an order to make something that runs when opened.
  testWidgets('a file that could run something is only shown in its folder', (
    tester,
  ) async {
    await start(
      tester,
      turns: [
        turn(
          'm1',
          'Do what the file says',
          work: work('finished'),
          reply: answer(
            'Done.',
            files: [
              file('run.command', 'application/octet-stream'),
              file('page.html', 'application/octet-stream'),
              // A kind that does not fit its name is not believed.
              file('notes.command', 'text/plain'),
            ],
          ),
        ),
      ],
    );
    expect(find.text('View'), findsNothing);
    expect(find.text('Open its folder'), findsNWidgets(3));
  });

  // Fault: an answer parts its sections with a line, and three hyphens were
  // shown.
  testWidgets('a line that parts an answer is drawn as one', (tester) async {
    for (final mark in const ['---', '***', '___']) {
      for (final (words, answered) in [
        ('Notes\n\n$mark\n\nNames', true),
        ('Notes\n$mark\nNames', true),
        ('Notes\n\n$mark', false),
        ('Notes\n\n$mark\n\nNam', false),
      ]) {
        await start(
          tester,
          turns: [
            turn(
              'm1',
              'Read it',
              work: answered
                  ? work('finished')
                  : {...work('running'), 'writing': words},
              reply: answered ? answer(words) : null,
            ),
          ],
        );
        final said = find.byType(AnswerText);
        expect(
          find.descendant(of: said, matching: find.byType(Divider)),
          findsOneWidget,
          reason: words,
        );
        expect(find.textContaining(mark, findRichText: true), findsNothing);
        expect(find.textContaining('Notes', findRichText: true), findsOne);
      }
    }
  });

  // Misuse: an answer that would carry a file's words out in an address.
  testWidgets('nothing in an answer is loaded or pressable', (tester) async {
    await start(
      tester,
      turns: [
        turn(
          'm1',
          'Read it',
          work: work('finished'),
          reply: answer(
            '![chart](https://example.net/p.png?d=secret) and '
            '[more](https://example.net/?d=secret)',
          ),
        ),
      ],
    );
    expect(find.byType(Image), findsNothing);
    final shown = tester.widget<RichText>(
      find.textContaining('https://example.net/p.png', findRichText: true),
    );
    var pressable = false;
    shown.text.visitChildren((span) {
      if (span is TextSpan && span.recognizer is TapGestureRecognizer) {
        pressable = true;
      }
      return true;
    });
    expect(pressable, isFalse);
  });

  // Use: waiting while Sandy works, and stopping it.
  testWidgets('one line says what Sandy does, with Stop', (tester) async {
    final (host, _) = await start(
      tester,
      turns: [
        turn(
          'm1',
          'How much?',
          work: work('running', doing: {'kind': 'read', 'file': 'bill.pdf'}),
        ),
        turn('m2', 'And when?', work: work('pending')),
      ],
    );
    // The list beside the chat says it too.
    expect(
      find.descendant(
        of: byKey('extras-chat'),
        matching: find.text('Waiting for its turn'),
      ),
      findsOneWidget,
    );
    // The one that is worked on stands above the newest.
    final reading = find.descendant(
      of: byKey('extras-chat'),
      matching: find.text('Reading bill.pdf', skipOffstage: false),
      skipOffstage: false,
    );
    await tester.ensureVisible(reading);
    await tester.pump();
    expect(reading.hitTestable(), findsOneWidget);
    host.show(turns: [turn('m1', 'How much?', work: work('running'))]);
    await tester.pump();
    expect(find.text('Sandy is thinking'), findsOneWidget);
    // Fault: a first-time reader on 27 December 2026 could not tell this
    // thinking from the one before the step that was done.
    final read = {'kind': 'read', 'file': 'bill.pdf', 'millis': 1200};
    host.show(
      turns: [
        turn(
          'm1',
          'How much?',
          work: {
            ...work('running'),
            'steps': [read],
          },
        ),
      ],
    );
    await tester.pump();
    expect(find.text('Sandy is still thinking'), findsOneWidget);
    expect(find.text('Sandy is thinking'), findsNothing);
    await tester.tap(byKey('stop'));
    await tester.pump();
    expect(host.controls, ['stop']);
    expect(host.asked.last['expectedRevision'], '1');
  });

  // Fault: the limit, no network, a signed out account, too much, a failure.
  testWidgets('trouble is said plainly, with the one thing to do', (
    tester,
  ) async {
    final later = DateTime.now()
        .add(const Duration(days: 2))
        .millisecondsSinceEpoch;
    for (final (trouble, words, step) in [
      ({'code': 'limit', 'until': later}, 'goes on by itself at', 'usage'),
      ({'code': 'limit'}, 'reached its limit', 'retry'),
      ({'code': 'offline'}, 'tries again by itself', 'retry'),
      ({'code': 'signed_out'}, 'sign in again', 'stop'),
      ({'code': 'too_long'}, 'shorter part', 'retry'),
      ({'code': 'broken'}, 'could not finish', 'retry'),
    ]) {
      final (host, _) = await start(
        tester,
        turns: [turn('m1', 'Hi', work: work('needs_review', trouble: trouble))],
      );
      expect(find.textContaining(words), findsOneWidget, reason: '$trouble');
      expect(byKey(step), findsOneWidget, reason: '$trouble');
      // Use: another account may be signed in before the time has come.
      if (trouble['code'] == 'limit') {
        expect(byKey('retry'), findsOneWidget, reason: '$trouble');
      }
      if (step == 'retry') {
        await tester.tap(byKey('retry'));
        await tester.pump();
        expect(host.controls, ['resume']);
      }
    }
  });

  // Use: a request from Send until its answer.
  testWidgets('a request stays on the screen exactly once', (tester) async {
    final (host, _) = await start(tester);
    void once(String when) =>
        expect(find.text('Make it neat'), findsOneWidget, reason: when);
    await say(tester, 'Make it neat');
    once('on its way');
    host.receipt.complete(
      SentReply(host.asked.last['commandId']! as String, 'm1'),
    );
    await tester.pump();
    once('taken, not yet shown');
    host.show(turns: [turn('m1', 'Make it neat', work: work('running'))]);
    await tester.pump();
    once('at work');
    host.show(
      turns: [
        turn(
          'm1',
          'Make it neat',
          work: work('finished'),
          reply: answer('Neat.'),
        ),
      ],
    );
    await tester.pump();
    once('answered');
    expect(find.text('Neat.', findRichText: true), findsOneWidget);
  });

  // Use: reading an earlier answer, then writing the next request.
  testWidgets('Send while scrolled up shows what was just sent', (
    tester,
  ) async {
    await start(
      tester,
      size: const Size(1280, 800),
      turns: [
        for (var i = 0; i < 30; i++)
          turn('m$i', 'Request $i', work: work('finished'), reply: answer('.')),
      ],
    );
    await tester.drag(find.text('Request 29'), const Offset(0, 900));
    await tester.pumpAndSettle();
    expect(find.text('Request 29').hitTestable(), findsNothing);
    await say(tester, 'Larger letters');
    await tester.pump(const Duration(seconds: 1));
    expect(find.text('Larger letters').hitTestable(), findsOneWidget);
  });

  // Use: attaching a file and sending a word about it.
  testWidgets('a file on its way stands with its request and can be stopped', (
    tester,
  ) async {
    final transfer = ManualTransfer();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: FakeHost(),
      ports: Ports(
        files: FixtureFiles([const IncomingFile('bill.pdf', 300, '/b')]),
        transfer: transfer,
      ),
    );
    await chooseFiles(tester);
    await say(tester, 'How much?');
    expect(find.text('bill.pdf'), findsOneWidget);
    expect(find.text('Sending to Sandy'), findsOneWidget);
    await tester.tap(byKey('stop'));
    await tester.pump();
    expect(transfer.cancelled, hasLength(1));
    await tester.pumpWidget(const SizedBox());
  });

  // Use: a small window and large letters.
  testWidgets('the card to connect and an answer fit a narrow window', (
    tester,
  ) async {
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    for (final mode in [ThemeMode.light, ThemeMode.dark]) {
      for (final language in ['en-US', 'id-ID']) {
        final host = FakeHost()..brain = missing;
        await pumpApp(
          tester,
          DraftStore(tempDir()),
          languages: [language],
          host: host,
          size: const Size(360, 780),
          themeMode: mode,
        );
        host.show();
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull, reason: 'welcome $language');
        host.show(
          brain: ready,
          turns: [
            turn(
              'm1',
              'Make a page',
              work: work('finished'),
              reply: answer(
                'Done.',
                files: [
                  file(
                    'a very long name of a summary for the whole year.pdf',
                    'application/pdf',
                    version: 3,
                    pages: 4,
                  ),
                ],
              ),
            ),
          ],
        );
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull, reason: 'answer $language');
      }
    }
  });

  // Use: opening the same file twice, and a corrected one under its old name.
  test('a copy for opening never writes over another file', () async {
    final folder = Directory('${tempDir().path}/opened');
    final runs = <List<String>>[];
    final open = opener(folder, run: (args) async => runs.add(args));
    Uint8List bytes(String s) => Uint8List.fromList(utf8.encode(s));
    await open('Ana.pdf', bytes('one'));
    await open('Ana.pdf', bytes('one'), reveal: true);
    await open('Ana.pdf', bytes('two'));
    // Misuse: a name that leads out of the folder, or onto the list of copies.
    for (final name in ['../../x.txt', '..', '.sandy.json', '', 'a/b']) {
      await expectLater(
        open(name, bytes('three')),
        throwsA(isA<FileSystemException>()),
        reason: name,
      );
    }
    expect(
      [for (final run in runs) run.map((a) => a.split('/').last).join(' ')],
      ['Ana.pdf', '-R Ana.pdf', 'Ana (2).pdf'],
    );
    expect(File('${folder.path}/a/Ana.pdf').readAsStringSync(), 'one');
  });
  // Use: the name the program checked is the name of the copy.
  test('a copy has exactly the name the program gave it', () async {
    final folder = Directory('${tempDir().path}/opened');
    final open = opener(folder, run: (args) async {});
    await open('Invoice.terminal ', Uint8List.fromList([1]), reveal: true);
    expect(File('${folder.path}/a/Invoice.terminal ').existsSync(), isTrue);
    expect(File('${folder.path}/a/Invoice.terminal').existsSync(), isFalse);
  });
  // Misuse: a made file that runs something is opened from the Finder. macOS
  // warns only for a file marked as coming from elsewhere.
  test('every copy is marked as not made on this computer', () async {
    final folder = Directory('${tempDir().path}/opened');
    final open = opener(folder, run: (args) async {});
    await open('Invoice.txt', Uint8List.fromList([1]), reveal: true);
    final mark = Process.runSync('/usr/bin/xattr', [
      '-p',
      'com.apple.quarantine',
      '${folder.path}/a/Invoice.txt',
    ]);
    expect(mark.exitCode, 0, reason: '${mark.stderr}');
    expect('${mark.stdout}', contains('Sandy'));
  }, skip: !Platform.isMacOS);
  // Use, U07: copies for opening do not pile up, and what the person changed in
  // one of them is not lost.
  test('copies nobody changed are gone at the next start', () async {
    final folder = Directory('${tempDir().path}/opened');
    final open = opener(folder, run: (args) async {});
    await open('a.txt', Uint8List.fromList(utf8.encode('one')));
    await open('b.txt', Uint8List.fromList(utf8.encode('two')));
    File('${folder.path}/a/b.txt').writeAsStringSync('two, with my note');
    opensIn(folder, run: (args) async {});
    expect(File('${folder.path}/a/a.txt').existsSync(), isFalse);
    expect(
      File('${folder.path}/a/b.txt').readAsStringSync(),
      'two, with my note',
    );
  });
  // Misuse: an order hidden in a file makes the brain answer with brackets or
  // dashes without end, which must not freeze the app each time it is opened.
  testWidgets('an answer made to be slow to draw is drawn at once', (
    tester,
  ) async {
    for (final answer in [
      '[' * 40000,
      '|a|\n${'-' * 40000}|x',
      '[a](' * 10000,
      '[a]( ' * 10000,
      // Every row is drawn as wide as the head, also where it is empty.
      '${'|' * 600}\n|-\n${'|\n' * 600}',
      // Many small tables are as much work as one large one.
      ('${'|' * 20}\n|-\n${'|\n' * 90}\n') * 30,
      '- ${' ' * 40000}x\u2028y',
      '# ${' ' * 40000}x\u2028y',
    ]) {
      final watch = Stopwatch()..start();
      await tester.pumpWidget(
        MaterialApp(
          theme: sandyTheme(Brightness.light),
          home: SingleChildScrollView(child: AnswerText(answer)),
        ),
      );
      expect(watch.elapsed, lessThan(const Duration(seconds: 5)));
    }
  });
  // Use: a long job reaches its limit and one of its files is damaged.
  testWidgets('a file that was left out is named under the answer', (
    tester,
  ) async {
    await start(
      tester,
      turns: [
        turn(
          'm1',
          'Make the lists',
          work: work('finished'),
          reply: {
            ...answer('I got this far.'),
            'leftOut': ['bad.xlsx', 'old.docx'],
          },
        ),
      ],
    );
    expect(
      find.text(
        'Sandy could not give you these files, so they are left out: '
        'bad.xlsx, old.docx',
      ),
      findsOneWidget,
    );
  });
  // Fault: the file is made and the closing words of the AI never come.
  testWidgets('missing closing words are said under the files', (tester) async {
    for (final (language, expected) in [
      ('en-US', 'The answer of the AI did not arrive whole'),
      ('id-ID', 'Jawaban AI tidak sampai utuh'),
    ]) {
      await start(
        tester,
        language: language,
        turns: [
          turn(
            'm1',
            'Make a list',
            work: work('finished'),
            reply: {
              ...answer('', files: [file('list.pdf', 'application/pdf')]),
              'wordsMissing': true,
            },
          ),
          turn('m2', 'Hello', work: work('finished'), reply: answer('Hi.')),
        ],
      );
      await tester.ensureVisible(
        find.textContaining(expected, skipOffstage: false),
      );
      await tester.pump();
      expect(find.textContaining(expected), findsOneWidget);
      expect(find.text('list.pdf'), findsOneWidget);
    }
  });
  // Use: the app is opened again after a long answer was given.
  testWidgets('a long chat opens at the start of the newest answer', (
    tester,
  ) async {
    await start(
      tester,
      size: const Size(1000, 800),
      turns: [
        turn('m1', 'Hello', work: work('finished'), reply: answer('Hi.')),
        turn(
          'm2',
          'Plan the week',
          work: work('finished'),
          reply: answer(
            ['Start here', for (var i = 1; i < 40; i++) 'Day $i'].join('\n\n'),
            files: [file('plan.pdf', 'application/pdf', pages: 1)],
          ),
        ),
      ],
    );
    await tester.pump();
    final top = tester.getTopLeft(find.text('Start here', findRichText: true));
    expect(top.dy, inInclusiveRange(40, 200));
  });
  // A long answer with a page to print, as it comes while the app is open.
  Map<String, Object?> longAnswer() => answer(
    ['Start here', for (var i = 1; i < 40; i++) 'Day $i'].join('\n\n'),
    files: [file('plan.pdf', 'application/pdf', pages: 1)],
  );
  List<Object?> asked({bool answered = false}) => [
    for (var i = 0; i < 12; i++)
      turn('m$i', 'Request $i', work: work('finished'), reply: answer('.')),
    turn(
      'm12',
      'Plan the week',
      work: work(answered ? 'finished' : 'running'),
      reply: answered ? longAnswer() : null,
    ),
  ];
  final opening = find.text('Start here', findRichText: true);

  // Use: a person waits at the end of the chat and the answer arrives.
  testWidgets('an answer that arrives is shown from its start', (tester) async {
    for (final size in const [Size(800, 600), Size(390, 844)]) {
      final (host, _) = await start(tester, size: size, turns: asked());
      host.show(turns: asked(answered: true));
      await tester.pump();
      await tester.pump();
      expect(opening.hitTestable(), findsOneWidget, reason: '$size');
      expect(
        tester.getTopLeft(opening).dy,
        // The request stands above it.
        inInclusiveRange(40, 260),
        reason: '$size',
      );
    }
  });

  // Use: a person reads something further up while the answer arrives. With
  // the window hidden, several updates come before the next frame.
  testWidgets('an answer that arrives does not move a person who reads', (
    tester,
  ) async {
    for (final (up, lines) in const [(150.0, 0), (500.0, 0), (150.0, 2)]) {
      final (host, _) = await start(
        tester,
        size: const Size(800, 600),
        turns: asked(),
      );
      await tester.drag(byKey('extras-chat'), Offset(0, up));
      await tester.pump(const Duration(seconds: 1));
      // The first request in view.
      final seen = find.textContaining('Request').hitTestable();
      final read = find.text(
        tester
            .widget<SelectableText>(
              find.ancestor(
                of: seen.first,
                matching: find.byType(SelectableText),
              ),
            )
            .textSpan!
            .toPlainText(),
      );
      final before = tester.getTopLeft(read);
      // Changes of the working line, which no frame draws.
      for (var i = 0; i < lines; i++) {
        host.show(turns: asked());
        await tester.idle();
      }
      host.show(turns: asked(answered: true));
      await tester.pump();
      await tester.pump();
      expect(
        tester.getTopLeft(read).dy,
        closeTo(before.dy, 1),
        reason: '$up, $lines lines before the answer',
      );
    }
  });

  // Fault: the drive of 26 December 2026. The file came between the words that
  // were being read, and stands after them since then, in older answers too.
  testWidgets('a made file stands after the words', (tester) async {
    for (final words in const [
      'Ready.',
      'Ready.\n\n# Costs\n\nLast words',
      '# Costs\n\nLast words',
      'Only these changed:\n\n- the date\n- Last words',
      'The totals:\n\n| Totals |\n| --- |\n| Last words |',
      '```\nCosts\n```\nLast words',
    ]) {
      await start(
        tester,
        turns: [
          for (final name in const ['old', 'new'])
            turn(
              name,
              'Add it up',
              work: work('finished'),
              reply: answer(words, files: [file('$name.csv', 'text/csv')]),
            ),
        ],
      );
      final last = words == 'Ready.' ? words : 'Last words';
      for (final (i, name) in const ['old', 'new'].indexed) {
        expect(
          tester
              .getTopLeft(
                find.byKey(Key('open-file_$name.csv'), skipOffstage: false),
              )
              .dy,
          greaterThan(
            tester
                .getBottomLeft(
                  find
                      .text(last, findRichText: true, skipOffstage: false)
                      .at(i),
                )
                .dy,
          ),
          reason: '$name, $words',
        );
      }
    }
  });

  // Use: many photos are made smaller at once, and each comes back as a file.
  // Twelve cards put the rest of the answer ten screens down.
  testWidgets('many files leave the rest of the answer in reach', (
    tester,
  ) async {
    for (final (language, more, fewer) in const [
      ('en-US', 'Show 11 more files', 'Show fewer files'),
      ('id-ID', 'Tampilkan 11 file lainnya', 'Tampilkan lebih sedikit'),
    ]) {
      await start(
        tester,
        language: language,
        size: const Size(390, 844),
        turns: [
          turn(
            'm1',
            'Make these photos smaller',
            work: work('finished'),
            reply: answer(
              'Twelve photos are ready.\n\nTwo were already small.',
              files: [
                for (var i = 1; i <= 12; i++)
                  file('photo-$i.jpg', 'image/jpeg'),
              ],
            ),
          ),
        ],
      );
      await tester.pump();
      final first = byKey('open-file_photo-1.jpg');
      final rest = find.text('Two were already small.', findRichText: true);
      // Both start within the first window's height, one short scroll away.
      for (final near in [find.text(more), rest]) {
        expect(tester.getTopLeft(near).dy, lessThan(844), reason: language);
      }
      expect(byKey('open-file_photo-2.jpg'), findsNothing);
      await tester.ensureVisible(find.text(more));
      await tester.pump();
      final before = tester.getTopLeft(first);
      await tester.tap(find.text(more));
      await tester.pump();
      await tester.pump();
      expect(byKey('open-file_photo-12.jpg'), findsOneWidget);
      expect(find.text(more), findsNothing);
      // What is above stays put, so the cards appear where the button was.
      expect(tester.getTopLeft(first).dy, closeTo(before.dy, 1));
      // And the long list can be put away again.
      await tester.ensureVisible(byKey('all-files-m1'));
      await tester.pump();
      final button = tester.getTopLeft(byKey('all-files-m1')).dy;
      await tester.tap(find.text(fewer));
      await tester.pump();
      await tester.pump();
      expect(byKey('open-file_photo-12.jpg'), findsNothing);
      // The button that was pressed is still under the hand.
      expect(find.text(more), findsOneWidget);
      expect(tester.getTopLeft(byKey('all-files-m1')).dy, closeTo(button, 1));
    }
  });

  // Use: one file for each of three months.
  testWidgets('three files are all shown', (tester) async {
    await start(
      tester,
      turns: [
        turn(
          'm1',
          'One list for each month',
          work: work('finished'),
          reply: answer(
            'Three lists are ready.',
            files: [
              for (final month in const ['jan', 'feb', 'mar'])
                file('$month.csv', 'text/csv'),
            ],
          ),
        ),
      ],
    );
    expect(byKey('open-file_mar.csv'), findsOneWidget);
    expect(byKey('all-files-m1'), findsNothing);
  });

  // Use: seventeen receipts are sorted into a folder for each month.
  List<Object?> sorted() => [
    turn(
      'm1',
      'Sort my receipts by month',
      work: work('finished'),
      reply: answer(
        'Sorted by month.',
        files: [
          for (final (folder, count) in const [
            ('2026-10', 5),
            ('2026-11', 6),
            ('Receipts/2026-12', 7),
          ])
            for (var i = 1; i <= count; i++)
              file('receipt-$i.jpg', 'image/jpeg', folder: folder),
          file('totals.csv', 'text/csv'),
        ],
      ),
    ),
  ];

  testWidgets('files in folders are shown as folders that open up', (
    tester,
  ) async {
    for (final (language, summary, five) in const [
      ('en-US', '19 files: 18 in 3 folders, 1 not in a folder', '5 files'),
      ('id-ID', '19 file: 18 di 3 folder, 1 di luar folder', '5 file'),
    ]) {
      await start(
        tester,
        language: language,
        size: const Size(390, 844),
        turns: sorted(),
      );
      await tester.pump();
      expect(find.text(summary), findsOneWidget);
      // A tall set starts with its list closed.
      await tester.ensureVisible(byKey('file-list'));
      await tester.tap(byKey('file-list'));
      await tester.pump();
      await tester.pump();
      for (final name in ['2026-10', '2026-11', 'Receipts/2026-12']) {
        expect(find.text(name), findsOneWidget);
      }
      expect(find.text(five), findsOneWidget);
      expect(find.text('receipt-1.jpg'), findsNothing);
      // What lies in no folder is in sight by itself.
      expect(find.text('totals.csv'), findsOneWidget);
      final folder = find.text('2026-10');
      final before = tester.getTopLeft(folder);
      await tester.tap(folder);
      await tester.pump();
      await tester.pump();
      expect(find.text('receipt-5.jpg'), findsOneWidget);
      expect(tester.getTopLeft(folder).dy, closeTo(before.dy, 1));
      await tester.tap(folder);
      await tester.pump();
      await tester.pump();
      expect(find.text('receipt-5.jpg'), findsNothing);
      expect(tester.takeException(), isNull);
    }
  });

  testWidgets('one button puts all files of an answer on the computer', (
    tester,
  ) async {
    for (final (language, label) in const [
      ('en-US', 'Look without saving'),
      ('id-ID', 'Lihat tanpa menyimpan'),
    ]) {
      final (_, opened) = await start(
        tester,
        language: language,
        turns: sorted(),
      );
      await tester.pump();
      await tester.tap(find.text(label));
      await tester.pumpAndSettle();
      expect(opened.files, [('*', false)]);
      final (set, names) = opened.sets.single;
      expect(set, matches(r'^[0-9a-f]{8}/Sort my receipts by month$'));
      expect(names, hasLength(19));
      expect(names, contains('Receipts/2026-12/receipt-7.jpg'));
      expect(names, contains('totals.csv'));

      // Showing one of them in its folder brings the others along.
      await tester.tap(find.text('2026-11'));
      await tester.pump();
      await tester.pump();
      await tester.ensureVisible(byKey('reveal-file_2026-11/receipt-2.jpg'));
      await tester.tap(byKey('reveal-file_2026-11/receipt-2.jpg'));
      await tester.pumpAndSettle();
      expect(opened.files.last, ('receipt-2.jpg', true));
      expect(opened.sets.last.$1, set);
      expect(opened.sets.last.$2, names);
      // Opening one copies that one.
      await tester.tap(byKey('open-file_2026-11/receipt-2.jpg'));
      await tester.pumpAndSettle();
      expect(opened.files.last, ('receipt-2.jpg', false));
      expect(opened.sets.last.$2, ['2026-11/receipt-2.jpg']);
    }
  });

  // Use: two lists are made at once, in no folder.
  testWidgets('two loose files have the same one button', (tester) async {
    final (_, opened) = await start(
      tester,
      turns: [
        turn(
          'm1',
          'Two lists',
          work: work('finished'),
          reply: answer(
            'Done.',
            files: [file('a.csv', 'text/csv'), file('b.csv', 'text/csv')],
          ),
        ),
      ],
    );
    await tester.tap(find.text('Look without saving'));
    await tester.pumpAndSettle();
    expect(opened.sets.single.$2, ['a.csv', 'b.csv']);
    await tester.tap(byKey('reveal-file_b.csv'));
    await tester.pumpAndSettle();
    expect(opened.files.last, ('b.csv', true));
    expect(opened.sets.last.$2, ['a.csv', 'b.csv']);
  });

  // Use, U45: the file is handed on under its own name, and nothing opens.
  test('a shared file is the copy that would be opened', () async {
    final folder = Directory('${tempDir().path}/opened');
    final did = <Object?>[];
    final open = opensIn(
      folder,
      run: (arguments) async => did.add(arguments),
      sharer: (at, {text, path}) async => did.addAll([at, path]),
    );
    final bytes = Uint8List.fromList([0, 1, 240, 255]);
    const at = Rect.fromLTWH(10, 20, 80, 32);
    final times = (folder: '', name: 'times.csv', bytes: bytes);
    await open('Run', [times], pick: 0, share: at);
    expect(did, [at, '${folder.path}/Run/times.csv']);
    expect(File('${did.last}').readAsBytesSync(), bytes);
  });

  // Use: the sorted files go onto the computer, twice.
  test('copies of one answer lie in their folders', () async {
    final folder = Directory('${tempDir().path}/opened');
    final runs = <List<String>>[];
    final open = opensIn(folder, run: (args) async => runs.add(args));
    MadeCopy copy(String at, String name, String words) =>
        (folder: at, name: name, bytes: Uint8List.fromList(utf8.encode(words)));
    final files = [
      copy('2026-10', 'a.txt', 'one'),
      copy('2026/11', 'a.txt', 'two'),
      copy('', 'a.txt', 'three'),
    ];
    await open('s/Receipts', files);
    final root = '${folder.path}/s/Receipts';
    expect(File('$root/2026-10/a.txt').readAsStringSync(), 'one');
    expect(File('$root/2026/11/a.txt').readAsStringSync(), 'two');
    expect(File('$root/a.txt').readAsStringSync(), 'three');
    // The person writes in one. Asking again leaves it and adds the made one.
    File('$root/2026-10/a.txt').writeAsStringSync('my note');
    await open('s/Receipts', files, pick: 0, reveal: true);
    expect(File('$root/2026-10/a.txt').readAsStringSync(), 'my note');
    expect(File('$root/2026-10/a (2).txt').readAsStringSync(), 'one');
    expect(runs, [
      [root],
      ['-R', '$root/2026-10/a (2).txt'],
    ]);
    // At the next start the folders nobody changed are gone.
    opensIn(folder, run: (args) async {});
    expect(Directory('$root/2026').existsSync(), isFalse);
    expect(File('$root/2026-10/a.txt').readAsStringSync(), 'my note');
  });

  // Misuse: an answer names a folder that leads out of the app's own.
  test('nothing is written outside the folder of the copies', () async {
    final base = tempDir();
    final folder = Directory('${base.path}/opened');
    final open = opensIn(folder, run: (args) async {});
    final bytes = Uint8List.fromList([1]);
    for (final (set, at) in const [
      ('s', '..'),
      ('s', '../../out'),
      ('s', '/tmp'),
      ('s', 'a//b'),
      ('s', '.hidden'),
      ('../s', ''),
    ]) {
      await expectLater(
        open(set, [
          (folder: '', name: 'first.txt', bytes: bytes),
          (folder: at, name: 'x.txt', bytes: bytes),
        ]),
        throwsA(isA<FileSystemException>()),
        reason: '$set $at',
      );
    }
    expect(base.listSync(recursive: true).whereType<File>(), isEmpty);
  });

  // Use: eighteen photos of receipts are added to one message.
  testWidgets('a long list of added files is folded in the sent message', (
    tester,
  ) async {
    await start(
      tester,
      size: const Size(800, 600),
      turns: [
        // A chat above, so that there is room to keep the button in its place.
        turn(
          'm0',
          'Before',
          work: work('finished'),
          reply: answer(List.filled(20, 'Read.').join('\n\n')),
        ),
        {
          'messageId': 'm1',
          'parts': [
            for (var i = 1; i <= 18; i++)
              {
                'kind': 'attachment',
                'itemId': 'a$i',
                'version': '1',
                'name': 'IMG_$i.jpg',
                'digest': digestA,
              },
          ],
          'work': work('finished'),
          // An answer long enough that there is a chat below the button.
          'reply': answer(List.filled(20, 'Read.').join('\n\n')),
        },
      ],
    );
    expect(find.text('IMG_1.jpg', skipOffstage: false), findsOneWidget);
    expect(find.text('IMG_2.jpg', skipOffstage: false), findsNothing);
    await tester.ensureVisible(
      find.text('Show 17 more files', skipOffstage: false),
    );
    await tester.pump();
    await tester.tap(find.text('Show 17 more files'));
    await tester.pump();
    await tester.pump();
    expect(find.text('IMG_18.jpg', skipOffstage: false), findsOneWidget);
    final fewer = find.text('Show fewer files', skipOffstage: false);
    await tester.ensureVisible(fewer);
    await tester.pump();
    final button = tester.getTopLeft(fewer).dy;
    await tester.tap(fewer);
    await tester.pump();
    await tester.pump();
    expect(find.text('IMG_2.jpg', skipOffstage: false), findsNothing);
    expect(
      tester.getTopLeft(find.text('Show 17 more files')).dy,
      closeTo(button, 1),
    );
    expect(find.text('Show 17 more files'), findsOneWidget);
  });

  // Use: eighteen photos of receipts are added at once.
  testWidgets('a long row of added files is reached to its last sheet', (
    tester,
  ) async {
    final state = await pumpApp(
      tester,
      DraftStore(tempDir()),
      size: const Size(800, 600),
      ports: Ports(
        files: FixtureFiles([
          for (var i = 1; i <= 18; i++) IncomingFile('IMG_$i.jpg', 300, '/$i'),
        ]),
      ),
    );
    await chooseFiles(tester);
    expect(find.text('IMG_1.jpg').hitTestable(), findsOneWidget);
    expect(byKey('send').hitTestable(), findsOneWidget);
    final last = state.composer.files.last.id;
    await tester.scrollUntilVisible(
      byKey('remove-$last'),
      200,
      scrollable: find.descendant(
        of: find.byType(Sheets),
        matching: find.byType(Scrollable),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(byKey('remove-$last'));
    await tester.pumpAndSettle();
    expect(state.composer.files, hasLength(17));
    expect(find.text('IMG_18.jpg'), findsNothing);
  });

  // Use: a program ran once and made a file.
  test('one run is not said as 1 times', () {
    for (final (language, words) in const [
      ('en', 'ran a small program, making a.pdf'),
      ('id', 'menjalankan program kecil untuk membuat a.pdf'),
    ]) {
      final said = didWords(lookupAppLocalizations(Locale(language)), const [
        Did(ToolKind.run, 1, ['a.pdf']),
      ]);
      expect(said, contains(words));
    }
  });

  // Use: the temporary folder of a long request is named after its first words.
  test('a folder name ends with a whole word', () {
    String named(String words) => folderFor(
      ChatEntry('m1', [
        {'kind': 'text', 'text': words, 'marks': <Object?>[]},
      ]),
    ).split('/').last;
    expect(
      named('Rapikan foto struk yang berantakan. Tolong beri nama'),
      'Rapikan foto struk yang berantakan',
    );
    expect(
      named('Sort all of my receipts from last year by month'),
      'Sort all of my receipts from last year',
    );
    // A word that ends where the room ends stays.
    expect(named('${'a' * 35} bcde fgh'), '${'a' * 35} bcde');
    expect(named('x' * 50), 'x' * 40);
  });

  // Use: "add" is pressed twice and the same files are chosen again.
  testWidgets('a file that is in the list is not added again', (tester) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    const one = IncomingFile('a.jpg', 300, '/march/a.jpg');
    const namesake = IncomingFile('a.jpg', 300, '/april/a.jpg');
    state.ingest([one]);
    state.ingest([one, namesake]);
    await tester.pumpAndSettle();
    expect(state.composer.files.map((f) => f.handle), [
      one.handle,
      namesake.handle,
    ]);
  });

  // Use: a person finds a mistake in a file they added, corrects it and adds it
  // again. It stands where it stood, as it is now, in the list and in a sentence.
  testWidgets('a file added again after a change is the changed one', (
    tester,
  ) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    final composer = state.composer;
    const other = IncomingFile('b.csv', 5, '/b.csv');
    state.ingest([const IncomingFile('a.csv', 3, '/a.csv'), other]);
    state.ingest([const IncomingFile('a.csv', 14, '/a.csv')]);
    expect(composer.files.map((f) => (f.label, f.size)), [
      ('a.csv', 14),
      ('b.csv', 5),
    ]);
    composer.undo();
    expect(composer.files.first.size, 3);
    final file = composer.files.first;
    composer.removeFile(file.id);
    composer.insertReference(file);
    state.ingest([const IncomingFile('a.csv', 20, '/a.csv')]);
    expect(composer.refs.map((f) => f.size), [20]);
    expect(composer.files.map((f) => f.label), ['b.csv']);
    await tester.pumpAndSettle();
  });

  // Use: a person removes a file, corrects it and adds it again. The offer to
  // bring the removed one back would undo the correction, so it is gone.
  testWidgets('a removed file added again is not offered back', (tester) async {
    final state = await pumpApp(tester, DraftStore(tempDir()));
    state.ingest([const IncomingFile('a.csv', 3, '/a.csv')]);
    await tester.pumpAndSettle();
    final id = state.composer.files.single.id;
    await tester.tap(find.byKey(Key('remove-$id')));
    await tester.pumpAndSettle();
    expect(find.text('Removed a.csv'), findsOneWidget);
    state.ingest([const IncomingFile('a.csv', 14, '/a.csv')]);
    await tester.pumpAndSettle();
    expect(find.text('Removed a.csv'), findsNothing);
    expect(state.composer.files.single.size, 14);
  });

  // Use: the card of made files on a laptop window is as wide as the answer.
  testWidgets('the made files are as wide as the answer above them', (
    tester,
  ) async {
    for (final size in const [Size(800, 600), Size(390, 844)]) {
      for (final folder in const [null, '2026-10']) {
        await start(
          tester,
          size: size,
          turns: [
            turn(
              'm1',
              'Rename these',
              work: work('finished'),
              reply: answer(
                'Done.',
                files: [file('a.csv', 'text/csv', folder: folder)],
              ),
            ),
          ],
        );
        final card = find.descendant(
          of: find.byType(folder == null ? FileCard : FolderSet),
          matching: find.byType(ClipRRect),
        );
        expect(
          tester.getSize(card.first).width,
          tester.getSize(find.byType(AnswerText)).width,
          reason: '$size $folder',
        );
      }
    }
  });
}
