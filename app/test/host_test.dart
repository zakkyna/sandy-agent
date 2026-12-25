import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/computer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/host.dart';
import 'package:sandy/launcher.dart';
import 'package:sandy/ports.dart';

import 'support.dart';

/// Answers General once it has been asked to try again.
class DownHost implements HostClient {
  final news = StreamController<HostReply>.broadcast();
  int asked = 0;

  @override
  Stream<HostReply> get updates => news.stream;

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    asked++;
    return const OverviewReply('general', '1');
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

  test('starts the program and reads General', () async {
    final host = app();
    expect(
      await host.updates.first,
      isA<OverviewReply>().having((r) => r.viewRef, 'view', 'general'),
    );
    expect(await host.exchange(getGeneral), isA<OverviewReply>());
  });

  test('a second app uses the same program', () async {
    expect(await app().exchange(getGeneral), isA<OverviewReply>());
    final first = running();
    expect(await app().exchange(getGeneral), isA<OverviewReply>());
    expect(running(), first);
  });

  test(
    'a killed program is started again and the next request answers',
    () async {
      final host = app();
      expect(await host.exchange(getGeneral), isA<OverviewReply>());
      final first = running();
      Process.killPid(first, ProcessSignal.sigkill);
      // Until the app has heard that the connection is gone.
      await Future<void>.delayed(const Duration(milliseconds: 500));
      expect(await host.exchange(getGeneral), isA<OverviewReply>());
      expect(running(), isNot(first));
    },
  );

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
          '{"protocol":{"major":1,"minor":0},"status":"ok","view":{"viewRef":'
          '"general","revision":"1","results":[],"questions":[],"work":[]}}',
        );
        await client.close();
      }),
    );
    await expectLater(
      SocketHost(() async => path).exchange(getGeneral),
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

  test('a program that cannot start is told to the screen', () async {
    final host = SocketHost(
      () async => throw const ProcessException('sandy-host', []),
    );
    expect(await host.updates.first, isA<UnreachableReply>());
  });

  testWidgets('the screen says that the helper did not start and tries again', (
    tester,
  ) async {
    for (final (language, sentence, again) in [
      (
        'en-US',
        'Sandy could not start its helper. Press Try again.',
        'Try again',
      ),
      (
        'id-ID',
        'Sandy gagal menyalakan program pembantunya. Tekan Coba lagi.',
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
}
