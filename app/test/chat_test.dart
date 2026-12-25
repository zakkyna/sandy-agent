import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/computer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/host.dart';
import 'package:sandy/launcher.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/question.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/result.dart';

import 'support.dart';

const bakery = '../tests/fixtures/menu/bakery.csv';
const expenses = '../tests/fixtures/expenses/december.csv';

/// A person who picks [paths] in the file window.
class Picks implements FileSource {
  Picks(this.paths);
  final List<String> paths;

  @override
  Future<List<IncomingFile>> browse() async => [
    for (final path in paths)
      IncomingFile(
        path.split('/').last,
        File(path).lengthSync(),
        File(path).absolute.path,
      ),
  ];

  @override
  Stream<List<IncomingFile>> get drops => const Stream.empty();
}

/// The real program, which SANDY_HOST names, on a workspace of its own. A
/// socket path has to be short, which the usual temporary directory is not.
class Program {
  Program() {
    addTearDown(() {
      final lock = File('${dir.path}/workspace/host.lock');
      if (lock.existsSync()) {
        Process.killPid(
          (jsonDecode(lock.readAsStringSync()) as Map)['pid'] as int,
        );
      }
      dir.deleteSync(recursive: true);
    });
  }
  final dir = Directory('/tmp').createTempSync('sandy');

  /// Nobody can reach it while this holds.
  bool away = false;

  SocketHost host() => SocketHost(() async {
    if (away) throw const ProcessException('sandy-host', []);
    return launchHost(
      Directory('${dir.path}/workspace'),
      Directory('${dir.path}/run'),
    );
  });
}

/// Lets what is still being asked of the program arrive, then takes the screen
/// away.
Future<void> leave(WidgetTester tester) async {
  for (var i = 0; i < 60; i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 25)),
    );
    await tester.pump(const Duration(milliseconds: 200));
  }
  await tester.pumpWidget(const SizedBox());
}

/// Lets the program answer in real time until [done], then fails if it never is.
Future<void> until(WidgetTester tester, bool Function() done) async {
  for (var i = 0; i < 200 && !done(); i++) {
    await tester.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 25)),
    );
    await tester.pump(const Duration(milliseconds: 200));
  }
  expect(done(), isTrue);
}

bool shows(Finder finder) => finder.evaluate().isNotEmpty;

Finder byKey(String key) => find.byKey(Key(key));

/// The bytes of the page picture on the card.
Uint8List? pageOf(WidgetTester tester) {
  final image = find.descendant(
    of: find.byType(ResultSheet),
    matching: find.byType(Image),
  );
  if (image.evaluate().isEmpty) return null;
  return (tester.widget<Image>(image).image as MemoryImage).bytes;
}

/// Answers General with [view] and pictures of pages with [picture].
class FakeHost implements HostClient {
  final news = StreamController<HostReply>.broadcast();
  final sent = <Map<String, Object?>>[];
  Completer<HostReply> receipt = Completer();
  Uint8List Function(Object? id, Object? version) picture = (_, _) =>
      Uint8List.fromList(onePixel);

  @override
  Stream<HostReply> get updates => news.stream;

  void show({
    List<Object?> messages = const [],
    List<Object?> results = const [],
    List<Object?> work = const [],
    List<Object?> replies = const [],
    List<Object?> questions = const [],
  }) {
    _view = {
      'viewRef': 'general',
      'revision': '${++_revision}',
      'messages': messages,
      'results': results,
      'questions': questions,
      'work': work,
      'replies': replies,
    };
    news.add(_overview());
  }

  int _revision = 0;
  Map<String, Object?> _view = const {};

  /// What the program answers when it is asked for General now, if that is
  /// not what it last told.
  List<Object?>? workNow;

  HostReply _overview() => decodeReply({
    'protocol': {'major': 1, 'minor': 0},
    'status': 'ok',
    'view': {..._view, 'work': ?workNow},
  });

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    switch (request['operation']) {
      case 'SubmitMessage':
        sent.add(request);
        return receipt.future;
      case 'ReadArtifact':
        final bytes = picture(request['resultId'], request['version']);
        final offset = request['offset']! as int;
        return ArtifactReply(
          Uint8List.sublistView(
            bytes,
            offset.clamp(0, bytes.length),
            (offset + (request['length']! as int)).clamp(0, bytes.length),
          ),
        );
      case 'GetOverview':
        return _overview();
      case 'ControlWork' || 'ReviseDirection':
        sent.add(request);
        return const RefusedReply('unavailable');
      default:
        return const RefusedReply('unavailable');
    }
  }
}

