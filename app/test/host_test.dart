import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/computer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/host.dart';
import 'package:sandy/launcher.dart';
import 'package:sandy/outbox.dart';
import 'package:sandy/ports.dart';

import 'batch_data.dart';
import 'support.dart';

/// Answers General once it has been asked to try again.
class DownHost implements HostClient {
  /// Why a request that is sent finds no program, when set.
  NoHelper? gone;

  final news = StreamController<HostReply>.broadcast();
  int asked = 0;

  /// The words of what arrived, in the order it did.
  final got = <Object?>[];

  @override
  Stream<HostReply> get updates => news.stream;

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    asked++;
    final operation = request['operation'];
    if (gone case final why?
        when operation == 'SubmitMessage' || operation == 'GetReceipt') {
      news.add(UnreachableReply(why));
      throw const NotSent();
    }
    if (operation == 'SubmitMessage') {
      final part = (request['parts']! as List).single as Map;
      got.add(part['text']);
      return SentReply(request['commandId']! as String, 'm${got.length}');
    }
    return const ChatReply('1');
  }
}

void main() {
  // These run the real program, which SANDY_HOST names. A socket path has to be
  // short, which the usual temporary directory is not.
  late Directory dir;
  int running() =>
      (jsonDecode(File('${dir.path}/workspace/host.lock').readAsStringSync())
              as Map)['pid']
          as int;
  SocketHost app() => SocketHost(
    () => launchHost(
      Directory('${dir.path}/workspace'),
      Directory('${dir.path}/run'),
    ),
  );
  setUp(() => dir = Directory('/tmp').createTempSync('sandy'));
  tearDown(() {
    if (File('${dir.path}/workspace/host.lock').existsSync()) {
      Process.killPid(running());
    }
    dir.deleteSync(recursive: true);
  });

  Matcher answered() => isA<ChatReply>();

  // Use: the person opens the app and the chat is there.
  test('starts the program and asks for General', () async {
    expect(await app().exchange(getChat), answered());
  });

  // Use: the answer appears while the person waits for it.
  test('the chat is asked for again and told only when it changed', () async {
    final path = '${dir.path}/chat.sock';
    final server = await ServerSocket.bind(
      InternetAddress(path, type: InternetAddressType.unix),
      0,
    );
    addTearDown(server.close);
    var asked = 0;
    server.listen(
      (client) => client
          .cast<List<int>>()
          .transform(utf8.decoder)
          .transform(const LineSplitter())
          .listen((line) {
            expect(jsonDecode(line), getChat);
            final running = ++asked < 3;
            client.write(
              '${jsonEncode({
                'protocol': {'major': 1, 'minor': 0},
                'status': 'ok',
                'chat': {
                  'channelId': 'general',
                  'revision': running ? '1' : '2',
                  'brain': {'state': 'ready', 'with': 'test'},
                  'turns': [
                    {
                      'messageId': 'm1',
                      'parts': <Object?>[],
                      'work': {'workId': 'w', 'state': running ? 'running' : 'finished', 'revision': '1'},
                    },
                  ],
                },
              })}\n',
            );
          }),
    );
    final told = await SocketHost(() async => path).updates
        .take(2)
        .cast<ChatReply>()
        .toList()
        .timeout(const Duration(seconds: 5));
    expect(told.map((r) => r.revision), ['1', '2']);
  });

  // Fault: from the third look on 27 December 2026. After two lost
  // connections an unchanged chat was not told and kept messages did not go.
  test('an unchanged chat is told after two connections drop', () async {
    final path = '${dir.path}/drops.sock';
    final server = await ServerSocket.bind(
      InternetAddress(path, type: InternetAddressType.unix),
      0,
    );
    addTearDown(server.close);
    var connections = 0;
    server.listen((client) {
      final number = ++connections;
      client
          .cast<List<int>>()
          .transform(utf8.decoder)
          .transform(const LineSplitter())
          .listen((_) {
            if (number == 2 || number == 3) {
              client.destroy();
            } else {
              client.write(
                '${jsonEncode({
                  'protocol': {'major': 1, 'minor': 0},
                  'status': 'ok',
                  'chat': {
                    'channelId': 'general',
                    'revision': '1',
                    'brain': {'state': 'ready', 'with': 'test'},
                    'turns': <Object?>[],
                  },
                })}\n',
              );
              if (number == 1) {
                Future<void>.delayed(
                  const Duration(milliseconds: 50),
                  client.destroy,
                );
              }
            }
          });
    });
    final told = await SocketHost(() async => path).updates
        .take(2)
        .cast<ChatReply>()
        .toList()
        .timeout(const Duration(seconds: 12));
    expect(told.map((r) => r.revision), ['1', '1']);
    expect(connections, greaterThanOrEqualTo(4));
  });

  // Use: a person reads along while the answer is written.
  test('words that arrive are asked for often and told at once', () async {
    final path = '${dir.path}/words.sock';
    final server = await ServerSocket.bind(
      InternetAddress(path, type: InternetAddressType.unix),
      0,
    );
    addTearDown(server.close);
    const words = ['Jadwal', 'Jadwal ronda', 'Jadwal ronda sudah jadi'];
    final asked = <DateTime>[];
    server.listen(
      (client) => client
          .cast<List<int>>()
          .transform(utf8.decoder)
          .transform(const LineSplitter())
          .listen((_) {
            asked.add(DateTime.now());
            // The words alone move on: nothing of them is stored.
            client.write(
              '${jsonEncode({
                'protocol': {'major': 1, 'minor': 0},
                'status': 'ok',
                'chat': {
                  'channelId': 'general',
                  'revision': '1',
                  'brain': {'state': 'ready', 'with': 'test'},
                  'turns': [
                    {
                      'messageId': 'm1',
                      'parts': <Object?>[],
                      'work': {'workId': 'w', 'state': 'running', 'revision': '1', 'writing': words[asked.length.clamp(1, 3) - 1]},
                    },
                  ],
                },
              })}\n',
            );
          }),
    );
    final told = await SocketHost(() async => path).updates
        .take(3)
        .cast<ChatReply>()
        .toList()
        .timeout(const Duration(seconds: 5));
    expect([for (final chat in told) chat.turns.single.work!.writing], words);
    expect(
      asked[2].difference(asked[0]),
      lessThan(const Duration(milliseconds: 700)),
    );
  });

  // Use: an answer was stopped yesterday. Its words are still shown, and they
  // must not keep the program asked five times a second.
  test('words of a stopped job are not asked for again soon', () async {
    final path = '${dir.path}/stopped.sock';
    final server = await ServerSocket.bind(
      InternetAddress(path, type: InternetAddressType.unix),
      0,
    );
    addTearDown(server.close);
    var asked = 0;
    server.listen(
      (client) => client
          .cast<List<int>>()
          .transform(utf8.decoder)
          .transform(const LineSplitter())
          .listen((_) {
            asked++;
            client.write(
              '${jsonEncode({
                'protocol': {'major': 1, 'minor': 0},
                'status': 'ok',
                'chat': {
                  'channelId': 'general',
                  'revision': '1',
                  'brain': {'state': 'ready', 'with': 'test'},
                  'turns': [
                    {
                      'messageId': 'm1',
                      'parts': <Object?>[],
                      'work': {'workId': 'w', 'state': 'stopped', 'revision': '2', 'writing': 'Jadwal'},
                    },
                  ],
                },
              })}\n',
            );
          }),
    );
    final heard = SocketHost(() async => path).updates.listen((_) {});
    addTearDown(heard.cancel);
    await Future<void>.delayed(const Duration(seconds: 1));
    expect(asked, 1);
  });

  // Use: the app is opened while its program is already running.
  test('a second app uses the same program', () async {
    expect(await app().exchange(getChat), answered());
    final first = running();
    expect(await app().exchange(getChat), answered());
    expect(running(), first);
  });

  // Fault: the program is killed while the app is open.
  test(
    'a killed program is started again and the next request answers',
    () async {
      final host = app();
      expect(await host.exchange(getChat), answered());
      final first = running();
      Process.killPid(first, ProcessSignal.sigkill);
      // Until the app has heard that the connection is gone.
      await Future<void>.delayed(const Duration(milliseconds: 500));
      expect(await host.exchange(getChat), answered());
      expect(running(), isNot(first));
    },
  );

  // Fault: the program stops in the middle of a reply.
  test('a reply that ends in the middle is an error, never success', () async {
    final path = '${dir.path}/cut.sock';
    final server = await ServerSocket.bind(
      InternetAddress(path, type: InternetAddressType.unix),
      0,
    );
    addTearDown(server.close);
    server.listen(
      (client) => client.first.then((_) async {
        // Everything but the end of the line.
        client.write(
          '{"protocol":{"major":1,"minor":0},"status":"ok","chat":{"revision":'
          '"1","brain":{"state":"missing"},"turns":[]}}',
        );
        await client.close();
      }),
    );
    await expectLater(
      SocketHost(() async => path).exchange(getChat),
      throwsA(isA<SocketException>()),
    );
  });

  /// The last news of a copy of [bytes] under [name], or null when it never
  /// ends.
  Future<TransferUpdate?> copy(
    HostClient host,
    String name,
    String bytes, {
    void Function()? meanwhile,
  }) async {
    final file = File('${dir.path}/picked')..writeAsStringSync(bytes);
    final transfer = HostTransfer(host);
    final ended = transfer.updates
        .firstWhere((u) => u.state != 'transferring')
        .then<TransferUpdate?>((u) => u)
        .timeout(const Duration(seconds: 10), onTimeout: () => null);
    transfer.start(
      'a1',
      IncomingFile(name, bytes.length, file.path, id: 'i1', version: '1'),
    );
    meanwhile?.call();
    return ended;
  }

  // Fault: the program stops before it says where it listens, as with a full
  // disk, and works again later.
  test('a copy goes on when the program can start again', () async {
    final state = Directory('${dir.path}/workspace/state')
      ..createSync(recursive: true);
    Process.runSync('chmod', ['700', '${dir.path}/workspace']);
    Process.runSync('chmod', ['755', state.path]);
    final end = await copy(
      app(),
      'harga.csv',
      'kopi Rp1000\n',
      meanwhile: () => Timer(
        const Duration(seconds: 2),
        () => Process.runSync('chmod', ['700', state.path]),
      ),
    );
    expect(end?.state, 'available');
  });

  // Fault: the wrong file, saved before anything was written in it.
  test('an empty file is called empty', () async {
    final end = await copy(app(), 'harga.csv', '');
    expect((end?.state, end?.detail), ('failed', 'empty'));
  });

  // Fault: a name that an archive made on Windows left behind.
  test('a file with a backslash in its name is copied', () async {
    final end = await copy(app(), '2026\\harga.csv', 'kopi Rp1000\n');
    expect(end?.state, 'available');
  });

  // Fault: the program cannot be started.
  test('a program that cannot start is told to the screen', () async {
    final host = SocketHost(
      () async => throw const ProcessException('sandy-host', []),
    );
    expect(await host.updates.first, isA<UnreachableReply>());
  });

  // Fault: the program cannot be started, and the person tries again.
  testWidgets('the screen says that the helper did not start and tries again', (
    tester,
  ) async {
    for (final (language, sentence, again) in [
      (
        'en-US',
        'Sandy could not start its helper. Your chats are still on this Mac. Press Try again.',
        'Try again',
      ),
      (
        'id-ID',
        'Sandy gagal menyalakan program pembantunya. Percakapan Anda tetap ada di Mac ini. Tekan Coba lagi.',
        'Coba lagi',
      ),
    ]) {
      final host = DownHost();
      await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: [language],
        host: host,
      );
      host.news.add(const UnreachableReply());
      await tester.pumpAndSettle();
      expect(find.text(sentence), findsOneWidget);
      await tester.enterText(find.byKey(const Key('composer')), 'Hello');
      await tester.tap(find.text(again));
      await tester.pumpAndSettle();
      expect(host.asked, 1);
      expect(find.text(sentence), findsNothing);
      expect(find.text('Hello'), findsOneWidget);
    }
  });

  // Fault: a person opens an older Sandy on chats that a newer one wrote.
  test('chats of a newer Sandy are told to the screen', () async {
    await app().exchange(getChat);
    final added = Process.runSync('sqlite3', [
      '${dir.path}/workspace/state/workspace.db',
      "INSERT INTO schema_migrations VALUES(1000,'1000-later.sql','x',0)",
    ]);
    expect(added.exitCode, 0, reason: '${added.stderr}');
    Process.killPid(running());
    // Until the program that opened them before has let go.
    final news = await app().updates
        .firstWhere(
          (r) => r is UnreachableReply && r.why == NoHelper.newerChats,
        )
        .timeout(const Duration(seconds: 15));
    expect(news, isA<UnreachableReply>());
    // A program that could not start names nothing to stop.
    File('${dir.path}/workspace/host.lock').deleteSync();
  });

  // Fault: the same, as the person reads it.
  testWidgets('the screen says to open the newest Sandy', (tester) async {
    for (final (language, sentence) in [
      (
        'en-US',
        'These chats were last used with a newer Sandy. Open the newest one.',
      ),
      (
        'id-ID',
        'Percakapan ini terakhir dipakai dengan Sandy yang lebih baru. Buka Sandy yang terbaru.',
      ),
    ]) {
      final host = DownHost();
      await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: [language],
        host: host,
      );
      host.news.add(const UnreachableReply(NoHelper.newerChats));
      await tester.pumpAndSettle();
      expect(find.text(sentence), findsOneWidget);
    }
  });

  // Fault: the helper stops starting, and the next try finds why: a newer Sandy
  // wrote the chats meanwhile.
  testWidgets('the sentence changes when the reason does', (tester) async {
    final host = DownHost();
    await pumpApp(tester, DraftStore(tempDir()), host: host);
    host.news.add(const UnreachableReply());
    await tester.pumpAndSettle();
    host.news.add(const UnreachableReply(NoHelper.newerChats));
    await tester.pumpAndSettle();
    expect(find.textContaining('newer Sandy'), findsOneWidget);
    expect(find.textContaining('could not start'), findsNothing);
  });

  // Fault: an older Sandy on newer chats, or a Sandy moved to the Bin while its
  // window is open. Nothing can arrive, and pressing again cannot help.
  // Fault: from the third look on 27 December 2026. Plain kept messages
  // should still say they go when Sandy is back.
  testWidgets('what is typed where nothing can arrive is said to be kept', (
    tester,
  ) async {
    for (final (why, language, sentence, kept) in [
      (
        NoHelper.newerChats,
        'en-US',
        'These chats were last used with a newer Sandy. Open the newest one.',
        'Kept on this Mac. It goes when Sandy is back',
      ),
      (
        NoHelper.newerChats,
        'id-ID',
        'Percakapan ini terakhir dipakai dengan Sandy yang lebih baru. Buka Sandy yang terbaru.',
        'Disimpan di Mac ini. Terkirim saat Sandy kembali',
      ),
      (
        NoHelper.moved,
        'en-US',
        'Sandy was moved or removed while it was open. Quit Sandy and open it again.',
        'Kept on this Mac. It goes when Sandy is back',
      ),
      (
        NoHelper.moved,
        'id-ID',
        'Sandy dipindahkan atau dihapus saat masih terbuka. Keluar dari Sandy, lalu buka lagi.',
        'Disimpan di Mac ini. Terkirim saat Sandy kembali',
      ),
    ]) {
      final host = DownHost()..gone = why;
      await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: [language],
        host: host,
        onSend: (frozen) => host.exchange(frozen),
      );
      host.news.add(UnreachableReply(why));
      await tester.pumpAndSettle();
      expect(find.text(sentence), findsOneWidget);
      // The first is handed over, the second waits behind it.
      for (final words in ['Thanks', 'Once more']) {
        await tester.enterText(find.byKey(const Key('composer')), words);
        await tester.pump();
        await tester.tap(find.byKey(const Key('send')));
        await tester.pumpAndSettle();
      }
      // The older one stands above the view.
      expect(
        find.text(kept, skipOffstage: false),
        findsNWidgets(2),
        reason: '$why $language',
      );
      for (final status in [
        'Sending',
        'Sedang dikirim',
        'Goes after the request above',
        'Terkirim setelah permintaan di atas',
      ]) {
        expect(find.text(status, skipOffstage: false), findsNothing);
      }
      expect(find.textContaining('arrived', skipOffstage: false), findsNothing);
      expect(find.textContaining('sampai', skipOffstage: false), findsNothing);
      expect(find.text('Try again'), findsNothing);
      expect(find.text('Coba lagi'), findsNothing);
    }
  });

  // Fault: from the third look on 27 December 2026. A later message promised
  // to go although an earlier removed and restored message needed Send.
  testWidgets('a restored request holds the promise behind it', (tester) async {
    for (final (language, kept) in [
      ('en-US', 'Kept on this Mac, not sent yet'),
      ('id-ID', 'Disimpan di Mac ini, belum terkirim'),
    ]) {
      final host = DownHost()..gone = NoHelper.failed;
      final state = await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: [language],
        host: host,
        onSend: host.exchange,
      );
      host.news.add(const UnreachableReply(NoHelper.failed));
      await tester.pumpAndSettle();
      for (final words in ['First', 'Second']) {
        await tester.enterText(find.byKey(const Key('composer')), words);
        await tester.pump();
        await tester.tap(find.byKey(const Key('send')));
        await tester.pumpAndSettle();
      }
      final first = state.outbox.requests.first;
      expect(state.outbox.remove(first.key), isTrue);
      expect(state.outbox.undoRemove(), isTrue);
      await tester.pumpAndSettle();
      expect(find.text(kept, skipOffstage: false), findsOneWidget);
    }
  });

  // Fault: from the third look on 27 December 2026. A message behind a
  // file not copied before closing promised to go when Sandy returned.
  testWidgets('an uncopied file holds the promise after reopening', (
    tester,
  ) async {
    for (final (language, kept) in [
      ('en-US', 'Kept on this Mac, not sent yet'),
      ('id-ID', 'Disimpan di Mac ini, belum terkirim'),
    ]) {
      final dir = tempDir();
      final host = DownHost()..gone = NoHelper.failed;
      final ports = Ports(
        files: FixtureFiles(batch.take(1).toList()),
        transfer: ManualTransfer(),
      );
      await pumpApp(
        tester,
        DraftStore(dir),
        languages: [language],
        host: host,
        onSend: host.exchange,
        ports: ports,
      );
      host.news.add(const UnreachableReply(NoHelper.failed));
      await tester.pumpAndSettle();
      await chooseFiles(tester);
      for (final words in ['First file', 'Second']) {
        await tester.enterText(find.byKey(const Key('composer')), words);
        await tester.pump();
        await tester.tap(find.byKey(const Key('send')));
        await tester.pumpAndSettle();
      }
      await tester.pumpWidget(const SizedBox());
      await pumpApp(
        tester,
        DraftStore(dir),
        languages: [language],
        host: host,
        onSend: host.exchange,
        ports: ports,
      );
      host.news.add(const UnreachableReply(NoHelper.failed));
      await tester.pumpAndSettle();
      expect(find.text(kept, skipOffstage: false), findsOneWidget);
    }
  });

  // Fault: the same with a file. Seen in the second look on 26 December 2026:
  // the screen said that the file was being sent, for ever.
  testWidgets('a file typed where nothing can arrive is kept too', (
    tester,
  ) async {
    for (final (why, language, file, text) in [
      (
        NoHelper.moved,
        'en-US',
        'Kept on this Mac, not sent yet',
        'Kept on this Mac, not sent yet',
      ),
      (
        NoHelper.newerChats,
        'id-ID',
        'Disimpan di Mac ini, belum terkirim',
        'Disimpan di Mac ini, belum terkirim',
      ),
    ]) {
      final host = DownHost()..gone = why;
      await pumpApp(
        tester,
        DraftStore(tempDir()),
        languages: [language],
        host: host,
        onSend: (frozen) => host.exchange(frozen),
        // It never gets further, as with no program to take the file.
        ports: Ports(
          files: FixtureFiles(batch.take(1).toList()),
          transfer: ManualTransfer(),
        ),
      );
      host.news.add(UnreachableReply(why));
      await tester.pumpAndSettle();
      await chooseFiles(tester);
      // The first has a file, the second waits behind it.
      for (final words in ['What is in it?', 'Once more']) {
        await tester.enterText(find.byKey(const Key('composer')), words);
        await tester.pump();
        await tester.tap(find.byKey(const Key('send')));
        await tester.pumpAndSettle();
      }
      // A file that is not copied yet is not promised to go by itself.
      for (final kept in {file, text}) {
        expect(
          find.text(kept, skipOffstage: false),
          findsNWidgets(2),
          reason: '$why $language',
        );
      }
      for (final status in ['Sending', 'Mengirim', '0%', 'Goes when']) {
        expect(
          find.textContaining(status, skipOffstage: false),
          findsNothing,
          reason: status,
        );
      }
      expect(find.textContaining('Terkirim setelah'), findsNothing);
      expect(find.text('Stop', skipOffstage: false), findsNothing);
      expect(find.text('Hentikan', skipOffstage: false), findsNothing);
      expect(find.byType(LinearProgressIndicator), findsNothing);
    }
  });

  // Fault: the second look on 26 December 2026. A file that waited for a helper
  // that was still to start was shown as being copied, with a bar and a Stop.
  testWidgets('no copy of a file goes on while there is no helper', (
    tester,
  ) async {
    final host = DownHost()..gone = NoHelper.failed;
    final transfer = ManualTransfer();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      onSend: (frozen) => host.exchange(frozen),
      ports: Ports(
        files: FixtureFiles(batch.take(1).toList()),
        transfer: transfer,
      ),
    );
    await chooseFiles(tester);
    await tester.enterText(find.byKey(const Key('composer')), 'What is in it?');
    await tester.pump();
    await tester.tap(find.byKey(const Key('send')));
    await tester.pump();
    await tester.pump(const Duration(seconds: 2));
    await tester.pump();
    final goes = [
      find.textContaining('%', skipOffstage: false),
      find.byType(LinearProgressIndicator),
      find.text('Stop', skipOffstage: false),
    ];
    // The copy shows while a helper is there to take it.
    for (final one in goes) {
      expect(one, findsWidgets);
    }
    host.news.add(const UnreachableReply());
    await tester.pump();
    await tester.pump(const Duration(seconds: 2));
    await tester.pump();
    for (final one in goes) {
      expect(one, findsNothing);
    }
  });

  // Fault: the program cannot be started, so nothing typed can leave.
  test('a request that never left is not marked as handed over', () async {
    final host = SocketHost(
      () async => throw const ProcessException('sandy-host', []),
    );
    final store = DraftStore(tempDir());
    final box = Outbox(store, onSend: (frozen) => submit(host, frozen));
    addTearDown(box.dispose);
    box.add({'commandId': 'c', 'clientMessageId': 'm'}, const Content('words'));
    await Future<void>.delayed(const Duration(milliseconds: 100));
    expect((store.outbox().single['local'] as Map)['handed'], isNull);
    expect(box.statusOf(box.requests.single), RequestStatus.saved);
  });

  // Fault: the program cannot be started when something is typed, and can again
  // later.
  testWidgets(
    'what is typed without a helper is kept and goes when it is back',
    (tester) async {
      for (final (language, kept) in [
        ('en-US', 'Kept on this Mac. It goes when Sandy is back'),
        ('id-ID', 'Disimpan di Mac ini. Terkirim saat Sandy kembali'),
      ]) {
        final host = DownHost()..gone = NoHelper.failed;
        await pumpApp(
          tester,
          DraftStore(tempDir()),
          languages: [language],
          host: host,
        );
        host.news.add(const UnreachableReply());
        await tester.pumpAndSettle();
        for (final words in ['Thanks', 'Once more']) {
          await tester.enterText(find.byKey(const Key('composer')), words);
          await tester.pump();
          await tester.tap(find.byKey(const Key('send')));
          await tester.pumpAndSettle();
        }
        expect(
          find.text(kept, skipOffstage: false),
          findsNWidgets(2),
          reason: language,
        );
        // It goes by itself, so there is nothing to press for it.
        expect(find.byKey(const Key('submit-0')), findsNothing);
        expect(
          find.textContaining('arrived', skipOffstage: false),
          findsNothing,
        );
        expect(
          find.textContaining('sampai', skipOffstage: false),
          findsNothing,
        );
        host.gone = null;
        host.news.add(const ChatReply('2'));
        // Sandy's mark for work moves on, so the screen never settles.
        for (var i = 0; i < 5; i++) {
          await tester.pump(const Duration(milliseconds: 100));
        }
        expect(host.got, ['Thanks', 'Once more']);
      }
    },
  );

  // Fault: the app is opened just as the helper ends by itself. The start still
  // finds it, and gives an address that is gone a moment later.
  test('the program is asked for again when its address is gone', () async {
    var asked = 0;
    final real = app();
    final host = SocketHost(
      () async => asked++ == 0 ? '${dir.path}/gone.sock' : await real.launch(),
    );
    expect(await host.exchange(getChat), answered());
    expect(asked, 2);
  });

  // Fault: Sandy is moved while it is open.
  test('a program that is no longer there is said to have moved', () async {
    await expectLater(
      launchHost(
        Directory('${dir.path}/workspace'),
        Directory('${dir.path}/run'),
        '${dir.path}/sandy-host',
      ),
      throwsA(NoHelper.moved),
    );
  });
}
