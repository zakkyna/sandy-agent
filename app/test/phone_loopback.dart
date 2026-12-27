/// Opt-in integration with the Rust phone-loopback test. No production route
/// or profile. See reports/m2-phone.md for the two build and test commands.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/general.dart';
import 'package:sandy/host.dart';
import 'package:sandy/phone.dart';
import 'package:sandy/phone_trial.dart';

import 'support.dart';

typedef _Frame = Map<String, Object?>;
const _wait = Duration(seconds: 12);

/// Standard I/O is only the boundary to the test's in-memory iroh identity.
/// The computer uses its normal private socket. Its address is supplied by
/// the fresh Rust test process, never by the phone or a user's settings.
class _Peer {
  _Peer(this.process) {
    process.stderr.drain<void>();
    const prefix = 'sandy-test ';
    process.stdout
        .transform(utf8.decoder)
        .transform(const LineSplitter())
        .listen(
          (line) {
            if (!line.startsWith(prefix)) return;
            final frame = jsonDecode(line.substring(prefix.length)) as _Frame;
            if (frame['closed'] case final int reason) {
              active!.ended.complete(reason);
            } else {
              frames.add(frame);
              if (frame['receipt'] != null && !delivered.isCompleted) {
                delivered.complete();
              }
            }
          },
          onDone: frames.close,
          onError: frames.addError,
        );
  }
  final Process process;
  final frames = StreamController<_Frame>();
  late final input = StreamIterator(frames.stream);
  final delivered = Completer<void>();
  _Link? active;
  Future<_Frame> next() async {
    if (!await input.moveNext().timeout(_wait)) {
      throw const SocketException('Test peer stopped');
    }
    return input.current;
  }

  Future<SocketHost> owner() async {
    final path = (await next())['owner'] as String;
    return SocketHost(() async => path);
  }

  Future<_Link> link() async {
    final route = await next();
    return active = _Link(this, route['host'] as String, route['port'] as int);
  }

  Future<void> finish() async {
    await process.stdin.close();
    await process.exitCode.timeout(_wait);
    await input.cancel();
  }
}

/// The test sends one command at a time. Rust opens a real iroh stream for
/// each byte sequence. Lose only the reply to the revision, after delivery.
class _Link implements PhoneLink {
  _Link(this.peer, this.host, this.port);
  final _Peer peer;
  @override
  final String host;
  @override
  final int port;
  final ended = Completer<int>();
  final operations = <String>[];
  String? lost;
  @override
  Future<int> get closed => ended.future;
  @override
  Stream<Object?> hello(_Frame request) async* {
    peer.process.stdin.writeln(jsonEncode(request));
    if (request.containsKey('code')) yield await peer.next();
    yield await peer.next();
  }

  @override
  Future<Object?> request(Uint8List bytes) async {
    final request = jsonDecode(utf8.decode(bytes)) as _Frame;
    operations.add(request['operation'] as String);
    peer.process.stdin
      ..add(bytes)
      ..writeln();
    final reply = await peer.next();
    if (request['operation'] == 'SubmitMessage') {
      final receipt = decodeReply(reply) as SentReply;
      expect(receipt.commandId, request['commandId']);
      lost = receipt.commandId;
      throw const SocketException('Simulated loss after acceptance');
    }
    return reply;
  }

  @override
  void close() {
    if (ended.isCompleted) return;
    ended.complete(4);
    peer.process.stdin.writeln();
  }
}

