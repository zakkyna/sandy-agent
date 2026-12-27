import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/chat.dart';
import 'package:sandy/client.dart';
import 'package:sandy/computer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/progress.dart';
import 'package:sandy/theme.dart';

import 'chat_test.dart' hide main;
import 'support.dart';

const _xlsx =
    'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';

List<Object?> answered(String words, List<Object?> files) => [
  turn(
    'm1',
    'Change the prices',
    work: work('finished'),
    reply: answer(words, files: files),
  ),
];

/// The app's own letters, so that what is in view is measured as a person sees
/// it.
Future<void> _letters() async {
  final loader = FontLoader('Atkinson');
  for (final weight in const ['Regular', 'Medium', 'SemiBold']) {
    final file = File('assets/fonts/AtkinsonHyperlegibleNext-$weight.ttf');
    loader.addFont(Future.value(ByteData.sublistView(file.readAsBytesSync())));
  }
  await loader.load();
}

/// The Mac's windows of the test, which answer at once.
class _Keeper implements Keeper {
  final saved = <List<String>>[];
  final shown = <String>[];

  /// How often the Mac's window was asked for.
  int asked = 0;

  /// Holds the Mac's window back while set, as a large file does.
  Completer<void>? slow;

  /// What the next save comes to: a place, nothing, or a failure.
  Object? next = (folder: 'Documents', renamed: <String>[], show: '/d/a.pdf');

  @override
  Future<SavedPlace?> save(
    List<String> names,
    Future<List<MadeCopy>> Function() copies,
  ) async {
    asked++;
    await slow?.future;
    final files = await copies();
    saved.add([
      for (final f in files)
        f.folder.isEmpty ? f.name : '${f.folder}/${f.name}',
    ]);
    if (next case final Exception failure) throw failure;
    return next as SavedPlace?;
  }

  /// Whether a place that is shown is still there.
  bool there = true;

  @override
  Future<bool> show(String place) async {
    shown.add(place);
    return there;
  }
}

Future<_Keeper> _keeping(
  WidgetTester tester,
  List<Object?> turns, {
  String language = 'en-US',
}) async {
  final host = FakeHost()..turns = turns;
  final keeper = _Keeper();
  await pumpApp(
    tester,
    DraftStore(tempDir()),
    languages: [language],
    host: host,
    ports: Ports(
      keep: keeper,
      open: (set, files, {pick, reveal = false, share}) async {},
    ),
    size: const Size(1000, 1400),
  );
  host.show();
  await tester.pumpAndSettle();
  return keeper;
}

MadeCopy _copy(String folder, String name, String words) =>
    (folder: folder, name: name, bytes: Uint8List.fromList(utf8.encode(words)));

Future<SavedPlace?> _save(LocalKeeper keeper, List<MadeCopy> files) =>
    keeper.save([for (final file in files) file.name], () async => files);

/// Everything below [root], by its path inside it.
List<String> _below(Directory root) => [
  for (final entry in root.listSync(recursive: true))
    if (entry is File) entry.path.substring(root.path.length + 1),
]..sort();

/// A program whose pictures of pages are damaged.
class _Damaged extends FakeHost {
  @override
  Future<HostReply> exchange(Map<String, Object?> request) async =>
      request['page'] == null
      ? super.exchange(request)
      : ArtifactReply(
          Uint8List.sublistView(
            utf8.encode('no picture'),
            math.min(request['offset']! as int, 10),
          ),
        );
}