/// Passes everything on, and loses the reply to the first request that was
/// sent.
class LosesReply implements HostClient {
  LosesReply(this.real);
  final HostClient real;
  final asked = <Object?>[];
  bool _lost = false;

  @override
  Stream<HostReply> get updates => real.updates;

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    final reply = await real.exchange(request);
    asked.add(request['operation']);
    if (request['operation'] == 'SubmitMessage' && !_lost) {
      _lost = true;
      throw const SocketException('reply lost');
    }
    return reply;
  }
}

/// A picture of one white dot.
final onePixel = base64.decode(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8/58BAwAI'
  '/AL+hc2rNAAAAABJRU5ErkJggg==',
);

Map<String, Object?> message(String id, String words) => {
  'messageId': id,
  'parts': [
    {'kind': 'text', 'text': words, 'marks': <Object?>[]},
  ],
};

/// The card of the recorded result, as it would stand under [messageId].
Map<String, Object?> card(
  String messageId, {
  String version = '1',
  String state = 'checked',
  List<String> older = const [],
}) {
  final exchanges = fixture('result-exchanges.json')! as List<Object?>;
  final reply = (exchanges.first! as Map)['reply'] as Map;
  return {
    ...(reply['result'] as Map).cast<String, Object?>(),
    'messageId': messageId,
    'version': version,
    'state': state,
    'title': 'Bakery',
    'items': 3,
    'source': {'name': 'bakery.csv'},
    'page': {'width': 595, 'height': 842},
    'olderVersions': older,
  };
}

Map<String, Object?> work(String messageId, String state) => {
  'workId': 'work',
  'messageId': messageId,
  'state': state,
  'revision': 'r1',
};

Future<void> say(WidgetTester tester, String words) async {
  await tester.enterText(byKey('composer'), words);
  await tester.pump();
  await tester.tap(byKey('send'));
  await tester.pump();
}