void main() {
  // Owner, U25 / Fault, U16 / Misuse, U11: one revision across process death.
  testWidgets(
    'a Flutter phone revises a real host file, reconnects and loses access',
    (tester) async {
      const binary = String.fromEnvironment('SANDY_PHONE_TEST');
      expect(
        binary,
        isNotEmpty,
        reason: 'Build the opt-in Rust phone test first.',
      );
      final sandbox = tempDir();
      final cache = tempDir();
      final phone = PhoneClient(cache);
      late _Peer peer;
      late _Link first;
      late _Link second;
      late SocketHost restarted;
      late Completer<void> reconnect;
      late Future<void> resumed;
      late String id;
      late String generation;
      late MadeFile original;
      addTearDown(phone.dispose);
      tester.view.physicalSize = const Size(360, 780);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.runAsync(() async {
        peer = _Peer(
          await Process.start(
            binary,
            ['--ignored', '--exact', 'linked::flutter_trial', '--nocapture'],
            includeParentEnvironment: false,
            workingDirectory: sandbox.path,
            environment: {'HOME': sandbox.path, 'TMPDIR': sandbox.path},
          ),
        );
        addTearDown(peer.finish);
        final owner = await peer.owner();
        final desktop = await owner.exchange(getChat) as ChatReply;
        generation = desktop.authorityGeneration;
        final opened = await owner.exchange(
          controlPhones(
            authorityGeneration: generation,
            control: PhoneControl.openCode,
          ),
        ) as PhonesReply;
        peer.process.stdin.writeln('open');
        first = await peer.link();
        final compare = Completer<void>();
        void digits() {
          if (phone.number != null && !compare.isCompleted) compare.complete();
        }

        phone.addListener(digits);
        final ready = phone.connect(
          first,
          invitation: opened.code!,
          name: 'Trial phone',
        );
        await compare.future.timeout(_wait);
        phone.removeListener(digits);
        final asking = (await owner.exchange(getPhones) as PhonesReply).asking!;
        expect(asking.name, 'Trial phone');
        expect(asking.number, phone.number);
        expect(first.operations, isEmpty);
        final confirmed = await owner.exchange(
          controlPhones(
            authorityGeneration: generation,
            control: PhoneControl.confirm,
            askingId: asking.askingId,
          ),
        ) as PhonesReply;
        id = confirmed.devices.single.phoneId;
        await ready;
        expect(phone.state, PhoneState.ready);
        expect(
          phone.chat!.turns.single.messageId,
          desktop.turns.single.messageId,
        );
        original = phone.chat!.turns.single.reply!.files.single;
        expect(original.version, 1);
        expect(
          (await phone.copy(original.fileId))!.readAsStringSync(),
          'Apple',
        );
        await owner.alone(() async {});
        // Keep real process and socket I/O outside the widget test clock.
        reconnect = Completer<void>();
        resumed = reconnect.future.then((_) async {
          restarted = await peer.owner();
          second = await peer.link();
          await phone.connect(second);
        });
      });

      await tester.pumpWidget(
        PhoneTrial(
          phone: phone,
          languages: const ['en'],
          connect: reconnect.complete,
        ),
      );
      await tester.pumpAndSettle();
      expect(
        find.textContaining('Make a list of fruit', findRichText: true),
        findsWidgets,
      );
      const revision = 'Add a pear to the list';
      await tester.enterText(find.byKey(const Key('composer')), revision);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('send')).hitTestable());
      await tester.pump();
      await tester.runAsync(() => peer.delivered.future.timeout(_wait));
      await tester.pump();
      await tester.pump();
      expect(phone.state, PhoneState.offline);
      expect(phone.unconfirmed, isTrue);
      expect(
        first.operations.where((op) => op == 'SubmitMessage'),
        hasLength(1),
      );

      await tester.tap(find.text('Reconnect').hitTestable());
      await tester.runAsync(() => resumed.timeout(_wait));
      await tester.pump();
      expect(phone.state, PhoneState.ready);
      expect(second.operations, ['GetChat', 'GetReceipt']);
      expect(phone.unconfirmed, isFalse);
      expect(find.text('Reconnect'), findsNothing);
      expect(find.textContaining(revision, findRichText: true), findsWidgets);
      await tester.runAsync(() async {
        final desktop = await restarted.exchange(getChat) as ChatReply;
        final history = phone.chat!.turns;
        expect(history, hasLength(2));
        expect(
          history.map((turn) => turn.messageId),
          desktop.turns.map((turn) => turn.messageId),
        );
        expect((history.last.parts.first as Map)['text'], revision);
        final proof =
            await restarted.exchange(getReceipt(first.lost!)) as SentReply;
        expect(proof.messageId, history.last.messageId);
        final changed = history.last.reply!.files.single;
        expect(changed.version, 2);
        expect(changed.fileId, isNot(original.fileId));
        final v1 = (await phone.copy(original.fileId))!;
        final v2 = (await phone.copy(changed.fileId))!;
        expect(v1.readAsStringSync(), 'Apple');
        expect(v2.readAsStringSync(), 'Apple, pear');
        expect(second.operations, isNot(contains('SubmitMessage')));
        final removed = await restarted.exchange(
          controlPhones(
            authorityGeneration: generation,
            control: PhoneControl.disconnect,
            phoneId: id,
          ),
        ) as PhonesReply;
        expect(removed.gone.single.phoneId, id);
        expect(await second.closed.timeout(_wait), 1);
        expect(phone.state, PhoneState.removed);
        expect(v1.existsSync() || v2.existsSync(), isFalse);
        expect(await phone.exchange(getChat), isA<RefusedReply>());
        await restarted.alone(() async {});
        expect(await peer.process.exitCode.timeout(_wait), 0);
      });
      await tester.pumpAndSettle();
      expect(find.byType(GeneralScreen, skipOffstage: false), findsNothing);
      expect(find.textContaining('Access removed.'), findsOneWidget);
      expect(cache.listSync(), isEmpty);
    },
  );
}
