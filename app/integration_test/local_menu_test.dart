// The owner's path on this Mac: a price list, one sentence, the page, one
// change, then the app is closed and opened again. The real program runs.
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/computer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/host.dart';
import 'package:sandy/launcher.dart';
import 'package:sandy/main.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/result.dart';

/// Stands in for the system file window, which a test cannot press.
class Picks implements FileSource {
  Picks(this.file);
  final File file;

  @override
  Future<List<IncomingFile>> browse() async => [
    IncomingFile('bakery.csv', file.lengthSync(), file.path),
  ];

  @override
  Stream<List<IncomingFile>> get drops => const Stream.empty();
}

Future<void> until(WidgetTester tester, Finder finder) async {
  for (var i = 0; i < 200 && finder.evaluate().isEmpty; i++) {
    await tester.pump(const Duration(milliseconds: 100));
  }
  expect(finder, findsWidgets);
}

Finder byKey(String key) => find.byKey(Key(key));

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testWidgets('a list becomes a page, is changed, and is all there again', (
    tester,
  ) async {
    // A socket path has to be short, so not the usual temporary directory.
    final dir = Directory('/tmp').createTempSync('sandy-path-');
    addTearDown(() {
      final lock = File('${dir.path}/workspace/host.lock');
      if (lock.existsSync()) {
        Process.killPid(
          (jsonDecode(lock.readAsStringSync()) as Map)['pid'] as int,
        );
      }
      dir.deleteSync(recursive: true);
    });
    final list = File('${dir.path}/bakery.csv')
      ..writeAsStringSync(
        'product,price (Rp)\n'
        'banana bread,45000\nbrownies,30000\ncinnamon roll,18000\n',
      );
    final opened = <Uint8List>[];
    // Tall enough for both cards, whatever size the window has.
    await tester.binding.setSurfaceSize(const Size(1000, 2000));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    Future<void> start() async {
      // Everything the screen held goes. Only the directories stay.
      await tester.pumpWidget(const SizedBox());
      final host = SocketHost(
        () => launchHost(
          Directory('${dir.path}/workspace'),
          Directory('${dir.path}/run'),
        ),
      );
      await tester.pumpWidget(
        SandyApp(
          key: UniqueKey(),
          store: DraftStore(Directory('${dir.path}/drafts')),
          host: host,
          deviceLanguages: const ['id-ID'],
          ports: Ports(
            files: Picks(list),
            transfer: HostTransfer(host),
            open: (title, version, bytes) async => opened.add(bytes),
          ),
        ),
      );
    }

    final page = find.descendant(
      of: find.byType(ResultSheet),
      matching: find.byType(Image),
    );
    Future<void> press(Finder finder) async {
      await until(tester, finder);
      await tester.ensureVisible(finder.first);
      await tester.pump(const Duration(milliseconds: 400));
      await tester.tap(finder.first);
      await tester.pump(const Duration(milliseconds: 400));
    }

    Future<void> open(Finder button) async {
      final before = opened.length;
      await press(button);
      for (var i = 0; i < 100 && opened.length == before; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
      expect(opened, hasLength(before + 1));
    }

    await start();
    await press(byKey('example-0'));
    await press(byKey('send'));
    await until(tester, page);
    await open(byKey('open-result'));

    await press(byKey('revise-result'));
    expect(find.text('Mengubah: Bakery'), findsOneWidget);
    await tester.enterText(byKey('composer'), 'Ubah banana bread jadi 48.000');
    await tester.pump();
    await press(byKey('send'));
    final changed = find.textContaining('banana bread sekarang Rp48.000');
    await until(tester, changed);
    await until(tester, page);

    // Closed and opened again, with the same directories and a new client.
    await start();
    await until(tester, changed);
    expect(find.text('Buatkan PDF menu'), findsOneWidget);
    expect(find.text('Ubah banana bread jadi 48.000'), findsOneWidget);
    await until(tester, page);
    await open(byKey('open-result'));
    expect(opened.last, isNot(opened.first));

    await press(byKey('previous-version'));
    await open(
      find.descendant(
        of: find.byType(ResultHistory),
        matching: byKey('open-result'),
      ),
    );
    expect(opened.last, opened.first);
    await tester.pumpWidget(const SizedBox());
  });
}