void main() {
  testWidgets(
    'picking a file and sending one sentence gives a card with the page picture',
    (tester) async {
      final host = Program().host();
      await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: ['id-ID'],
        host: host,
        ports: Ports(files: Picks([bakery]), transfer: HostTransfer(host)),
      );
      await tester.tap(byKey('example-0'));
      await tester.pump();
      await tester.tap(byKey('send'));
      await until(tester, () => pageOf(tester) != null);
      expect(pageOf(tester)!.sublist(1, 4), 'PNG'.codeUnits);
      expect(find.text('Buatkan PDF menu'), findsOneWidget);
      expect(find.textContaining('Sudah jadi.'), findsOneWidget);
      expect(
        find.text('Angkanya sudah dicocokkan dengan bakery.csv'),
        findsOneWidget,
      );
      await tester.pumpWidget(const SizedBox());
    },
  );

  // Use: the month's spending, to add up.
  testWidgets('the spending example gives the list with its total', (
    tester,
  ) async {
    final host = Program().host();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['id-ID'],
      host: host,
      ports: Ports(files: Picks([expenses]), transfer: HostTransfer(host)),
    );
    await tester.tap(byKey('example-1'));
    await tester.pump();
    await tester.tap(byKey('send'));
    await until(tester, () => pageOf(tester) != null);
    expect(find.text('Rapikan catatan pengeluaran saya'), findsOneWidget);
    expect(
      find.text('Sudah jadi. 8 baris, totalnya Rp2.685.000'),
      findsOneWidget,
    );
    await tester.pumpWidget(const SizedBox());
  });

  // Use: a list shared without a word about it.
  testWidgets('a file without words is offered one sentence, which makes the '
      'page', (tester) async {
    final host = Program().host();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['id-ID'],
      host: host,
      ports: Ports(files: Picks([bakery]), transfer: HostTransfer(host)),
    );
    await tester.tap(byKey('example-0'));
    await tester.pump();
    await tester.enterText(byKey('composer'), '');
    await tester.tap(byKey('send'));
    await until(tester, () => shows(byKey('reply')));
    expect(find.text('Mau diapakan bakery.csv?'), findsOneWidget);
    await tester.tap(find.text('Buat PDF dari bakery.csv'));
    await until(tester, () => pageOf(tester) != null);
    expect(find.textContaining('Sudah jadi.'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  // Use: the words are not understood, and the person presses what Sandy
  // offers.
  testWidgets('what Sandy offers after words it does not know works with one '
      'press', (tester) async {
    final host = Program().host();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['id-ID'],
      host: host,
      ports: Ports(files: Picks([bakery]), transfer: HostTransfer(host)),
      size: const Size(1000, 1400),
    );
    await tester.tap(byKey('example-0'));
    await tester.pump();
    await tester.enterText(byKey('composer'), 'bikin bagus buat dipajang');
    await tester.tap(byKey('send'));
    await until(tester, () => shows(byKey('reply')));
    await tester.tap(find.text('Buat PDF dari bakery.csv'));
    await until(tester, () => pageOf(tester) != null);
    expect(find.textContaining('Sudah jadi.'), findsOneWidget);
    // A real item of this list, put in the box for the amount to be changed.
    await say(tester, 'warnanya kurang cerah');
    await until(tester, () => shows(find.textContaining('Ubah banana bread')));
    await tester.tap(find.textContaining('Ubah banana bread'));
    await tester.pump();
    expect(
      find.descendant(
        of: byKey('composer'),
        matching: find.textContaining('Ubah banana bread jadi Rp'),
      ),
      findsWidgets,
    );
    await leave(tester);
  });

  // Use: a first word to Sandy that is about no file at all.
  testWidgets('with no file ever sent, the one thing offered adds a file', (
    tester,
  ) async {
    final host = FakeHost();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      ports: Ports(files: Picks([bakery]), transfer: HostTransfer(host)),
    );
    host.show(
      messages: [message('m1', 'What is the weather?')],
      replies: [
        {
          'messageId': 'm1',
          'code': 'cannot_do_yet',
          'can': <String>[],
          'scripted': true,
        },
      ],
    );
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(OutlinedButton, 'Add files'));
    await tester.pumpAndSettle();
    expect(find.text('bakery.csv'), findsOneWidget);
  });

  // Use: words Sandy does not know, after the file was sent.
  testWidgets('after a file was sent, none is asked for', (tester) async {
    final host = FakeHost();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      ports: Ports(files: Picks([bakery]), transfer: HostTransfer(host)),
    );
    host.show(
      messages: [message('m1', 'The cheapest one')],
      replies: [
        {
          'messageId': 'm1',
          'code': 'cannot_do_yet',
          'can': <String>[],
          'name': 'warung.csv',
          'scripted': true,
        },
      ],
    );
    await tester.pumpAndSettle();
    expect(find.text('Sandy cannot do that yet.'), findsOneWidget);
    expect(find.widgetWithText(OutlinedButton, 'Add files'), findsNothing);
  });

  // Use: a warung's menu of twelve dishes, more than a card can picture.
  testWidgets('the card says how many items follow its picture', (
    tester,
  ) async {
    final warung = File('${tempDir().path}/warung.csv')
      ..writeAsStringSync(
        [
          'menu,harga (Rp)',
          for (var n = 1; n <= 12; n++) 'masakan $n,12000',
        ].join('\n'),
      );
    final host = Program().host();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['id-ID'],
      host: host,
      ports: Ports(files: Picks([warung.path]), transfer: HostTransfer(host)),
      size: const Size(1000, 1400),
    );
    await tester.tap(byKey('example-0'));
    await tester.pump();
    await tester.tap(byKey('send'));
    await until(tester, () => pageOf(tester) != null);
    expect(find.text('dan 4 barang lagi'), findsOneWidget);
    await leave(tester);
  });

  // Use: reading an earlier answer, then writing the next request.
  testWidgets('Send while scrolled up shows what was just sent', (
    tester,
  ) async {
    final host = FakeHost();
    await pumpApp(tester, DraftStore(tempDir()), host: host);
    host.show(
      messages: [for (var i = 0; i < 30; i++) message('m$i', 'Request $i')],
      replies: [
        for (var i = 0; i < 30; i++)
          {'messageId': 'm$i', 'code': 'needs_file', 'scripted': true},
      ],
    );
    await tester.pumpAndSettle();
    await tester.drag(find.text('Request 29'), const Offset(0, 900));
    await tester.pumpAndSettle();
    expect(find.text('Request 29').hitTestable(), findsNothing);
    await say(tester, 'Change es teh to 6,000');
    await tester.pump(const Duration(seconds: 1));
    expect(find.text('Change es teh to 6,000').hitTestable(), findsOneWidget);
  });

  // Use: a price list longer than a page, and a price further down it.
  testWidgets('the card says which page it shows', (tester) async {
    const dishes = [
      'nasi goreng', 'mie goreng', 'mie rebus', 'nasi uduk', 'ayam geprek', //
      'es teh', 'es jeruk', 'kopi hitam', 'soto ayam', 'bubur ayam',
      'gado-gado', 'pisang goreng',
    ];
    const kinds = [
      'biasa', 'telur', 'keju', 'bakso', 'sosis', 'seafood', 'pedas', //
      'jumbo', 'kornet', 'susu',
    ];
    final warung = File('${tempDir().path}/warung.csv')
      ..writeAsStringSync(
        [
          'menu,harga (Rp)',
          for (final dish in dishes)
            for (final kind in kinds) '$dish $kind,12000',
        ].join('\n'),
      );
    final host = Program().host();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['id-ID'],
      host: host,
      ports: Ports(files: Picks([warung.path]), transfer: HostTransfer(host)),
    );
    // Three pages take the program and its check a while.
    Future<void> shown(String page) async {
      for (var i = 0; i < 600 && !shows(find.text(page)); i++) {
        await tester.runAsync(
          () => Future<void>.delayed(const Duration(milliseconds: 25)),
        );
        await tester.pump(const Duration(milliseconds: 200));
      }
      expect(find.text(page), findsOneWidget);
    }

    await tester.tap(byKey('example-0'));
    await tester.pump();
    await tester.tap(byKey('send'));
    await shown('Halaman 1 dari 3');
    await say(tester, 'es teh biasa jadi 6rb');
    await shown('Halaman 2 dari 3');
    // Until the pictures of both versions are here.
    await until(tester, () => pageOf(tester) != null);
    for (var i = 0; i < 40; i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 25)),
      );
      await tester.pump(const Duration(milliseconds: 200));
    }
    await tester.pumpWidget(const SizedBox());
  });

  // Fault: a name that an archive made on Windows left behind.
  testWidgets('a list with a backslash in its file name becomes a page', (
    tester,
  ) async {
    final odd = File(bakery).copySync('${tempDir().path}/2026\\bakery.csv');
    final host = Program().host();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['id-ID'],
      host: host,
      ports: Ports(files: Picks([odd.path]), transfer: HostTransfer(host)),
    );
    await tester.tap(byKey('example-0'));
    await tester.pump();
    await tester.tap(byKey('send'));
    await until(tester, () => pageOf(tester) != null);
    await tester.pumpWidget(const SizedBox());
  });

  // Use: a person watches while Sandy works on the file they sent.
  testWidgets('while Sandy works, the request is a bubble and one line', (
    tester,
  ) async {
    final transfer = ManualTransfer();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['id-ID'],
      host: FakeHost(),
      ports: Ports(
        files: FixtureFiles([const IncomingFile('warung.csv', 300, '/w')]),
        transfer: transfer,
      ),
    );
    await tester.tap(byKey('add'));
    await tester.pump();
    await say(tester, 'Buatkan PDF menu');
    expect(find.text('warung.csv'), findsOneWidget);
    expect(find.text('Buatkan PDF menu'), findsOneWidget);
    expect(find.text('Sandy sedang mengerjakan'), findsOneWidget);
    expect(find.byKey(const Key('stop')), findsOneWidget);
    expect(find.textContaining('%'), findsNothing);
    expect(find.text('Ubah'), findsNothing);
    // A copy that takes long says how far it is.
    await tester.pump(const Duration(seconds: 1));
    expect(find.textContaining('0%'), findsOneWidget);
    await tester.tap(byKey('stop'));
    await tester.pump();
    expect(transfer.cancelled, hasLength(1));
    expect(find.text('Sandy sedang mengerjakan'), findsNothing);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('a request stays on the screen exactly once from Send to the '
      'answer', (tester) async {
    final host = FakeHost();
    final store = DraftStore(tempDir());
    await pumpApp(tester, store, host: host);
    void once(String when) =>
        expect(find.text('Make it neat'), findsOneWidget, reason: when);
    await say(tester, 'Make it neat');
    once('on its way');
    expect(host.sent, hasLength(1));
    host.receipt.complete(
      SentReply(host.sent.single['commandId']! as String, 'm1'),
    );
    await tester.pump();
    once('taken, not yet shown');
    host.show(messages: [message('m1', 'Make it neat')]);
    await tester.pump();
    once('in the chat');
    expect(store.outbox(), isEmpty);
    host.show(
      messages: [message('m1', 'Make it neat')],
      results: [card('m1')],
      work: [work('m1', 'finished')],
    );
    await tester.pump();
    once('answered');
  });

  testWidgets('a request written while the program is away goes when it is '
      'back', (tester) async {
    final program = Program()..away = true;
    final host = program.host();
    final store = DraftStore(tempDir());
    await pumpApp(tester, store, host: host);
    await say(tester, 'Halo');
    await until(tester, () => shows(find.textContaining('Try again')));
    expect(store.outbox(), hasLength(1));
    program.away = false;
    await until(tester, () => shows(byKey('reply')));
    expect(find.text('Halo'), findsOneWidget);
    expect(store.outbox(), isEmpty);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('each reply code has a sentence in both languages and no code '
      'word on the screen', (tester) async {
    // What the program answers, and the words a person reads in each language.
    const answers = <(Map<String, Object?>, String, String)>[
      ({'code': 'needs_file'}, 'price list file', 'file daftar harga'),
      (
        {'code': 'cannot_do_yet', 'can': <String>[]},
        'Start with the file of your list',
        'Mulai dengan file daftar Anda',
      ),
      ({'code': 'one_file_only'}, 'one file at a time', 'satu file saja'),
      (
        {
          'code': 'file_unclear',
          'name': 'notes.txt',
          'reason': 'unsupported_format',
        },
        'could not read notes.txt',
        'notes.txt belum bisa dibaca',
      ),
      (
        {
          'code': 'file_unclear',
          'name': 'spending.csv',
          'reason': 'total_in_file',
          'stated': 'Rp90.000',
          'sum': 'Rp75.000',
        },
        'The total in your file is Rp90.000, but its lines add up to Rp75.000',
        'Total di file Anda Rp90.000, tetapi baris-barisnya berjumlah Rp75.000',
      ),
      (
        {
          'code': 'file_unclear',
          'name': 'spending.csv',
          'reason': 'no_line_totals',
        },
        'has no total for each line',
        'tidak ada total per baris',
      ),
      // Use: a menu copied from a chat app.
      (
        {
          'code': 'file_unclear',
          'name': 'warung.csv',
          'reason': 'unprintable_name',
          'item': 'nasi goreng \u{1f336}',
        },
        'cannot print a sign in "nasi goreng \u{1f336}"',
        'belum bisa mencetak tanda di "nasi goreng \u{1f336}"',
      ),
      (
        {
          'code': 'file_unclear',
          'name': 'spending.csv',
          'reason': 'several_months',
        },
        'may cover more than one month',
        'mungkin lebih dari satu bulan',
      ),
      ({'code': 'list_stopped'}, 'You stopped that list', 'Anda hentikan'),
      (
        {'code': 'what_to_do', 'name': 'shop.csv'},
        'What should I do with shop.csv?',
        'Mau diapakan shop.csv?',
      ),
      (
        {'code': 'already', 'name': 'es teh', 'amount': 'Rp8.000'},
        'es teh is already Rp8.000. Nothing was changed.',
        'es teh sudah Rp8.000. Tidak ada yang diubah.',
      ),
      // Use: the menu is asked for again, or words Sandy does not know follow.
      (
        {'code': 'already_made', 'name': 'warung.csv'},
        'The list from warung.csv is already made',
        'Daftar dari warung.csv sudah jadi',
      ),
      (
        {'code': 'still_asking'},
        'still waiting for your answer',
        'masih menunggu jawaban Anda',
      ),
      (
        {'code': 'cannot_do_yet', 'can': <String>[], 'name': 'warung.csv'},
        'Sandy cannot do that yet.',
        'Itu belum bisa Sandy kerjakan.',
      ),
      ({'code': 'something_new'}, 'Update Sandy', 'Perbarui Sandy'),
      // Last, because only the newest message offers its files.
      (
        {
          'code': 'which_file',
          'choices': [
            {
              'resultId': 'res_1',
              'version': '1',
              'title': 'Cakes',
              'name': 'cakes.csv',
            },
          ],
        },
        'Which file do you mean?',
        'File yang mana maksud Anda?',
      ),
    ];
    for (final language in ['en-US', 'id-ID']) {
      final host = FakeHost();
      await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: [language],
        host: host,
        size: const Size(1000, 4000),
      );
      host.show(
        messages: [
          for (var i = 0; i < answers.length; i++) message('m$i', 'Please'),
        ],
        replies: [
          for (final (i, (reply, _, _)) in answers.indexed)
            {...reply, 'messageId': 'm$i', 'scripted': true},
        ],
      );
      await tester.pumpAndSettle();
      final sentences = tester
          .widgetList<Text>(find.byKey(const Key('reply')))
          .map((text) => text.data!)
          .toList();
      expect(sentences, hasLength(answers.length), reason: language);
      for (final (_, english, indonesian) in answers) {
        final words = language == 'en-US' ? english : indonesian;
        expect(
          sentences.where(
            (sentence) => words.endsWith('.')
                ? sentence.endsWith(words)
                : sentence.contains(words),
          ),
          hasLength(1),
          reason: '$language: $words in $sentences',
        );
      }
      final shown = tester
          .widgetList<Text>(find.byType(Text))
          .map((text) => text.data ?? '')
          .join('\n');
      expect(shown, isNot(matches(RegExp('[a-z]_[a-z]'))), reason: language);
      expect(find.textContaining('Cakes'), findsOneWidget);
    }
  });

  // Fault: next week's list is sent under the same file name.
  testWidgets('two lists under one name can be told apart, and one press is '
      'taken once', (tester) async {
    final host = FakeHost();
    await pumpApp(tester, DraftStore(tempDir()), host: host);
    host.show(
      messages: [message('m1', 'Raise banana bread 5,000')],
      replies: [
        {
          'messageId': 'm1',
          'code': 'which_file',
          'scripted': true,
          'choices': [
            for (final id in ['res_new', 'res_old'])
              {
                'resultId': id,
                'version': '1',
                'title': 'Bakery',
                'name': 'bakery.csv',
              },
          ],
        },
      ],
    );
    await tester.pumpAndSettle();
    expect(find.text('Bakery, bakery.csv (older)'), findsOneWidget);
    await tester.tap(find.text('Bakery, bakery.csv (newest)'));
    await tester.pump();
    expect(find.textContaining('(older)'), findsNothing);
    expect(find.textContaining('(newest)'), findsNothing);
    expect(host.sent, hasLength(1));
  });

  // Use: a person looks what else Sandy could do.
  testWidgets('what cannot be done yet does not wait for a connection', (
    tester,
  ) async {
    await pumpApp(tester, DraftStore(tempDir()), host: FakeHost());
    await tester.tap(byKey('add'));
    await tester.pumpAndSettle();
    await tester.enterText(byKey('menu-search'), 'sched');
    await tester.pumpAndSettle();
    expect(find.text('When your computer is connected'), findsNothing);
    expect(find.textContaining('Schedule'), findsNothing);
    expect(find.textContaining('Soon'), findsNothing);
  });

  testWidgets('a result that is not checked never shows the green line', (
    tester,
  ) async {
    for (final state in ['incomplete', 'outdated', 'changed_outside']) {
      final host = FakeHost();
      await pumpApp(tester, DraftStore(tempDir()), host: host);
      host.show(
        messages: [message('m1', 'Please')],
        results: [card('m1', state: state)],
      );
      await tester.pumpAndSettle();
      expect(find.byType(ResultSheet), findsOneWidget, reason: state);
      expect(find.byIcon(Icons.check_circle), findsNothing, reason: state);
      expect(find.textContaining('numbers match'), findsNothing);
      expect(find.textContaining('Done.'), findsNothing, reason: state);
    }
  });

  testWidgets('the running line appears before the result', (tester) async {
    final host = FakeHost();
    await pumpApp(tester, DraftStore(tempDir()), host: host);
    await say(tester, 'Please');
    final running = find.text('Sandy is working on it');
    expect(running, findsOneWidget, reason: 'at once after Send');
    expect(host.sent, hasLength(1));
    host.receipt.complete(
      SentReply(host.sent.single['commandId']! as String, 'm1'),
    );
    await tester.pump();
    host.show(messages: [message('m1', 'Please')]);
    await tester.pump();
    expect(running, findsOneWidget);
    expect(find.byType(ResultSheet), findsNothing);
    host.show(
      messages: [message('m1', 'Please')],
      work: [work('m1', 'running')],
    );
    await tester.pump();
    expect(running, findsOneWidget);
    expect(byKey('stop'), findsOneWidget);
    host.show(
      messages: [message('m1', 'Please')],
      work: [work('m1', 'finished')],
      results: [card('m1')],
    );
    await tester.pump();
    expect(running, findsNothing);
    expect(find.byType(ResultSheet), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('the picture of the page belongs to the version of the card', (
    tester,
  ) async {
    final host = FakeHost()
      ..picture = (_, version) =>
          Uint8List.fromList([...onePixel, int.parse(version! as String)]);
    await pumpApp(tester, DraftStore(tempDir()), host: host);
    host.show(messages: [message('m1', 'Please')], results: [card('m1')]);
    await tester.pumpAndSettle();
    expect(pageOf(tester)?.last, 1);
    // While the next one is made, the old card stays and says so.
    host.show(
      messages: [message('m1', 'Please'), message('m2', 'Change it')],
      results: [card('m1')],
      work: [
        {...work('m1', 'running'), 'workId': card('m1')['outcomeId']},
      ],
    );
    await tester.pump();
    await tester.pump();
    expect(find.byType(ResultSheet), findsOneWidget);
    expect(find.text('A new version is being made'), findsOneWidget);
    host.show(
      messages: [message('m1', 'Please'), message('m2', 'Change it')],
      results: [
        card('m2', version: '2', older: ['1']),
      ],
    );
    await tester.pumpAndSettle();
    expect(find.byType(ResultSheet), findsOneWidget);
    expect(find.text('A new version is being made'), findsNothing);
    expect(pageOf(tester)?.last, 2);
  });

  testWidgets('one change gives a new card with the new amount, and the older '
      'version opens with its own bytes', (tester) async {
    final host = Program().host();
    final opened = <(String, Uint8List)>[];
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      ports: Ports(
        files: Picks([bakery]),
        transfer: HostTransfer(host),
        open: (title, version, bytes) async => opened.add((version, bytes)),
      ),
      // Both cards on the screen at once.
      size: const Size(1000, 2000),
    );
    await tester.tap(byKey('example-0'));
    await tester.pump();
    await tester.tap(byKey('send'));
    await until(tester, () => pageOf(tester) != null);
    await tester.tap(byKey('open-result'));
    await until(tester, () => opened.length == 1);

    await tester.tap(byKey('revise-result'));
    await tester.pump();
    expect(find.text('Changing: Bakery'), findsOneWidget);
    expect(find.text('What should change?'), findsOneWidget);
    await tester.tap(byKey('cancel-about'));
    await tester.pump();
    expect(find.text('Changing: Bakery'), findsNothing);
    await tester.tap(byKey('revise-result'));
    await tester.pump();
    await say(tester, 'Change banana bread to 48,000');
    await until(
      tester,
      () => shows(find.textContaining('banana bread is now Rp48.000')),
    );
    // Which file was meant stands on the message it was sent with.
    expect(find.text('Changing: Bakery'), findsOneWidget);
    expect(find.byType(ResultSheet), findsOneWidget);
    await tester.tap(byKey('open-result'));
    await until(tester, () => opened.length == 2);
    expect(opened.last.$1, '2');
    expect(opened.last.$2, isNot(opened.first.$2));

    await tester.tap(byKey('previous-version'));
    await tester.pumpAndSettle();
    await tester.tap(
      find.descendant(
        of: find.byType(ResultHistory),
        matching: byKey('open-result'),
      ),
    );
    await until(tester, () => opened.length == 3);
    expect(opened.last.$1, '1');
    expect(opened.last.$2, opened.first.$2);
    await leave(tester);
  });

  testWidgets('two items with one name ask which, and one press finishes the '
      'change', (tester) async {
    final host = Program().host();
    final breads = File('${tempDir().path}/breads.csv')
      ..writeAsStringSync(
        'product,price (Rp)\nbread,30000\nbread,45000\nrolls,18000\n',
      );
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      ports: Ports(files: Picks([breads.path]), transfer: HostTransfer(host)),
      size: const Size(1000, 1400),
    );
    await tester.tap(byKey('example-0'));
    await tester.pump();
    await tester.tap(byKey('send'));
    await until(tester, () => pageOf(tester) != null);
    await say(tester, 'Change bread to 48,000');
    await until(tester, () => shows(find.byType(QuestionCard)));
    expect(find.text('bread, Rp30.000'), findsOneWidget);
    expect(find.text('bread, Rp45.000'), findsOneWidget);
    expect(find.textContaining('line'), findsNothing);
    await tester.tap(find.text('bread, Rp45.000'));
    await tester.pump();
    await until(
      tester,
      () => shows(find.textContaining('bread is now Rp48.000, was Rp45.000')),
    );
    expect(find.byType(QuestionCard), findsNothing);
    await leave(tester);
  });

  testWidgets('an answer given long after the question is sent with what the '
      'program says now', (tester) async {
    final host = FakeHost();
    await pumpApp(tester, DraftStore(tempDir()), host: host);
    Map<String, Object?> waiting(String scope) => {
      ...work('m1', 'waiting'),
      'scopeRef': scope,
    };
    host
      ..workNow = [waiting('scope_new')]
      ..show(
        messages: [message('m1', 'Please')],
        work: [waiting('scope_old')],
        questions: [
          {
            'questionId': 'q1',
            'workId': 'work',
            'messageId': 'm1',
            'body': 'duplicate_name',
            'detail': {
              'code': 'duplicate_name',
              'named': 'bread',
              'choices': [
                {
                  'choiceId': 'c1',
                  'name': 'bread',
                  'row': 1,
                  'amount': 'Rp30.000',
                  'change': {'kind': 'text_choice', 'text': 'bread #1'},
                },
              ],
            },
          },
        ],
      );
    await tester.pumpAndSettle();
    await tester.tap(byKey('choice-c1'));
    await tester.pump();
    expect(host.sent, hasLength(1));
    expect(host.sent.single['scopeRef'], 'scope_new');
  });

  // Use: a list with the same item twice at the same price.
  testWidgets('two items that read the same are told apart by which comes '
      'first', (tester) async {
    final host = FakeHost();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      languages: ['id-ID'],
      host: host,
    );
    host.show(
      messages: [message('m1', 'es teh jadi 6rb')],
      work: [work('m1', 'waiting')],
      questions: [
        {
          'questionId': 'q1',
          'workId': 'work',
          'messageId': 'm1',
          'body': 'duplicate_name',
          'detail': {
            'code': 'duplicate_name',
            'named': 'es teh',
            'choices': [
              for (final row in [1, 2])
                {
                  'choiceId': 'c$row',
                  'name': 'Es teh',
                  'row': row,
                  'amount': 'Rp5.000',
                  'change': {'kind': 'text_choice', 'text': 'es teh #$row'},
                },
            ],
          },
        },
      ],
    );
    await tester.pumpAndSettle();
    expect(find.text('Es teh yang pertama'), findsOneWidget);
    expect(find.text('Es teh yang kedua'), findsOneWidget);
  });

  // Use: the list is asked for again while a question waits.
  testWidgets('an open question stays under what is written after it', (
    tester,
  ) async {
    final host = FakeHost();
    await pumpApp(tester, DraftStore(tempDir()), host: host);
    host.show(
      messages: [
        message('m1', 'Make the menu PDF'),
        message('m2', 'Make the menu PDF again'),
      ],
      work: [work('m1', 'waiting')],
      replies: [
        {'messageId': 'm2', 'code': 'still_asking', 'scripted': true},
      ],
      questions: [
        {
          'questionId': 'q1',
          'workId': 'work',
          'messageId': 'm1',
          'body': 'missing_product',
          'detail': {'code': 'missing_product', 'named': 'bakso'},
        },
      ],
    );
    await tester.pumpAndSettle();
    expect(
      tester.getTopLeft(find.byType(QuestionCard)).dy,
      greaterThan(tester.getTopLeft(byKey('reply')).dy),
    );
  });

  testWidgets('a running change can be stopped and taken up again', (
    tester,
  ) async {
    final host = FakeHost();
    await pumpApp(tester, DraftStore(tempDir()), host: host);
    void show(String state) => host.show(
      messages: [message('m1', 'Please')],
      work: [work('m1', state)],
    );
    show('running');
    await tester.pump();
    await tester.pump();
    await tester.tap(byKey('stop'));
    await tester.pump();
    expect(host.sent, hasLength(1));
    expect(host.sent.single['control'], 'pause');
    show('paused');
    await tester.pump();
    await tester.pump();
    expect(find.text('Stopped'), findsOneWidget);
    await tester.tap(byKey('resume'));
    await tester.pump();
    expect(host.sent.last['control'], 'resume');
    await tester.pumpWidget(const SizedBox());
  });

  test('a lost reply is recovered by its command id and nothing is sent '
      'twice', () async {
    final host = LosesReply(Program().host());
    final request =
        (ComposerDraft(draftId: 'd1')..content = const Content('Hi')).freeze(
          commandId: 'c1',
          authorityGeneration: localAuthority,
          clientMessageId: 'm1',
        );
    expect(await submit(host, request), isA<SentReply>());
    expect(host.asked, ['SubmitMessage', 'GetReceipt']);
    final now = await host.exchange(getGeneral);
    expect((now as OverviewReply).messages, hasLength(1));
  });
}