void main() {
  setUpAll(_letters);

  // Fault: kind and size stood in letters of one width and read like a typing
  // mistake.
  testWidgets('kind and size are set like the lines around them', (
    tester,
  ) async {
    await _keeping(
      tester,
      answered('Done.', [file('Invoice.pdf', 'application/pdf')]),
    );
    final facts = tester.widget<Text>(find.textContaining('PDF, '));
    expect(facts.style!.fontFamily, sansFamily);
    expect(facts.style!.fontFeatures, contains(FontFeature.tabularFigures()));
  });

  // Use: a person keeps the invoice Sandy made, then looks where it went.
  testWidgets('Save asks for a place and the card says where the file is', (
    tester,
  ) async {
    for (final (language, save, said, show) in const [
      ('en-US', 'Save…', 'Saved in Documents', 'Show in Finder'),
      ('id-ID', 'Simpan…', 'Disimpan di Documents', 'Tampilkan di Finder'),
    ]) {
      final keeper = await _keeping(
        tester,
        answered('Done.', [file('Invoice.pdf', 'application/pdf')]),
        language: language,
      );
      // Saving stands first, opening after it.
      expect(
        tester.getTopLeft(find.text(save)).dx,
        lessThan(tester.getTopLeft(byKey('open-file_Invoice.pdf')).dx),
      );
      expect(find.textContaining('temporary'), findsNothing);
      await tester.tap(find.text(save));
      await tester.pumpAndSettle();
      expect(keeper.saved, [
        ['Invoice.pdf'],
      ]);
      expect(find.text(said), findsOneWidget);
      await tester.tap(find.text(show));
      await tester.pumpAndSettle();
      expect(keeper.shown, ['/d/a.pdf']);
    }
  });

  // Use: the name is taken in the folder the person chose.
  testWidgets('a file saved under a free name is named', (tester) async {
    final keeper = await _keeping(
      tester,
      answered('Done.', [file('Report.pdf', 'application/pdf')]),
    );
    keeper.next = (folder: 'Desktop', renamed: ['Report 2.pdf'], show: '/d');
    await tester.tap(find.text('Save…'));
    await tester.pumpAndSettle();
    expect(find.text('Saved in Desktop as Report 2.pdf'), findsOneWidget);
  });

  // Use: sorted receipts are kept together.
  testWidgets('one Save puts all files of an answer in one folder', (
    tester,
  ) async {
    final keeper = await _keeping(
      tester,
      answered('Sorted.', [
        file('a.jpg', 'image/jpeg', folder: '2026-10'),
        file('b.jpg', 'image/jpeg', folder: '2026-11'),
        file('totals.csv', 'text/csv'),
      ]),
    );
    await tester.tap(find.text('Save…'));
    await tester.pumpAndSettle();
    expect(keeper.saved, [
      ['2026-10/a.jpg', '2026-11/b.jpg', 'totals.csv'],
    ]);
    expect(find.text('3 files saved in Documents'), findsOneWidget);
  });

  // Use: receipts are saved again into the folder that holds last month's, and
  // the person must not hand on the old one.
  test('each file that got another name is told', () async {
    final chosen = tempDir();
    Directory('${chosen.path}/2026-10').createSync();
    File('${chosen.path}/2026-10/a.txt').writeAsStringSync('old');
    File('${chosen.path}/c.txt').writeAsStringSync('old');
    final keeper = LocalKeeper(askFolder: () async => chosen.path);
    final place = await _save(keeper, [
      _copy('2026-10', 'a.txt', 'one'),
      _copy('', 'b.txt', 'two'),
      _copy('', 'c.txt', 'three'),
    ]);
    expect(place!.renamed, ['2026-10/a 2.txt', 'c 2.txt']);
  });

  // Use: the receipts are saved into a folder that has some of the names already.
  testWidgets('the card names what was saved under another name', (
    tester,
  ) async {
    for (final (language, one, many) in const [
      (
        'en-US',
        '1 file got another name, as its own was taken: a 2.pdf',
        '4 files got other names, as their own were taken: a 2.pdf, b 2.pdf, '
            'c 2.pdf, …',
      ),
      (
        'id-ID',
        '1 file diberi nama lain karena namanya sudah dipakai: a 2.pdf',
        '4 file diberi nama lain karena namanya sudah dipakai: a 2.pdf, '
            'b 2.pdf, c 2.pdf, …',
      ),
    ]) {
      final keeper = await _keeping(
        tester,
        answered('Sorted.', [
          file('a.pdf', 'application/pdf'),
          file('b.pdf', 'application/pdf'),
        ]),
        language: language,
      );
      for (final (renamed, said) in [
        (['a 2.pdf'], one),
        (['a 2.pdf', 'b 2.pdf', 'c 2.pdf', 'd 2.pdf'], many),
      ]) {
        keeper.next = (folder: 'Desktop', renamed: renamed, show: '/d');
        await tester.tap(byKey('save-all'));
        await tester.pumpAndSettle();
        expect(find.textContaining(said), findsOneWidget);
      }
    }
  });

  // Use: a person saved a set of files, then wants to open the saved ones. Two
  // buttons that both say Finder led to copies that are thrown away.
  testWidgets('after a set is saved one button leads to the Finder', (
    tester,
  ) async {
    for (final (language, look, note, after, save, show) in const [
      (
        'en-US',
        'Look without saving',
        'Looking does not keep them. To keep the files, press Save…',
        'What you see without saving is not the saved file. Changes made '
            'there do not reach the saved files',
        'Save…',
        'Show in Finder',
      ),
      (
        'id-ID',
        'Lihat tanpa menyimpan',
        'Melihat saja belum menyimpan. Untuk menyimpan semua file, tekan '
            'Simpan…',
        'Yang dilihat tanpa menyimpan bukan file yang tersimpan. Perubahan di '
            'situ tidak masuk ke file-file yang disimpan',
        'Simpan…',
        'Tampilkan di Finder',
      ),
    ]) {
      await _keeping(
        tester,
        answered('Sorted.', [
          for (var i = 0; i < 4; i++)
            file('$i.pdf', 'application/pdf', folder: 'kuitansi'),
        ]),
        language: language,
      );
      // The folder is closed: no Open button for a note to name.
      expect(find.text(look), findsOneWidget);
      expect(find.text(note), findsOneWidget);
      await tester.tap(find.text(save));
      await tester.pumpAndSettle();
      expect(find.textContaining('Finder'), findsOneWidget);
      expect(find.text(show), findsOneWidget);
      expect(find.text(after), findsOneWidget);
    }
  });

  // Use: Sandy looked at its own drafts for a request without a file, and the
  // card said it had looked at "your files".
  test('looking without a file of the person claims none of theirs', () {
    for (final (language, said) in const [
      ('en', 'looked at files'),
      ('id', 'melihat file'),
    ]) {
      final t = lookupAppLocalizations(Locale(language));
      final words = didWords(t, const [Did(ToolKind.read, 1, [])]);
      expect(words, contains('$said.'));
      expect(t.doingLook, isNot(matches(RegExp(r'your|Anda'))));
    }
  });

  // Fault: the disk is full, or the folder may not be written to.
  testWidgets('a save that fails is said in words', (tester) async {
    for (final (code, said) in const [
      (28, 'Not saved: there is no room left there'),
      (13, 'Not saved: Sandy may not write there. Choose another folder'),
      (5, 'Not saved. Try again'),
    ]) {
      final keeper = await _keeping(
        tester,
        answered('Done.', [file('Invoice.pdf', 'application/pdf')]),
      );
      keeper.next = FileSystemException('no', '/d', OSError('no', code));
      await tester.tap(find.text('Save…'));
      await tester.pumpAndSettle();
      expect(find.text(said), findsOneWidget);
      expect(find.text('Show in Finder'), findsNothing);
      // Closing the window without a choice says nothing new.
      keeper.next = null;
      await tester.tap(find.text('Save…'));
      await tester.pumpAndSettle();
      expect(find.text(said), findsOneWidget);
    }
  });

  // Use: a person saves a report twice into the same folder.
  test('a saved file takes a free name and replaces nothing', () async {
    final documents = tempDir();
    File('${documents.path}/Report.pdf').writeAsStringSync('mine');
    final keeper = LocalKeeper(
      askFile: (name) async => '${documents.path}/$name',
    );
    final first = await _save(keeper, [_copy('', 'Report.pdf', 'one')]);
    final second = await _save(keeper, [_copy('', 'Report.pdf', 'two')]);
    expect(first!.renamed, ['Report 2.pdf']);
    expect(second!.renamed, ['Report 3.pdf']);
    expect(first.folder, documents.path.split('/').last);
    expect(second.show, '${documents.path}/Report 3.pdf');
    // Nothing else is left beside them.
    expect(_below(documents), ['Report 2.pdf', 'Report 3.pdf', 'Report.pdf']);
    expect(File('${documents.path}/Report.pdf').readAsStringSync(), 'mine');
    expect(File('${documents.path}/Report 2.pdf').readAsStringSync(), 'one');
  });

  // Use: sorted files go into a folder that already holds some of them.
  test('saved files lie in their folders beside what is there', () async {
    final chosen = tempDir();
    Directory('${chosen.path}/2026-10').createSync();
    File('${chosen.path}/2026-10/a.txt').writeAsStringSync('mine');
    final keeper = LocalKeeper(askFolder: () async => chosen.path);
    final place = await _save(keeper, [
      _copy('2026-10', 'a.txt', 'one'),
      _copy('Receipts/2026-11', 'b.txt', 'two'),
      _copy('', 'c.txt', 'three'),
    ]);
    expect(_below(chosen), [
      '2026-10/a 2.txt',
      '2026-10/a.txt',
      'Receipts/2026-11/b.txt',
      'c.txt',
    ]);
    expect(File('${chosen.path}/2026-10/a.txt').readAsStringSync(), 'mine');
    expect(place!.show, '${chosen.path}/2026-10');
  });

  // Fault: one folder of the chosen place may not be written to.
  test('a save that fails leaves nothing of itself behind', () async {
    final chosen = tempDir();
    final closed = Directory('${chosen.path}/closed')..createSync();
    Process.runSync('/bin/chmod', ['500', closed.path]);
    addTearDown(() => Process.runSync('/bin/chmod', ['700', closed.path]));
    final keeper = LocalKeeper(askFolder: () async => chosen.path);
    await expectLater(
      _save(keeper, [
        _copy('new', 'a.txt', 'one'),
        _copy('closed', 'b.txt', 'two'),
      ]),
      throwsA(
        isA<FileSystemException>().having(
          (e) => e.osError?.errorCode,
          'code',
          13,
        ),
      ),
    );
    expect(_below(chosen), isEmpty);
    expect(Directory('${chosen.path}/new').existsSync(), isFalse);
    expect(closed.existsSync(), isTrue);
  });

  // Use: a person saves a large file. The Mac's window comes at once, and the
  // bytes are fetched when the place is chosen.
  test('the place is asked for before the file is fetched', () async {
    final documents = tempDir();
    final order = <String>[];
    final keeper = LocalKeeper(
      askFile: (name) async {
        order.add('asked');
        return '${documents.path}/$name';
      },
    );
    await keeper.save(['a.txt'], () async {
      order.add('fetched');
      return [_copy('', 'a.txt', 'one')];
    });
    expect(order, ['asked', 'fetched']);
  });

  // Use: a person picks iCloud Drive in the Mac's window. The card names it as
  // the Mac does, not by the folder's name on the disk.
  test('the folder is named as the Mac names it', () async {
    final cloud = Directory('${tempDir().path}/com~apple~CloudDocs')
      ..createSync();
    for (final (called, said) in const [
      ('iCloud Drive', 'iCloud Drive'),
      (null, 'com~apple~CloudDocs'),
    ]) {
      final keeper = LocalKeeper(
        askFile: (name) async => '${cloud.path}/$name',
        nameOf: (path) async => path == cloud.path ? called : null,
      );
      final place = await _save(keeper, [_copy('', 'a.txt', 'one')]);
      expect(place!.folder, said);
    }
  });

  // Use: a person moves the saved file away, then presses Show in Finder.
  testWidgets('a saved file that is gone is said to be gone', (tester) async {
    for (final (language, save, show, gone) in const [
      (
        'en-US',
        'Save…',
        'Show in Finder',
        'It is no longer there. Save it again',
      ),
      (
        'id-ID',
        'Simpan…',
        'Tampilkan di Finder',
        'File itu tidak ada lagi di sana. Simpan lagi',
      ),
    ]) {
      final keeper = await _keeping(
        tester,
        answered('Done.', [file('a.pdf', 'application/pdf')]),
        language: language,
      );
      keeper.there = false;
      await tester.tap(find.text(save));
      await tester.pumpAndSettle();
      await tester.tap(find.text(show));
      await tester.pump();
      expect(find.text(gone), findsOneWidget);
    }
  });

  // Use: the same on the Mac itself. Only a path that is not there is asked
  // for, so that no window of the Finder opens.
  test('the Mac says when there is nothing to show', () async {
    expect(await const LocalKeeper().show('${tempDir().path}/no.pdf'), isFalse);
  }, skip: !Platform.isMacOS);

  // Misuse: a made file that runs something is saved and opened from there.
  // macOS warns only for a file marked as coming from elsewhere.
  test('a saved file is marked as not made on this computer', () async {
    final documents = tempDir();
    final keeper = LocalKeeper(
      askFile: (name) async => '${documents.path}/$name',
    );
    await _save(keeper, [_copy('', 'run.command', 'echo')]);
    final mark = Process.runSync('/usr/bin/xattr', [
      '-p',
      'com.apple.quarantine',
      '${documents.path}/run.command',
    ]);
    expect('${mark.stdout}', contains('Sandy'), reason: '${mark.stderr}');
    // Saving does not make it runnable.
    expect(File('${documents.path}/run.command').statSync().mode & 0x49, 0);
  }, skip: !Platform.isMacOS);

  // Use, U24: a person has prices changed in their own list and reads what
  // changed before handing the file on.
  testWidgets('the card says what changed and shows the lines when pressed', (
    tester,
  ) async {
    final long = 'sugar ${'very fine white cane ' * 14}19,000';
    final list = {
      ...file('Prices.xlsx', _xlsx, version: 2),
      'changed': {
        'against': 'Prices.xlsx',
        'changed': 3,
        'added': 0,
        'gone': 1,
        'lines': [
          {'before': 'sugar\t18,000', 'after': 'sugar\t19,000'},
          {'before': 'oil\t30,000', 'after': 'oil\t31,000'},
          {'before': 'flour\t12,000', 'after': long},
          {'before': 'salt\t5,000'},
        ],
      },
    };
    for (final (language, line, before, now, gone) in const [
      (
        'en-US',
        'Sandy counted: 3 lines changed, 1 gone since the version before',
        'Before',
        'Now',
        'Taken out',
      ),
      (
        'id-ID',
        'Hitungan Sandy: 3 baris diubah, 1 hilang sejak versi sebelumnya',
        'Sebelumnya',
        'Sekarang',
        'Dibuang',
      ),
    ]) {
      await start(
        tester,
        language: language,
        size: const Size(390, 844),
        turns: answered('Done.', [list, file('note.txt', 'text/plain')]),
      );
      await tester.pumpAndSettle();
      // Only the file that was compared says anything.
      expect(find.textContaining(line.split(':').first), findsOneWidget);
      expect(find.text(line), findsOneWidget);
      expect(find.text('salt   5,000'), findsNothing);
      expect(
        tester.getSemantics(find.text(line)),
        isSemantics(isButton: true, hasExpandedState: true, isExpanded: false),
      );
      await tester.ensureVisible(find.text(line));
      await tester.pumpAndSettle();
      final at = tester.getTopLeft(find.text(line)).dy;
      await tester.tap(find.text(line));
      await tester.pumpAndSettle();
      // What was pressed stays under the hand.
      expect(tester.getTopLeft(find.text(line)).dy, closeTo(at, 1));
      expect(find.text(before), findsNWidgets(3));
      expect(find.text(now), findsNWidgets(3));
      expect(find.text(gone), findsOneWidget);
      expect(find.text('sugar   18,000'), findsOneWidget);
      expect(find.text('sugar   19,000'), findsOneWidget);
      expect(find.text('salt   5,000'), findsOneWidget);
      expect(find.textContaining(RegExp(r'^\s*[+\-−]')), findsNothing);
      // A long line wraps.
      expect(tester.getSize(find.text(long)).height, greaterThan(60));
      expect(tester.takeException(), isNull);
      await tester.tap(find.text(line));
      await tester.pumpAndSettle();
      expect(find.text('salt   5,000'), findsNothing);
      // By the keyboard alone.
      Focus.of(tester.element(find.text(line))).requestFocus();
      await tester.pump();
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(find.text('salt   5,000'), findsOneWidget);
    }
  });

  // Use, U24: a person changes their own list, then changes it once more. The
  // card names the other file only when its name is another one, and never
  // reads as if a file was compared with itself.
  testWidgets('a file of the same name is told against what it was', (
    tester,
  ) async {
    Map<String, Object?> compared(String against, {bool given = false}) => {
      ...file('Prices.csv', 'text/csv', version: 2),
      'changed': {
        'against': against,
        if (given) 'given': true,
        'changed': 1,
        'added': 0,
        'gone': 0,
        'lines': [
          {'before': 'a', 'after': 'b'},
        ],
      },
    };
    for (final (language, made, line) in [
      (
        'en-US',
        compared('Prices.csv'),
        'Sandy counted: 1 line changed since the version before',
      ),
      (
        'en-US',
        compared('Prices.csv', given: true),
        'Sandy counted: 1 line changed compared with your file',
      ),
      (
        'id-ID',
        compared('Prices.csv', given: true),
        'Hitungan Sandy: 1 baris diubah dibanding file Anda',
      ),
      (
        'en-US',
        compared('January.csv', given: true),
        'Sandy compared it with January.csv: 1 line changed',
      ),
    ]) {
      await start(tester, language: language, turns: answered('Done.', [made]));
      expect(find.text(line), findsOneWidget);
    }
  });

  // Use: a person saves a list and then presses Open beside "Saved in". What
  // opens is not the saved file, and the card goes on saying so.
  testWidgets('after Save the card still says that View is only for a look', (
    tester,
  ) async {
    for (final (files, language, said) in [
      (
        [file('a.csv', 'text/csv')],
        'en-US',
        'View is only for a look. Changes made there do not reach the saved file',
      ),
      (
        [file('a.csv', 'text/csv')],
        'id-ID',
        '“Lihat isinya” hanya untuk melihat. Perubahan di situ tidak masuk ke file yang disimpan',
      ),
      (
        [file('a.csv', 'text/csv'), file('b.csv', 'text/csv')],
        'en-US',
        'What you see without saving is not the saved file. Changes made there do not reach the saved files',
      ),
    ]) {
      await _keeping(tester, answered('Done.', files), language: language);
      expect(find.text(said), findsNothing);
      await tester.tap(find.byType(FilledButton).first);
      await tester.pumpAndSettle();
      expect(find.text(said), findsOneWidget);
    }
  });

  // Use: a person has all prices of a long list raised, opens the changes and
  // then wants to save.
  testWidgets('Save and Open stand above an opened list of changes', (
    tester,
  ) async {
    final list = {
      ...file('Prices.csv', 'text/csv'),
      'changed': {
        'against': 'Old.csv',
        'changed': 100,
        'added': 0,
        'gone': 0,
        'lines': [
          for (var i = 0; i < 100; i++) {'before': 'a$i', 'after': 'b$i'},
        ],
      },
    };
    for (final files in [
      [list],
      // In a set of files, the row of the file holds its buttons.
      [list, file('note.txt', 'text/plain')],
      [
        {...list, 'fileId': 'file_x', 'folder': 'x'},
        file('note.txt', 'text/plain'),
      ],
    ]) {
      await _keeping(tester, answered('Done.', files));
      if (byKey('folder-x').evaluate().isNotEmpty) {
        await tester.tap(byKey('folder-x'));
        await tester.pumpAndSettle();
      }
      final line = find.textContaining('100 lines changed');
      await tester.tap(line);
      await tester.pumpAndSettle();
      final below = tester.getTopLeft(line).dy;
      final id = (files.first)['fileId'];
      for (final button in [byKey('save-$id'), byKey('open-$id')]) {
        expect(tester.getTopLeft(button).dy, lessThan(below), reason: '$id');
      }
      // Where a saved file is, is said above the list too.
      await tester.tap(byKey('save-$id'));
      await tester.pumpAndSettle();
      expect(
        tester.getTopLeft(find.text('Saved in Documents')).dy,
        lessThan(tester.getTopLeft(line).dy),
      );
    }
  });

  // Use: a person with many sorted receipts fears that as many windows open.
  testWidgets('the button for all files says that it shows them', (
    tester,
  ) async {
    for (final (language, said) in const [
      ('en-US', 'Look without saving'),
      ('id-ID', 'Lihat tanpa menyimpan'),
    ]) {
      await _keeping(
        tester,
        answered('Sorted.', [
          for (var i = 0; i < 31; i++) file('$i.jpg', 'image/jpeg'),
        ]),
        language: language,
      );
      expect(find.text(said), findsOneWidget);
    }
  });

  // Use: a person double-clicks Save, or presses again because the Mac's window
  // does not come at once.
  testWidgets('Save pressed again while saving saves once', (tester) async {
    for (final (files, language, busy) in [
      ([file('a.pdf', 'application/pdf')], 'en-US', 'Saving…'),
      ([file('a.pdf', 'application/pdf')], 'id-ID', 'Menyimpan…'),
      (
        [file('a.pdf', 'application/pdf'), file('b.pdf', 'application/pdf')],
        'en-US',
        'Saving…',
      ),
    ]) {
      final keeper = await _keeping(
        tester,
        answered('Done.', files),
        language: language,
      );
      keeper.slow = Completer();
      final save = find.byType(FilledButton).first;
      await tester.tap(save);
      await tester.pump(const Duration(milliseconds: 100));
      await tester.tap(save, warnIfMissed: false);
      await tester.pump();
      expect(keeper.asked, 1);
      expect(find.text(busy), findsOneWidget);
      expect(tester.widget<FilledButton>(save).onPressed, isNull);
      keeper.slow!.complete();
      await tester.pumpAndSettle();
      expect(keeper.saved, hasLength(1));
      expect(find.text(busy), findsNothing);
      expect(tester.widget<FilledButton>(save).onPressed, isNotNull);
    }
  });

  // Use: on a small laptop window a PDF was a stamp in a wide grey band. There
  // the page lies beside the name; a tall window keeps it above.
  testWidgets('a low window puts the page beside the name', (tester) async {
    for (final (size, beside) in const [
      (Size(800, 600), true),
      (Size(800, 1200), false),
    ]) {
      await start(
        tester,
        size: size,
        turns: answered('Done.', [
          file('Invoice.pdf', 'application/pdf', pages: 1),
        ]),
      );
      await tester.pumpAndSettle();
      // The room of the page, with its mat.
      final page = tester.getRect(
        find
            .ancestor(
              of: find.byType(Image),
              matching: find.byType(GestureDetector),
            )
            .first,
      );
      final name = tester.getRect(find.text('Invoice.pdf'));
      final open = tester.getRect(byKey('open-file_Invoice.pdf'));
      if (beside) {
        expect(page.right, lessThan(name.left));
        // As tall as the name and the buttons beside it.
        expect(page.top, lessThanOrEqualTo(name.top));
        expect(page.height, greaterThan(100));
        expect(page.bottom, greaterThanOrEqualTo(open.bottom - 1));
      } else {
        expect(page.bottom, lessThan(name.top));
      }
      expect(tester.takeException(), isNull);
    }
  });

  // Use: a price list of hundreds of lines gets new prices.
  testWidgets('a change too long to list says that there is more', (
    tester,
  ) async {
    await start(
      tester,
      turns: answered('Done.', [
        {
          ...file('Prices.csv', 'text/csv'),
          'changed': {
            'against': 'Old.csv',
            'changed': 140,
            'added': 2,
            'gone': 0,
            'lines': [
              for (var i = 0; i < 100; i++) {'before': 'a$i', 'after': 'b$i'},
            ],
          },
        },
      ]),
    );
    await tester.pumpAndSettle();
    final line = find.text(
      'Sandy compared it with Old.csv: 140 lines changed, 2 new',
    );
    await tester.tap(line);
    await tester.pumpAndSettle();
    expect(find.text('Only the first 100 are listed'), findsOneWidget);
  });

  // Use: on a small laptop window a person sees the file's name and its Open
  // button together with what Sandy answered, without scrolling.
  testWidgets('a short window shows the name and Open below a smaller page', (
    tester,
  ) async {
    for (final (size, language, first, open) in const [
      (Size(800, 600), 'en-US', 'Here is your invoice.', 'View'),
      (Size(800, 600), 'id-ID', 'Ini tagihan Anda.', 'Lihat isinya'),
      (Size(390, 844), 'en-US', 'Here is your invoice.', 'View'),
    ]) {
      await start(
        tester,
        language: language,
        size: size,
        turns: answered('$first\n\nThe total is 120,000.', [
          {
            ...file('Invoice.pdf', 'application/pdf', version: 2, pages: 1),
            'changed': {
              'against': 'Invoice.pdf',
              'changed': 1,
              'added': 0,
              'gone': 0,
              'lines': [
                {'before': 'a', 'after': 'b'},
              ],
            },
          },
        ]),
      );
      await tester.pumpAndSettle();
      final chat = tester.getRect(byKey('extras-chat'));
      for (final seen in [
        find.text(first, findRichText: true),
        find.text('Invoice.pdf'),
        find.text(open),
      ]) {
        final rect = tester.getRect(seen);
        expect(rect.top, greaterThanOrEqualTo(chat.top), reason: '$size $seen');
        expect(
          rect.bottom,
          lessThanOrEqualTo(chat.bottom),
          reason: '$size $seen',
        );
      }
      // Still a page that can be made out.
      final page = find.ancestor(
        of: find.byType(Image),
        matching: find.byType(Container),
      );
      expect(tester.getSize(page.first).height, greaterThan(100));
    }
  });

  // Fault: the third look. In the small card beside the name the notice was cut
  // off after "Gambar halaman ini tidak".
  testWidgets('a page that cannot be drawn says so in full', (tester) async {
    for (final scale in const [1.0, 2.0]) {
      for (final size in const [Size(900, 640), Size(390, 844)]) {
        for (final (language, said) in const [
          ('en-US', 'No picture here'),
          ('id-ID', 'Gambar tidak ada'),
        ]) {
          tester.platformDispatcher.textScaleFactorTestValue = scale;
          addTearDown(tester.platformDispatcher.clearAllTestValues);
          final host = _Damaged()
            ..turns = answered('Done.', [
              file('Invoice.pdf', 'application/pdf', pages: 1),
            ]);
          await pumpApp(
            tester,
            DraftStore(tempDir()),
            languages: [language],
            host: host,
            size: size,
          );
          host.show();
          await tester.pumpAndSettle();
          await tester.runAsync(
            () => Future<void>.delayed(const Duration(milliseconds: 50)),
          );
          await tester.pumpAndSettle();
          final notice = find.text(said, skipOffstage: false);
          final sheet = find
              .ancestor(
                of: notice,
                matching: find.byType(Container, skipOffstage: false),
              )
              .first;
          final words = tester.renderObject<RenderParagraph>(
            find.descendant(
              of: notice,
              matching: find.byType(RichText, skipOffstage: false),
            ),
          );
          expect(
            words.size.height,
            greaterThanOrEqualTo(words.getMinIntrinsicHeight(words.size.width)),
            reason: '$language $size x$scale',
          );
          expect(
            tester.getRect(sheet).contains(tester.getRect(notice).bottomRight),
            isTrue,
            reason: '$language $size x$scale',
          );
        }
      }
    }
  });

  // Use: a note, a cut-off PDF and a broken photo are sent together.
  testWidgets('the line of what was done names what could not be opened', (
    tester,
  ) async {
    for (final (language, said) in const [
      ('en-US', 'What Sandy did: read catatan.txt, could not open 2 files.'),
      (
        'id-ID',
        'Yang Sandy lakukan: membaca catatan.txt, 2 file tidak bisa dibuka.',
      ),
    ]) {
      await start(
        tester,
        language: language,
        turns: [
          turn(
            'm1',
            'What is the total?',
            work: work('finished'),
            reply: answer(
              'One file would not open.',
              did: [
                {
                  'kind': 'read',
                  'times': 1,
                  'files': ['catatan.txt'],
                  'unread': ['nota.pdf', 'foto.jpg'],
                },
              ],
            ),
          ),
        ],
      );
      expect(find.textContaining(said), findsOneWidget);
    }
  });

  // Use: eighteen receipts are read, renamed and listed.
  testWidgets('more than three files are a number in the line', (tester) async {
    final names = [for (var i = 1; i <= 18; i++) 'receipt-$i.jpg'];
    for (final (language, said) in const [
      (
        'en-US',
        'What Sandy did: read 18 files, wrote a.txt, b.txt and c.txt and ran a '
            'small program, making 4 files.',
      ),
      (
        'id-ID',
        'Yang Sandy lakukan: membaca 18 file, menulis a.txt, b.txt dan c.txt '
            'dan menjalankan program kecil untuk membuat 4 file.',
      ),
    ]) {
      await start(
        tester,
        language: language,
        turns: [
          turn(
            'm1',
            'Sort these',
            work: work('finished'),
            reply: answer(
              'Done.',
              did: [
                {'kind': 'read', 'times': 3, 'files': names},
                {
                  'kind': 'write',
                  'times': 3,
                  'files': ['a.txt', 'b.txt', 'c.txt'],
                },
                {'kind': 'run', 'times': 1, 'files': names.sublist(0, 4)},
              ],
            ),
          ),
        ],
      );
      expect(find.textContaining(said), findsOneWidget);
    }
  });

  // Use: five receipts are read at once.
  testWidgets('the working line says how many files are read', (tester) async {
    for (final (language, said) in const [
      ('en-US', 'Reading 5 files'),
      ('id-ID', 'Membaca 5 file'),
    ]) {
      await start(
        tester,
        language: language,
        turns: [
          turn(
            'm1',
            'Add these up',
            work: work(
              'running',
              doing: {'kind': 'read', 'file': 'a.jpg', 'count': 5},
            ),
          ),
        ],
      );
      expect(find.text(said), findsOneWidget);
    }
  });

  // Use: a person presses Stop. No bar is left that looks stuck.
  testWidgets('no line stays where work has stopped', (tester) async {
    for (final state in const ['stopped', 'paused', 'running']) {
      await start(tester, turns: [turn('m1', 'Sort these', work: work(state))]);
      expect(
        find.byType(WorkingLine),
        state == 'running' ? findsOneWidget : findsNothing,
      );
    }
  });

  // Use: a narrow window. The button for the AI says what it is.
  testWidgets('the AI button has words on a narrow window', (tester) async {
    for (final (language, width, words) in const [
      ('en-US', 360.0, 'AI connected'),
      ('id-ID', 360.0, 'AI terhubung'),
      ('id-ID', 320.0, 'AI'),
      ('en-US', 1000.0, 'AI connected'),
    ]) {
      await start(tester, language: language, size: Size(width, 844));
      expect(
        find.descendant(of: byKey('brain'), matching: find.text(words)),
        findsOneWidget,
      );
      expect(tester.takeException(), isNull);
    }
  });

  List<Object?> receipts(int folders) => [
    turn(
      'm1',
      'Sort my receipts by month',
      work: work('finished'),
      reply: answer(
        'Sorted by month.\n\nThe total is 1,543,500.',
        files: [
          for (var month = 1; month <= folders; month++)
            for (var i = 1; i <= 6; i++)
              file('receipt-$i.jpg', 'image/jpeg', folder: '2026-0$month'),
          file('totals.csv', 'text/csv'),
        ],
      ),
    ),
  ];

  // Use: eighteen sorted receipts in a small window. The total that was asked
  // for stands below the card and is seen.
  testWidgets('a tall set of files starts with its list closed', (
    tester,
  ) async {
    for (final (language, show, hide, total) in const [
      ('en-US', 'Show the files', 'Hide the files', 'The total is 1,543,500.'),
      (
        'id-ID',
        'Lihat filenya',
        'Sembunyikan filenya',
        'The total is 1,543,500.',
      ),
    ]) {
      await start(
        tester,
        language: language,
        size: const Size(800, 600),
        turns: receipts(3),
      );
      await tester.pumpAndSettle();
      expect(find.text('2026-01'), findsNothing);
      expect(find.text('totals.csv'), findsNothing);
      final chat = tester.getRect(byKey('extras-chat'));
      expect(
        tester.getRect(find.text(total, findRichText: true)).bottom,
        lessThanOrEqualTo(chat.bottom),
      );
      final at = tester.getTopLeft(find.text(show)).dy;
      await tester.tap(find.text(show));
      await tester.pumpAndSettle();
      expect(tester.getTopLeft(find.text(hide)).dy, closeTo(at, 1));
      expect(find.text('2026-01'), findsOneWidget);
      expect(find.text('totals.csv'), findsOneWidget);
    }
  });

  // Use: two months of receipts, and a tall window with three.
  testWidgets('a short list and a tall window keep the list open', (
    tester,
  ) async {
    for (final (folders, size) in const [
      (2, Size(800, 600)),
      (3, Size(1000, 1400)),
    ]) {
      await start(tester, size: size, turns: receipts(folders));
      await tester.pumpAndSettle();
      expect(find.text('2026-01'), findsOneWidget);
      expect(find.text('Show the files'), findsNothing);
    }
  });

  // Use: a person who knows no file endings looks at the card.
  testWidgets('a card names a kind only in a word a person knows', (
    tester,
  ) async {
    for (final (language, facts) in const [
      (
        'en-US',
        {
          'a.pdf': 'PDF, 13.7 KB',
          'a.docx': 'Word, 13.7 KB',
          'a.xlsx': 'Excel, 13.7 KB',
          'a.csv': 'Table, 13.7 KB',
          'a.png': 'Picture, 13.7 KB',
          'a.txt': 'Text, 13.7 KB',
          'a.html': 'Web page, 13.7 KB',
          'a.zip': 'Zip, 13.7 KB',
          'a.md': '13.7 KB',
          'a.json': '13.7 KB',
        },
      ),
      (
        'id-ID',
        {
          'a.csv': 'Tabel, 13,7 KB',
          'a.png': 'Gambar, 13,7 KB',
          'a.html': 'Halaman web, 13,7 KB',
          'a.md': '13,7 KB',
        },
      ),
    ]) {
      for (final MapEntry(key: name, value: said) in facts.entries) {
        await start(
          tester,
          language: language,
          turns: answered('Done.', [file(name, 'application/octet-stream')]),
        );
        expect(find.text(said), findsOneWidget, reason: name);
      }
    }
  });
}
