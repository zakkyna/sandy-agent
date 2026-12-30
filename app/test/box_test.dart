import 'dart:async';
import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/chat.dart';
import 'package:sandy/client.dart';
import 'package:sandy/composer.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/general.dart';
import 'package:sandy/plus.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/progress.dart';
import 'package:sandy/saved.dart';
import 'package:sandy/theme.dart';
import 'package:sandy/work.dart';

import 'chat_test.dart' hide main;
import 'support.dart';
import 'view_test.dart' show asking;

final box = byKey('composer');

/// Keeps what kind of files was asked for.
class PhotoFiles extends FixtureFiles {
  PhotoFiles(super.next);
  final asked = <bool>[];

  @override
  Future<List<IncomingFile>> browse({bool pictures = false}) {
    asked.add(pictures);
    return super.browse();
  }
}

/// A program from before the pace: it refuses a field it does not know and
/// stores nothing.
class OlderHost extends FakeHost {
  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    if (request['operation'] != 'SubmitMessage') return super.exchange(request);
    asked.add(request);
    if (request.containsKey('pace')) {
      return const RefusedReply('invalid_request');
    }
    return SentReply(
      request['commandId']! as String,
      request['clientMessageId']! as String,
    );
  }
}

/// Sandy on the free models, where the pace counts.
const free = {'state': 'ready', 'with': 'openrouter'};

/// A Mac that answers when the test says so, as the real one does after a
/// permission or once the last words have come.
class SlowCapture extends FixtureCapture {
  final calls = <String>[];
  final _news = StreamController<CaptureState>.broadcast(sync: true);

  @override
  Stream<CaptureState> get states => _news.stream;

  @override
  void hear(String words, {int? settled}) => _news.add(
    CaptureState(
      CaptureKind.dictation,
      CapturePhase.recording,
      transcript: words,
      settled: settled,
    ),
  );

  void end(String words, {bool failed = false}) => _news.add(
    CaptureState(
      CaptureKind.dictation,
      CapturePhase.finished,
      transcript: words,
      failed: failed,
    ),
  );

  @override
  void start(CaptureKind kind, {String language = 'en'}) => calls.add('start');
  @override
  void finish() => calls.add('finish');
  @override
  void cancel() => calls.add('cancel');
}

/// The last request that left, and the words of it.
Map<String, Object?> lastSent(FakeHost host) =>
    host.asked.lastWhere((r) => r['operation'] == 'SubmitMessage');

Future<void> press(WidgetTester tester, String key) async {
  await tester.ensureVisible(byKey(key));
  await tester.tap(byKey(key));
  await tester.pumpAndSettle();
}

void main() {
  setUpAll(() async {
    // The widths of the letters people see.
    const folder = 'assets/fonts/AtkinsonHyperlegibleNext';
    final font = FontLoader('Atkinson');
    for (final weight in ['Regular', 'Medium', 'SemiBold']) {
      font.addFont(
        File('$folder-$weight.ttf').readAsBytes().then(ByteData.sublistView),
      );
    }
    await font.load();
  });

  late FixtureCapture capture;
  late FixtureFiles files;
  late FakeHost host;
  setUp(() {
    capture = FixtureCapture(transcript: 'two sacks of rice');
    files = FixtureFiles();
    host = FakeHost()..brain = free;
  });

  Future<GeneralScreenState> open(
    WidgetTester tester, {
    DraftStore? store,
    String language = 'en-US',
    Size size = const Size(900, 640),
    Previewer? previews,
    List<Object?> turns = const [],
    void Function(List<String>)? tidy,
    Transfer? transfer,
  }) async {
    final state = await pumpApp(
      tester,
      store ?? DraftStore(tempDir()),
      languages: [language],
      size: size,
      host: host,
      ports: Ports(
        files: files,
        capture: capture,
        previews: previews,
        tidy: tidy,
        transfer: transfer,
      ),
    );
    host.show(turns: turns);
    // Not until all is still: a line that shows work never is.
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    return state;
  }

  // Use: a person writes on a small phone (docs/chat-composer.md, "At a 360 CSS
  // pixel width"), in both languages and with large letters.
  testWidgets('the controls of the box fit a phone', (tester) async {
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    for (final language in ['en-US', 'id-ID']) {
      for (final (width, scale) in [
        (360.0, 1.0),
        (320.0, 1.0),
        (360.0, 1.3),
        (390.0, 1.5),
        (360.0, 2.0),
      ]) {
        tester.platformDispatcher.textScaleFactorTestValue = scale;
        await open(tester, language: language, size: Size(width, 740));
        final reason = '$language $width x$scale';
        expect(tester.takeException(), isNull, reason: reason);
        final bar = tester.getRect(byKey('toolbar'));
        for (final key in ['add', 'pace', 'mic', 'send']) {
          final at = tester.getRect(byKey(key));
          expect(
            at.left >= bar.left && at.right <= bar.right,
            isTrue,
            reason: '$reason $key',
          );
          // An ordinary phone keeps them in one line.
          if (width == 360 && scale == 1) {
            expect(at.center.dy, closeTo(bar.center.dy, 1), reason: key);
          }
        }
      }
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  group('sheets', () {
    // Use: a list and a photo are added. Each stands there as itself, with only
    // what was counted under its name.
    testWidgets('an added file shows its first page, its name and one fact', (
      tester,
    ) async {
      files.next = const [
        IncomingFile('Offer.pdf', 90000, '/a'),
        IncomingFile('Board.jpg', 240000, '/b'),
        IncomingFile('Members.xlsx', 14336, '/c'),
      ];
      final previews = FixturePreviews({
        'Offer.pdf': Preview(onePixel, pages: 3),
        'Board.jpg': Preview(onePixel),
      });
      for (final (language, facts) in const [
        ('en-US', ['PDF, 3 pages', 'Photo', 'Excel, 14 KB']),
        ('id-ID', ['PDF, 3 halaman', 'Foto', 'Excel, 14 KB']),
      ]) {
        await open(tester, language: language, previews: previews);
        await chooseFiles(tester);
        for (final fact in facts) {
          expect(find.text(fact), findsOneWidget);
        }
        expect(find.byType(Image), findsNWidgets(2));
        // What nothing pictures says what it is.
        expect(find.text('Excel'), findsOneWidget);
      }
      // Each page was drawn once, also after the box was built many times.
      expect(previews.asked, hasLength(6));
    });

    // Fault: found by a review of 27 December 2026. A file was changed in another
    // program and chosen again, and its sheet still showed the old page.
    testWidgets('a file that is chosen again shows its page as it is now', (
      tester,
    ) async {
      files.next = const [IncomingFile('Offer.pdf', 90000, '/a')];
      final pages = {'Offer.pdf': Preview(onePixel, pages: 3)};
      final state = await open(tester, previews: FixturePreviews(pages));
      await chooseFiles(tester);
      expect(find.text('PDF, 3 pages'), findsOneWidget);
      pages['Offer.pdf'] = Preview(onePixel, pages: 4);
      final file = state.composer.files.single.id;
      await press(tester, 'options-$file');
      await press(tester, 'replace');
      expect(find.text('PDF, 4 pages'), findsOneWidget);
    });

    // Use: a person adds files on the same small phone.
    testWidgets('three sheets and their buttons fit a small phone', (
      tester,
    ) async {
      files.next = const [
        IncomingFile('Offer.pdf', 90000, '/a'),
        IncomingFile('Board.jpg', 240000, '/b'),
        IncomingFile('Members.xlsx', 14336, '/c'),
      ];
      final state = await open(tester, size: const Size(360, 740));
      await chooseFiles(tester);
      for (final file in state.composer.files) {
        final button = tester.getRect(byKey('remove-${file.id}'));
        expect(button.right, lessThanOrEqualTo(360));
        expect(byKey('remove-${file.id}').hitTestable(), findsOneWidget);
      }
    });

    // Use: the wrong file is taken out and wanted back, and the order matters.
    testWidgets('a sheet is moved by its menu, removed and brought back', (
      tester,
    ) async {
      files.next = const [
        IncomingFile('one.pdf', 10, '/1'),
        IncomingFile('two.pdf', 10, '/2'),
      ];
      final state = await open(tester);
      await chooseFiles(tester);
      List<String> names() => [for (final f in state.composer.files) f.label];
      final first = state.composer.files.first.id;
      await press(tester, 'options-$first');
      expect(
        tester.widget<PopupMenuItem<VoidCallback>>(byKey('left')).enabled,
        isFalse,
      );
      await press(tester, 'right');
      expect(names(), ['two.pdf', 'one.pdf']);
      await press(tester, 'remove-$first');
      expect(names(), ['two.pdf']);
      await press(tester, 'undo-remove');
      expect(names(), ['two.pdf', 'one.pdf']);
    });

    // Use: files are dragged over the window while a request is half written.
    testWidgets('the box says where to let go and keeps the words', (
      tester,
    ) async {
      for (final (language, here, count) in const [
        ('en-US', 'Drop it here', '3 files will be added to this request.'),
        ('id-ID', 'Lepas di sini', '3 file akan ditambahkan'),
      ]) {
        final state = await open(tester, language: language);
        await tester.enterText(box, 'Compare these');
        files.hold(3);
        await tester.pumpAndSettle();
        expect(find.text(here), findsOneWidget);
        expect(find.textContaining(count), findsOneWidget);
        expect(byKey('send').hitTestable(), findsNothing);
        // They go elsewhere.
        files.hold(0);
        await tester.pumpAndSettle();
        expect(find.text(here), findsNothing);
        expect(state.composer.text, 'Compare these');
        // They are let go here, and nothing is sent.
        files.hold(3);
        await tester.pump();
        files.drop(const [
          IncomingFile('a.pdf', 1, '/a'),
          IncomingFile('b.pdf', 1, '/b'),
          IncomingFile('c.pdf', 1, '/c'),
        ]);
        await tester.pumpAndSettle();
        expect(find.text(here), findsNothing);
        expect(state.composer.files, hasLength(3));
        expect(
          host.asked.map((r) => r['operation']),
          isNot(contains('Submit')),
        );
        // Typing goes on without a click.
        expect(
          tester.widget<TextField>(box).focusNode!.hasPrimaryFocus,
          isTrue,
        );
      }
    });
  });

  group('plus', () {
    // Use: a file Sandy made is to be changed again, days later.
    testWidgets('an earlier result goes along as the file it is', (
      tester,
    ) async {
      final state = await open(
        tester,
        turns: [
          turn(
            'm1',
            'Make a price list',
            work: work('finished'),
            reply: answer(
              'Done.',
              files: [file('Prices.pdf', 'application/pdf', pages: 2)],
            ),
          ),
          turn(
            'm2',
            'And a rota',
            work: work('finished'),
            reply: answer(
              'Done.',
              files: [file('Rota.xlsx', 'text/csv', version: 3)],
            ),
          ),
        ],
      );
      await press(tester, 'add');
      await press(tester, 'menu-results');
      final newest = tester.getRect(byKey('result-file_Rota.xlsx'));
      final older = tester.getRect(byKey('result-file_Prices.pdf'));
      expect(newest.top, lessThan(older.top));
      await press(tester, 'result-file_Rota.xlsx');
      expect(state.composer.files.single.label, 'Rota.xlsx');
      expect(state.composer.files.single.target, 'result');
      await say(tester, 'Swap Monday and Tuesday');
      expect((lastSent(host)['parts']! as List).last, {
        'kind': 'reference',
        'target': 'result',
        'id': 'file_Rota.xlsx',
        'version': '3',
      });
    });

    // Use: the program did not take a request. It says what goes along, and
    // still has it when it is changed.
    testWidgets('a request that is still here names the earlier result', (
      tester,
    ) async {
      // Made here, so that its answer comes at the time of this test.
      host = FakeHost();
      final state = await open(
        tester,
        turns: [
          turn(
            'm1',
            'Make a rota',
            work: work('finished'),
            reply: answer('Done.', files: [file('Rota.xlsx', 'text/csv')]),
          ),
        ],
      );
      await press(tester, 'add');
      await press(tester, 'menu-results');
      await press(tester, 'result-file_Rota.xlsx');
      await say(tester, 'Swap Monday and Tuesday');
      host.receipt.complete(const RefusedReply('request_too_large'));
      await tester.pump(const Duration(seconds: 1));
      expect(
        find.descendant(
          of: find.byType(SavedRequestView),
          matching: find.text('Rota.xlsx'),
        ),
        findsOneWidget,
      );
      await tester.tap(find.text('Edit'));
      await tester.pump(const Duration(seconds: 1));
      expect(state.composer.files.single.target, 'result');
    });

    // Use: an empty chat has no results yet, and the menu says so.
    testWidgets('without results the line for them only says so', (
      tester,
    ) async {
      await open(tester);
      await press(tester, 'add');
      expect(find.text('None yet'), findsOneWidget);
      await tester.tap(byKey('menu-results'));
      await tester.pumpAndSettle();
      expect(byKey('menu-back'), findsNothing);
    });

    // Use: photos are chosen among photos, and a page on the screen is handed
    // over as a picture.
    testWidgets('Photo offers photos or a picture of the screen', (
      tester,
    ) async {
      final photos = PhotoFiles([const IncomingFile('Shop.jpg', 9, '/s')]);
      files = photos;
      capture = FixtureCapture(
        files: [const IncomingFile('Screen.png', 9, '/p')],
      );
      final state = await open(tester);
      await press(tester, 'add');
      await press(tester, 'menu-photos');
      await press(tester, 'menu-choose-photos');
      expect(photos.asked, [true]);
      await press(tester, 'add');
      await press(tester, 'menu-photos');
      await press(tester, 'menu-screen');
      capture.finish();
      await tester.pumpAndSettle();
      expect(
        [for (final f in state.composer.files) f.label],
        ['Shop.jpg', 'Screen.png'],
      );
    });

    // Use: a person who does not use a mouse adds a file and writes on.
    testWidgets('the menu is used with the keyboard and gives it back', (
      tester,
    ) async {
      files.next = const [IncomingFile('one.pdf', 10, '/1')];
      final state = await open(tester);
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(byKey('menu-files'), findsOneWidget);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(byKey('menu-files'), findsNothing);
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(state.composer.files, hasLength(1));
      expect(tester.widget<TextField>(box).focusNode!.hasPrimaryFocus, isTrue);
    });
  });

  // Fault: a folder among the files, or a photo another app could not write.
  testWidgets('what could not be taken from a drop is told', (tester) async {
    for (final (language, one, more) in const [
      ('en-US', '1 dropped item could not be added', '2 dropped items'),
      ('id-ID', '1 yang ditaruh tidak bisa ditambahkan', '2 yang ditaruh'),
    ]) {
      await open(tester, language: language);
      files.drop(const [IncomingFile('a.pdf', 1, '/a')]);
      files.leaveOut(1);
      await tester.pumpAndSettle();
      expect(find.text(one), findsOneWidget);
      files.leaveOut(1);
      await tester.pump();
      expect(find.textContaining(more), findsOneWidget);
      // The next drag begins a count of its own.
      files.hold(1);
      files.hold(0);
      await tester.pump();
      expect(find.textContaining(more), findsNothing);
      await tester.pumpWidget(const SizedBox());
    }
  });

  // Use: a person follows the answer and finds it too much, or wrong.
  testWidgets('what was written stays after Stop, fainter than an answer', (
    tester,
  ) async {
    await open(
      tester,
      turns: [
        turn(
          'm1',
          'Six ways',
          work: {...work('stopped'), 'writing': 'First, the **tap'},
        ),
      ],
    );
    final words = find.textContaining('First, the tap', findRichText: true);
    expect(words, findsOneWidget);
    expect(
      tester.widget<RichText>(words).text.style!.color,
      SandyColors.light.muted,
    );
    expect(
      tester.getBottomLeft(words).dy,
      lessThanOrEqualTo(tester.getTopLeft(find.text('You stopped this')).dy),
    );
    expect(find.byType(TextCaret), findsNothing);
  });

  // Use: a person presses the plus or the pace and then goes on elsewhere.
  testWidgets('a press outside closes the menus of the box', (tester) async {
    await open(tester);
    for (final (button, inside) in const [
      ('add', 'menu-files'),
      ('pace', 'pace-careful'),
    ]) {
      for (final away in [const Offset(880, 200), const Offset(450, 20)]) {
        await tester.tap(byKey(button), kind: PointerDeviceKind.mouse);
        await tester.pumpAndSettle();
        expect(byKey(inside), findsOneWidget);
        await tester.tapAt(away, kind: PointerDeviceKind.mouse);
        await tester.pumpAndSettle();
        expect(byKey(inside), findsNothing, reason: '$button $away');
      }
      await tester.tap(byKey(button), kind: PointerDeviceKind.mouse);
      await tester.pumpAndSettle();
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(byKey(inside), findsNothing, reason: '$button Escape');
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  // Use: the plus menu is open and the person sends with Enter all the same.
  testWidgets('sending closes the menus of the box', (tester) async {
    for (final (button, inside) in const [
      ('add', 'menu-files'),
      ('pace', 'pace-careful'),
    ]) {
      final state = await open(tester);
      await tester.enterText(box, 'Hello');
      await tester.pump();
      await tester.tap(byKey(button));
      await tester.pumpAndSettle();
      expect(byKey(inside), findsOneWidget);
      host.receipt = Completer();
      state.send();
      await tester.pump(const Duration(seconds: 1));
      expect(lastSent(host)['parts'], isNotEmpty);
      expect(byKey(inside), findsNothing, reason: button);
    }
  });

  // Use: a file is taken out by mistake, brought back, and the person types on.
  testWidgets('after Undo the keyboard is in the box', (tester) async {
    files.next = const [IncomingFile('one.jpg', 10, '/1')];
    final state = await open(tester);
    await chooseFiles(tester);
    await press(tester, 'remove-${state.composer.files.single.id}');
    await press(tester, 'undo-remove');
    expect(tester.widget<TextField>(box).focusNode!.hasPrimaryFocus, isTrue);
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  // Fault: the first drive of the new box at 900x640. The sentence about who
  // gets the words ended in its middle, and nothing said that there was more.
  testWidgets('who gets the search words can be read at once', (tester) async {
    for (final language in ['en-US', 'id-ID']) {
      for (final search in ['off', 'on', 'ask']) {
        await open(tester, language: language);
        host.search = {
          'state': search,
          'readers': ['Parallel', 'Exa'],
          'research': true,
        };
        host.show();
        await tester.pump();
        await tester.tap(byKey('add'));
        await tester.pumpAndSettle();
        final menu = Scrollable.of(tester.element(byKey('search-switch')));
        expect(menu.position.maxScrollExtent, 0, reason: '$language $search');
        await tester.pumpWidget(const SizedBox());
      }
    }
  });

  // Owner, 28 December 2026: letters grow to one and a half times at most, and
  // the signs with them. The plus menu covered Send and hid who gets the words.
  testWidgets('the largest letters leave a phone in order', (tester) async {
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    for (final language in ['en-US', 'id-ID']) {
      for (final (scale, size) in [
        (1.0, const Size(390, 844)),
        (1.3, const Size(390, 844)),
        (2.0, const Size(390, 844)),
        (3.0, const Size(390, 844)),
      ]) {
        final reason = '$language x$scale';
        tester.platformDispatcher.textScaleFactorTestValue = scale;
        await open(tester, language: language, size: size);
        host.search = {
          'state': 'on',
          'readers': ['Parallel', 'Exa'],
          'research': true,
        };
        host.show();
        await tester.pump();
        await tester.tap(byKey('add'));
        await tester.pumpAndSettle();
        final row = byKey('search-switch');
        final grown = scale > 1.5 ? 1.5 : scale;
        expect(
          MediaQuery.textScalerOf(tester.element(row)).scale(10),
          closeTo(10 * grown, .01),
          reason: reason,
        );
        expect(
          tester
              .getSize(find.descendant(of: row, matching: find.byType(Icon)))
              .height,
          closeTo(20 * grown, .01),
          reason: reason,
        );
        final menu = Scrollable.of(tester.element(row));
        expect(menu.position.maxScrollExtent, 0, reason: reason);
        final panel = tester.getRect(find.byType(PlusMenu));
        for (final key in ['add', 'send']) {
          expect(
            panel.overlaps(tester.getRect(byKey(key))),
            isFalse,
            reason: '$reason $key',
          );
        }
        await tester.pumpWidget(const SizedBox());
      }
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  // Use: two messages are on the screen, one worked on and one waiting. Two
  // buttons that both say Stop do not say which stops what.
  testWidgets('a waiting message is cancelled by its own name', (tester) async {
    for (final (language, cancel) in const [
      ('en-US', 'Cancel this message'),
      ('id-ID', 'Batalkan pesan ini'),
    ]) {
      await open(
        tester,
        language: language,
        turns: [
          turn('m1', 'One', work: work('running')),
          turn('m2', 'Two', work: work('pending')),
        ],
      );
      expect(find.text(cancel), findsOneWidget);
      await tester.tap(find.text(cancel));
      await tester.pump();
      expect(host.controls.last, 'stop');
      await tester.pumpWidget(const SizedBox());
    }
  });

  // Use: files with long names that begin alike are told apart by their type.
  testWidgets('a long name keeps its end and its type', (tester) async {
    const name = 'Iuran warga bulan Desember 2026 RT 05.xlsx';
    files.next = const [IncomingFile(name, 10, '/1')];
    await open(tester);
    await chooseFiles(tester);
    final shown = tester.widget<Text>(find.textContaining('\u2026'));
    expect(shown.data, allOf(startsWith('Iuran'), endsWith('05.xlsx')));
    expect(shown.semanticsLabel, name);
  });

  // Fault: a name with a full stop and no type. All that follows the stop was
  // taken for its type, so the beginning was lost.
  testWidgets('a full stop in a name does not make a type', (tester) async {
    for (final (name, start) in const [
      ('Surat No. 12 tentang iuran warga', 'Surat No. 12'),
      ('Rekap.tar.gz iuran warga lama', 'Rekap.tar.gz'),
    ]) {
      files.next = [IncomingFile(name, 10, '/1')];
      await open(tester);
      await chooseFiles(tester);
      final shown = find.textContaining('\u2026');
      expect(tester.widget<Text>(shown).data, startsWith(start));
      expect(
        tester
            .renderObject<RenderParagraph>(
              find.descendant(of: shown, matching: find.byType(RichText)),
            )
            .didExceedMaxLines,
        isFalse,
      );
    }
  });

  // Use: files are dragged onto an empty chat. The sheets drawn for them must
  // not hide the line that says what to do.
  testWidgets('held files are drawn clear of the words above', (tester) async {
    files.next = const [IncomingFile('one.pdf', 10, '/1')];
    await open(tester, language: 'id-ID');
    // With a file in the box already, as it was seen.
    await chooseFiles(tester);
    files.hold(3);
    await tester.pump();
    final above = tester.getRect(find.textContaining('taruh file di sini'));
    final sheets = find.descendant(
      of: byKey('drop-here'),
      matching: find.byType(DecoratedBox),
    );
    for (final element in sheets.evaluate()) {
      final box_ = element.renderObject! as RenderBox;
      for (final corner in [Offset.zero, Offset(box_.size.width, 0)]) {
        expect(box_.localToGlobal(corner).dy, greaterThan(above.bottom));
      }
    }
  }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

  // Use: a person reads further up in a talk. The words do not run into the
  // frame of the box.
  testWidgets('the talk ends short of the box', (tester) async {
    for (final size in const [Size(900, 640), Size(390, 844)]) {
      await open(
        tester,
        size: size,
        turns: [
          for (var i = 0; i < 12; i++)
            turn(
              'm$i',
              'Request $i',
              work: work('finished'),
              reply: answer('.'),
            ),
        ],
      );
      final talk = tester.getRect(byKey('extras-chat'));
      final below = tester.getRect(find.byType(Composer));
      expect(
        below.top - talk.bottom,
        greaterThanOrEqualTo(12),
        reason: '$size',
      );
      await tester.pumpWidget(const SizedBox());
    }
  });

  // Fault: after a restore this computer has a longer name inside, and the box
  // showed it to the person.
  testWidgets('files on this computer go nowhere', (tester) async {
    for (final (name, says) in [
      (thisComputer, findsNothing),
      ('$thisComputer:a95d9903c865', findsNothing),
      ('Rented server', findsOneWidget),
    ]) {
      final transfer = FixtureTransfer(computer: name);
      addTearDown(transfer.dispose);
      await open(tester, transfer: transfer);
      files.drop(const [IncomingFile('a.png', 1, '/in/A/a.png')]);
      await tester.pumpAndSettle();
      expect(find.textContaining('These go to'), says, reason: name);
      await tester.pumpWidget(const SizedBox());
    }
  });

  // Use: a picture is pasted, the request is sent, and the app stays open for
  // days. Its private copy is no longer needed, unless it can come back.
  testWidgets('copies a sent request no longer needs are tidied', (
    tester,
  ) async {
    final tidied = <String>[];
    final transfer = FixtureTransfer(computer: thisComputer);
    addTearDown(transfer.dispose);
    // Made here, so that the test's clock carries its answer.
    host.receipt = Completer();
    final state = await open(tester, tidy: tidied.addAll, transfer: transfer);
    Future<void> arrive() async {
      await tester.pump(const Duration(seconds: 1));
      final sent = lastSent(host);
      final id = sent['clientMessageId']! as String;
      host.receipt.complete(SentReply(sent['commandId']! as String, id));
      host.receipt = Completer();
      await tester.pump();
      host.show(
        turns: [
          {...turn('x', 'Look'), 'messageId': id},
        ],
      );
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
    }

    files.drop(const [IncomingFile('a.png', 1, '/in/A/a.png')]);
    await tester.pumpAndSettle();
    await say(tester, 'Look');
    expect(tidied, isEmpty, reason: 'it still waits for the chat');
    await arrive();
    expect(tidied, ['/in/A/a.png']);
    tidied.clear();

    // One of two is taken out again before the request leaves.
    files.drop(const [
      IncomingFile('c.png', 1, '/in/C/c.png'),
      IncomingFile('d.png', 1, '/in/D/d.png'),
    ]);
    await tester.pumpAndSettle();
    await press(tester, 'remove-${state.composer.files.last.id}');
    await say(tester, 'Look at one');
    expect(tidied, isEmpty, reason: 'the request has not arrived');
    await arrive();
    expect(tidied, unorderedEquals(['/in/C/c.png', '/in/D/d.png']));
    tidied.clear();

    // Cut out of a later request, so paste can bring it back.
    files.drop(const [IncomingFile('b.png', 1, '/in/B/b.png')]);
    await tester.pumpAndSettle();
    await say(tester, 'Look again');
    await tester.pump(const Duration(seconds: 1));
    state.composer.addFiles(state.outbox.requests.single.files);
    await arrive();
    expect(tidied, isEmpty, reason: 'the box holds it');
  });

  // Owner (28 December 2026): research, "built in Sandy". It is for the one
  // message it was chosen for, shows until then and can be taken off again.
  testWidgets('research goes with the next message alone', (tester) async {
    const search = {
      'state': 'on',
      'readers': ['Parallel', 'Exa'],
    };
    for (final sent in [true, false]) {
      host = FakeHost()..search = {...search, 'research': true};
      await open(tester);
      expect(byKey('research-on'), findsNothing);
      await press(tester, 'add');
      await press(tester, 'research-switch');
      // The menu goes, and the box says that it is on.
      expect(byKey('research-switch'), findsNothing);
      expect(byKey('research-on'), findsOneWidget);
      if (!sent) {
        await press(tester, 'add');
        await press(tester, 'research-switch');
        expect(byKey('research-on'), findsNothing);
      }
      await say(tester, 'Compare the electric scooters sold here');
      expect(lastSent(host)['research'], sent ? true : null);
      expect(byKey('research-on'), findsNothing);
      await tester.pumpWidget(const SizedBox());
    }

    // Fault: an older program refuses what it does not know, and with search
    // turned off there is nothing to look into.
    for (final without in [
      search,
      {...search, 'state': 'off', 'research': true},
    ]) {
      host = FakeHost()..search = without;
      await open(tester);
      await press(tester, 'add');
      expect(byKey('menu-files'), findsOneWidget);
      expect(byKey('research-switch'), findsNothing);
      await tester.pumpWidget(const SizedBox());
    }
  });

  group('pace', () {
    // Use: a difficult job is asked for, and the next message about it too.
    testWidgets('the chosen pace goes with every request, also later', (
      tester,
    ) async {
      final store = DraftStore(tempDir());
      await open(tester, store: store);
      // Quick comes first.
      expect(find.text('Quick answer'), findsOneWidget);
      await press(tester, 'pace');
      await press(tester, 'pace-careful');
      await say(tester, 'Read the contract');
      expect(lastSent(host)['pace'], 'careful');
      expect(find.text('Careful answer'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());

      host = FakeHost()..brain = free;
      await open(tester, store: DraftStore(store.directory));
      expect(find.text('Careful answer'), findsOneWidget);
      await say(tester, 'Compare the offers');
      expect(
        [
          for (final r in host.asked)
            if (r['operation'] == 'SubmitMessage') r['pace'],
        ].last,
        'careful',
      );
    });

    // Fault: a first-time reader on 27 December 2026 did not understand the
    // one word on the button. A phone and large letters have no room for more.
    testWidgets('the button says more than one word where there is room', (
      tester,
    ) async {
      addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
      for (final (size, scale, language, words) in [
        (const Size(900, 640), 1.0, 'en-US', 'Quick answer'),
        (const Size(900, 640), 1.0, 'id-ID', 'Jawab cepat'),
        (const Size(900, 640), 2.0, 'id-ID', 'Jawab cepat'),
        (const Size(700, 640), 2.0, 'id-ID', 'Cepat'),
        (const Size(390, 844), 1.0, 'en-US', 'Quick'),
        (const Size(360, 740), 1.0, 'id-ID', 'Cepat'),
      ]) {
        tester.platformDispatcher.textScaleFactorTestValue = scale;
        await pumpApp(
          tester,
          DraftStore(tempDir()),
          size: size,
          languages: [language],
          host: FakeHost()..brain = free,
        );
        expect(
          find.descendant(of: byKey('pace'), matching: find.text(words)),
          findsOneWidget,
          reason: '$size $scale $language',
        );
      }
    });

    // Fault: the app is newer than the program, which refuses a field it does
    // not know. Without this no request would arrive at all.
    testWidgets('a program that knows no pace still gets the request', (
      tester,
    ) async {
      final older = OlderHost()..brain = free;
      host = older;
      final state = await open(tester);
      await say(tester, 'Hello');
      await tester.pump(const Duration(seconds: 1));
      final tries = [
        for (final r in older.asked)
          if (r['operation'] == 'SubmitMessage') r,
      ];
      expect(tries, hasLength(2));
      expect(tries.last, {...tries.first}..remove('pace'));
      expect(state.outbox.requests.single.delivered, isTrue);
    });

    // Fault: with ChatGPT the choice changes nothing, yet it promised care.
    testWidgets('with ChatGPT no pace is offered or sent', (tester) async {
      host.brain = ready;
      await open(tester);
      expect(byKey('pace'), findsNothing);
      await say(tester, 'Read the contract');
      expect(lastSent(host), isNot(contains('pace')));
    });
  });

  group('dictation', () {
    late DateTime now;
    setUp(() {
      now = DateTime.fromMillisecondsSinceEpoch(1766700000000);
      workClock = () => now;
    });
    tearDown(() => workClock = DateTime.now);

    /// Long enough that the next press is one of its own.
    void later([Duration time = const Duration(seconds: 1)]) =>
        now = now.add(time);

    // Owner: the person hears who gets the voice before the first recording,
    // and once per language on this device.
    testWidgets('who gets the voice is said before the first recording', (
      tester,
    ) async {
      final store = DraftStore(tempDir());
      capture.company = 'Apple';
      final started = <CapturePhase>[];
      capture.states.listen((s) => started.add(s.phase));
      final state = await open(tester, store: store, language: 'id-ID');
      await press(tester, 'mic');
      expect(
        find.text('Suara Anda dikirim ke Apple untuk diubah menjadi tulisan'),
        findsOneWidget,
      );
      await press(tester, 'dictation-cancel');
      expect(started, isEmpty, reason: 'nothing was recorded');
      expect(byKey('dictation'), findsNothing);

      await press(tester, 'mic');
      later();
      await press(tester, 'dictation-use');
      expect(started, [CapturePhase.recording]);
      await press(tester, 'dictation-cancel');
      state.composer.load(const Content());
      await tester.pumpWidget(const SizedBox());

      await open(tester, store: DraftStore(store.directory), language: 'id-ID');
      await press(tester, 'mic');
      expect(started.last, CapturePhase.recording);
      await press(tester, 'dictation-cancel');

      // The same device has no consent for speech in another language.
      await tester.pumpWidget(const SizedBox());
      await open(tester, store: DraftStore(store.directory), language: 'en-US');
      final before = started.length;
      await press(tester, 'mic');
      expect(find.textContaining('Apple'), findsOneWidget);
      expect(started, hasLength(before));
      await press(tester, 'dictation-cancel');

      // Another company is another question.
      capture.company = 'Example';
      await press(tester, 'mic');
      expect(find.textContaining('Example'), findsOneWidget);
    });

    // Use: a request is half written and the rest is spoken into the middle.
    testWidgets('spoken words go where the caret was and are never sent', (
      tester,
    ) async {
      final state = await open(tester);
      await typeValue(
        tester,
        const TextEditingValue(
          text: 'Order for Friday',
          selection: TextSelection.collapsed(offset: 5),
        ),
      );
      await press(tester, 'mic');
      capture.hear('two sacks of rise', settled: 9);
      await tester.pump();
      final words = find.byWidgetPredicate(
        (w) => w is RichText && w.text.toPlainText().contains('rise'),
      );
      // What may still change is lighter, and stands between the written words.
      final spans = <(String, Color?)>[];
      tester.widget<RichText>(words).text.visitChildren((span) {
        if (span is TextSpan && span.text != null) {
          spans.add((span.text!, span.style?.color));
        }
        return true;
      });
      expect(spans, [
        ('Order ', null),
        ('two sacks', null),
        (' of rise', SandyColors.light.muted),
        (' for Friday', null),
      ]);
      later();
      await press(tester, 'dictation-use');
      expect(state.composer.text, 'Order two sacks of rice for Friday');
      expect(byKey('dictation'), findsNothing);
      expect(
        host.asked.map((r) => r['operation']),
        isNot(contains('SubmitMessage')),
      );
      // The next Enter is a press of its own.
      later();
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pump();
      expect(host.asked.map((r) => r['operation']), contains('SubmitMessage'));
    }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

    // Misuse: a double click on the microphone would say yes to sending the
    // voice away before the sentence about it can be read.
    testWidgets('the second half of a double press is no yes', (tester) async {
      final slow = capture = SlowCapture()..company = 'Apple';
      await open(tester);
      await press(tester, 'mic');
      later(const Duration(milliseconds: 120));
      await press(tester, 'dictation-use');
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      expect(slow.calls, isEmpty);
      later();
      await press(tester, 'dictation-use');
      expect(slow.calls, ['start']);
    });

    // Fault: a double click on the microphone where nothing has to be asked.
    // "Use this text" then stands under the pointer.
    testWidgets('the second half of a double press ends no recording', (
      tester,
    ) async {
      final slow = capture = SlowCapture();
      await open(tester);
      await press(tester, 'mic');
      slow.hear('');
      await tester.pump();
      later(const Duration(milliseconds: 120));
      await press(tester, 'dictation-use');
      expect(slow.calls, ['start']);
      later();
      await press(tester, 'dictation-use');
      expect(slow.calls, ['start', 'finish']);
    });

    // Fault: the clock of the computer is set back after a dictation.
    testWidgets('a clock that was set back does not hold a request', (
      tester,
    ) async {
      await open(tester);
      await press(tester, 'mic');
      later();
      await press(tester, 'dictation-use');
      later(const Duration(hours: -1));
      await tester.tap(byKey('send'));
      await tester.pump();
      expect(lastSent(host)['parts'], isNotEmpty);
    });

    // Fault: the last words take a while, so the button is pressed again, and
    // Send then stands where it was. Dictation never sends.
    testWidgets('a second press on Use this text sends nothing', (
      tester,
    ) async {
      final slow = capture = SlowCapture();
      final state = await open(tester);
      await press(tester, 'mic');
      slow.hear('two sacks');
      await tester.pump();
      later();
      await tester.tap(byKey('dictation-use'));
      await tester.pump();
      expect(
        tester.widget<FilledButton>(byKey('dictation-use')).onPressed,
        isNull,
      );
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      expect(slow.calls, ['start', 'finish']);
      slow.end('two sacks');
      await tester.pump();
      later(const Duration(milliseconds: 200));
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await press(tester, 'send');
      expect(state.composer.text, 'two sacks');
      expect(
        host.asked.map((r) => r['operation']),
        isNot(contains('SubmitMessage')),
      );
      later();
      await tester.tap(byKey('send'));
      await tester.pump();
      expect(lastSent(host)['parts'], isNotEmpty);
    }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

    // Misuse: the person says Cancel while macOS asks for the microphone, and
    // then allows it. Nothing may listen after a no.
    testWidgets('a no holds while the computer still asks', (tester) async {
      final slow = capture = SlowCapture()..company = 'Apple';
      await open(tester);
      await press(tester, 'mic');
      later();
      await press(tester, 'dictation-use');
      await press(tester, 'dictation-cancel');
      expect(slow.calls, ['start', 'cancel']);
      expect(byKey('dictation'), findsNothing);
    });

    // Fault: no microphone, no connection, or a recognizer that cannot run.
    testWidgets('a computer that cannot listen says so', (tester) async {
      for (final (language, words) in const [
        ('en-US', 'Sandy cannot listen right now'),
        ('id-ID', 'Sandy tidak bisa mendengarkan sekarang'),
      ]) {
        final slow = capture = SlowCapture();
        await open(tester, language: language);
        await press(tester, 'mic');
        slow.end('', failed: true);
        await tester.pumpAndSettle();
        expect(find.text(words), findsOneWidget);
        await press(tester, 'dictation-cancel');
      }
    });

    // Fault: macOS waits for an answer to its own questions before it records.
    testWidgets('the seconds begin with the recording', (tester) async {
      final slow = capture = SlowCapture();
      await open(tester);
      await press(tester, 'mic');
      later(const Duration(seconds: 20));
      slow.hear('');
      await tester.pump();
      expect(find.text('0 seconds'), findsOneWidget);
    });

    // Use: U17. A person who does not see the screen has to hear that Sandy
    // listens, and that dropped files arrived.
    testWidgets('a screen reader hears of listening and of files', (
      tester,
    ) async {
      final handle = tester.ensureSemantics();
      await open(tester, language: 'id-ID');
      tester.takeAnnouncements();
      files.drop(const [
        IncomingFile('a.pdf', 1, '/a'),
        IncomingFile('b.pdf', 1, '/b'),
      ]);
      await tester.pumpAndSettle();
      expect(tester.takeAnnouncements().map((a) => a.message), ['2 file']);
      await press(tester, 'mic');
      capture.hear('beras');
      await tester.pump();
      expect(tester.takeAnnouncements().map((a) => a.message), [
        'Sandy mendengarkan',
      ]);
      final focused = tester.getSemantics(
        find.byWidgetPredicate(
          (w) => w is Semantics && w.properties.focused == true,
        ),
      );
      expect(focused.label, startsWith('Sandy mendengarkan'));
      handle.dispose();
    });

    // Use: U17. Somebody who tabs to Stop while dictating keeps that place.
    testWidgets('new words leave the keyboard where it was put', (
      tester,
    ) async {
      final slow = capture = SlowCapture();
      await open(
        tester,
        turns: [turn('m1', 'Make the rota', work: work('running'))],
      );
      await press(tester, 'mic');
      slow.hear('one');
      await tester.pump();
      final stop = Focus.of(tester.element(find.text('Stop')));
      stop.requestFocus();
      await tester.pump();
      slow.hear('one two');
      await tester.pump();
      expect(stop.hasPrimaryFocus, isTrue);
    });

    // Use: the person changes their mind, says nothing, or once said no to the
    // microphone.
    testWidgets('a dictation that brings nothing leaves the text as it was', (
      tester,
    ) async {
      capture = FixtureCapture();
      final state = await open(tester);
      await tester.enterText(box, 'Hello');
      await press(tester, 'mic');
      capture.hear('something');
      await tester.pump();
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(byKey('dictation'), findsNothing);
      expect(state.composer.text, 'Hello');

      await press(tester, 'mic');
      later();
      await press(tester, 'dictation-use');
      expect(find.text('No voice was heard'), findsOneWidget);
      await press(tester, 'dictation-cancel');

      capture.deny = true;
      await press(tester, 'mic');
      expect(find.textContaining('Microphone access'), findsOneWidget);
      await press(tester, 'dictation-cancel');
      expect(state.composer.text, 'Hello');
      expect(tester.widget<TextField>(box).focusNode!.hasPrimaryFocus, isTrue);
    });

    // Use: the language is changed while files, words and a pace are there.
    testWidgets('a change of language loses nothing of the box', (
      tester,
    ) async {
      files.next = const [IncomingFile('one.pdf', 10, '/1')];
      final state = await open(tester);
      await tester.enterText(box, 'Compare these');
      await chooseFiles(tester);
      await press(tester, 'pace');
      await press(tester, 'pace-careful');
      await press(tester, 'mic');
      capture.hear('and the third');
      await tester.pump();
      await chooseLanguage(tester, 'id');
      expect(find.text('Jawab teliti', skipOffstage: false), findsOneWidget);
      expect(find.text('Pakai tulisan ini'), findsOneWidget);
      expect(
        find.textContaining('and the third', findRichText: true),
        findsOneWidget,
      );
      expect(state.composer.text, 'Compare these');
      expect(state.composer.files.single.label, 'one.pdf');
    });
  });

  group('while Sandy works', () {
    late DateTime now;
    setUp(() {
      now = DateTime.fromMillisecondsSinceEpoch(1766700000000);
      workClock = () => now;
    });
    tearDown(() => workClock = DateTime.now);

    Map<String, Object?> running({
      List<Object?> steps = const [],
      Map<String, Object?>? doing,
      String? writing,
      bool began = true,
    }) => {
      ...work('running', doing: doing),
      if (began) 'began': 1766700000000 - 16000,
      if (steps.isNotEmpty) 'steps': steps,
      'writing': ?writing,
    };
    const steps = [
      {'kind': 'read', 'count': 3, 'millis': 1200},
      {'kind': 'write', 'file': 'Rota.pdf', 'millis': 9100},
      {'kind': 'run', 'millis': 61000, 'failed': true},
    ];

    // Use: "lama sekali ya pakai openrouter free?" A person who waits sees what
    // was done, what is done now, and how long it has been.
    testWidgets('every step has its time and the present one is bold', (
      tester,
    ) async {
      for (final (language, seen, present, far, later) in const [
        (
          'en-US',
          ['Reading 3 files', '1 second', 'Making Rota.pdf', '9 seconds'],
          'Searching for opening hours',
          'Sandy is working, 16 seconds so far',
          'Sandy is working, 1 minute so far',
        ),
        (
          'id-ID',
          ['Membaca 3 file', '1 detik', 'Membuat Rota.pdf', '9 detik'],
          'Mencari opening hours',
          'Sandy bekerja, sudah 16 detik',
          'Sandy bekerja, sudah 1 menit',
        ),
      ]) {
        now = DateTime.fromMillisecondsSinceEpoch(1766700000000);
        await open(
          tester,
          language: language,
          turns: [
            turn(
              'm1',
              'Make the rota',
              work: running(
                steps: steps,
                doing: {'kind': 'internet', 'words': 'opening hours'},
              ),
            ),
          ],
        );
        for (final words in seen) {
          expect(find.text(words), findsOneWidget, reason: words);
        }
        final bold = find.textContaining(present).evaluate().single.widget;
        expect((bold as Text).style!.fontWeight, FontWeight.w600);
        expect(find.text(far), findsOneWidget);
        // Nothing is heard from the program; the app counts by itself.
        now = now.add(const Duration(seconds: 50));
        await tester.pump(const Duration(seconds: 1));
        expect(find.textContaining(later), findsOneWidget);
      }
      await tester.tap(byKey('stop'));
      await tester.pump();
      expect(host.controls, ['stop']);
    });

    // Fault: Sandy is moved or removed while a job runs. Seen in the second
    // look on 26 December 2026: nothing worked any more, and the window still
    // counted the seconds beside a Stop that did nothing.
    testWidgets('without a helper nothing says that Sandy works', (
      tester,
    ) async {
      for (final why in NoHelper.values) {
        await open(
          tester,
          turns: [
            turn(
              'm1',
              'Make the rota',
              work: running(steps: steps, writing: 'Week one'),
            ),
          ],
        );
        host.news.add(UnreachableReply(why));
        await tester.pumpAndSettle();
        for (final gone in [
          find.byType(WorkingLine),
          find.byType(TextCaret),
          byKey('stop'),
          find.text('Writing the answer'),
          find.text('Sandy is thinking'),
        ]) {
          expect(gone, findsNothing, reason: '$why');
        }
        // What was done until then stays as it stood.
        expect(find.text('Making Rota.pdf'), findsOneWidget);
        expect(find.text('9 seconds'), findsOneWidget);
        expect(find.text('Week one', findRichText: true), findsOneWidget);
        host.show();
        await tester.pumpAndSettle();
        expect(find.byType(WorkingLine), findsOneWidget, reason: '$why');
        expect(find.text('Writing the answer'), findsOneWidget);
      }
    });

    // Fault: the drive of 26 December 2026. The steps went when the answer was
    // there, and what was read moved up by their height.
    testWidgets('the steps stay with the answer until the next message', (
      tester,
    ) async {
      for (final (language, wrote) in const [
        ('en-US', 'Writing the answer'),
        ('id-ID', 'Menulis jawaban'),
      ]) {
        for (final (last, reply) in [
          (work('finished'), answer('The rota is ready.')),
          (
            {...work('stopped'), 'steps': steps, 'writing': 'The rota is'},
            null,
          ),
        ]) {
          await open(
            tester,
            language: language,
            turns: [
              turn(
                'm1',
                'Make the rota',
                work: {
                  ...running(steps: steps, writing: 'The rota'),
                  'since': 1766700000000,
                },
              ),
            ],
          );
          final all = tester.getSize(find.byType(Progress));
          expect(find.text(wrote), findsOneWidget);
          now = DateTime.fromMillisecondsSinceEpoch(1766700000000 + 23000);
          host.show(
            turns: [
              {...turn('m1', 'Make the rota', work: last), 'reply': ?reply},
            ],
          );
          await tester.pumpAndSettle();
          expect(find.byType(WorkingLine), findsNothing);
          // It is a step like the others now, with its seconds.
          expect(tester.getSize(find.byType(Progress)), all);
          expect(find.text(wrote), findsOneWidget);
          expect(find.textContaining('Rota.pdf'), findsOneWidget);
          expect(find.textContaining('23 '), findsOneWidget);
          expect(
            find.byIcon(Icons.stop_rounded),
            reply == null ? findsOneWidget : findsNothing,
          );
          host.receipt = Completer();
          await say(tester, 'Now for July');
          await tester.pump(const Duration(seconds: 1));
          expect(find.byType(Progress, skipOffstage: false), findsNothing);
          await open(
            tester,
            language: language,
            turns: [...host.turns, turn('m2', 'Now for July')],
          );
          expect(find.byType(Progress, skipOffstage: false), findsNothing);
        }
      }
    });

    // Fault: the same drive. After Stop the chat did not say what had been done
    // until then.
    testWidgets('after Stop the steps say what was done', (tester) async {
      await open(
        tester,
        turns: [
          turn(
            'm1',
            'Make the rota',
            work: running(steps: steps, doing: {'kind': 'run'}),
          ),
        ],
      );
      expect(find.text('Working with a small program'), findsOneWidget);
      host.show(
        turns: [
          turn(
            'm1',
            'Make the rota',
            work: {...work('stopped'), 'steps': steps},
          ),
        ],
      );
      await tester.pumpAndSettle();
      expect(find.text('Reading 3 files'), findsOneWidget);
      expect(find.text('Making Rota.pdf'), findsOneWidget);
      expect(find.textContaining('You stopped this'), findsOneWidget);
      // What was cut off is not said to be done, nor is an answer.
      expect(find.text('Working with a small program'), findsNothing);
      expect(find.text('Writing the answer'), findsNothing);
    });

    // Fault: a review of 27 December 2026. Somebody who came back to a job that
    // waited, or had stopped, did not see what had been done for it.
    testWidgets('who comes back sees what was done until then', (tester) async {
      final asks = asking('the first search asks');
      for (final (newest, state) in [
        (false, {...asks, 'steps': steps}),
        (false, {...work('paused'), 'steps': steps}),
        (false, {...work('interrupted'), 'steps': steps}),
        (true, {...work('stopped'), 'steps': steps}),
      ]) {
        final why = '${state['state']}';
        final turns = [
          turn('m1', 'Make the rota', work: state),
          if (!newest) turn('m2', 'And one for July', work: work('pending')),
        ];
        final made = find.text('Making Rota.pdf', skipOffstage: false);
        final store = DraftStore(tempDir());
        await open(tester, turns: turns, store: store);
        expect(made, findsOneWidget, reason: why);
        // Another message takes only what is over.
        host.receipt = Completer();
        await say(tester, 'Thank you');
        await tester.pump(const Duration(seconds: 1));
        host.show(turns: turns);
        await tester.pump(const Duration(seconds: 1));
        expect(made, newest ? findsNothing : findsOneWidget, reason: why);
        // Also when the app is opened again before that message has left.
        await open(tester, turns: turns, store: DraftStore(store.directory));
        expect(made, newest ? findsNothing : findsOneWidget, reason: why);
      }
    });

    // Fault: the drive of 27 December 2026. A tick stood beside the file, and
    // the person looked for it. The program throws away what a stopped job made.
    testWidgets('a stopped job says that its files were not kept', (
      tester,
    ) async {
      Object? made(String kind, {String? file, bool failed = false}) => {
        'kind': kind,
        'file': ?file,
        'millis': 900,
        if (failed) 'failed': true,
      };
      for (final (language, only, files) in const [
        (
          'en-US',
          'You stopped this',
          'You stopped this. Files made until then were not kept',
        ),
        (
          'id-ID',
          'Anda menghentikan ini',
          'Anda menghentikan ini. File yang sudah dibuat tidak disimpan',
        ),
      ]) {
        for (final (steps, line) in [
          ([made('write', file: 'Rota.pdf')], files),
          // A program makes files too, also one that ended with an error.
          ([made('run', file: 'Rota.xlsx')], files),
          ([made('run', file: 'Rota.xlsx', failed: true)], files),
          // Nothing was made here.
          (<Object?>[], only),
          ([made('read', file: 'Names.csv'), made('run')], only),
          ([made('write', file: 'Rota.pdf', failed: true)], only),
        ]) {
          // Also after closing and opening.
          await open(
            tester,
            language: language,
            turns: [
              turn(
                'm1',
                'Make the rota',
                work: {...work('stopped'), 'steps': steps},
              ),
            ],
          );
          expect(find.text(line), findsOneWidget, reason: '$steps');
        }
      }
    });

    // Fault: the same drive. Three files were made and the step named only the
    // first.
    testWidgets('several files made in one go are said as a number', (
      tester,
    ) async {
      for (final (language, three, one) in const [
        ('en-US', 'Making 3 files', 'Making Rota.pdf'),
        ('id-ID', 'Membuat 3 file', 'Membuat Rota.pdf'),
      ]) {
        const write = {'kind': 'write', 'file': 'Rota.pdf'};
        await open(
          tester,
          language: language,
          turns: [
            turn(
              'm1',
              'Make the lists',
              work: running(
                steps: [
                  {...write, 'count': 3, 'millis': 900},
                  {'kind': 'run', 'millis': 900},
                ],
                doing: write,
              ),
            ),
          ],
        );
        expect(find.text(three), findsOneWidget);
        expect(find.text(one), findsOneWidget);
      }
    });

    // Use: Sandy looks through many files, and the present step was far below
    // the edge.
    testWidgets('of many steps the last four are shown', (tester) async {
      for (final (language, one, five) in const [
        ('en-US', '1 earlier step', '5 earlier steps'),
        ('id-ID', '1 langkah sebelumnya', '5 langkah sebelumnya'),
      ]) {
        List<Object?> now(int done) => [
          turn(
            'm1',
            'Add them up',
            work: running(
              steps: [
                for (var i = 0; i < done; i++)
                  {'kind': 'read', 'file': '$i.csv', 'millis': 900},
              ],
              doing: {'kind': 'run'},
            ),
          ),
        ];
        await open(tester, language: language, turns: now(4));
        expect(byKey('older-steps'), findsNothing);
        host.show(turns: now(5));
        await tester.pump();
        await tester.pump();
        expect(find.text(one), findsOneWidget);
        host.show(turns: now(9));
        await tester.pump();
        await tester.pump();
        expect(find.textContaining('.csv'), findsNWidgets(4));
        expect(find.textContaining('4.csv'), findsNothing);
        final line = tester.getTopLeft(find.text(five));
        await tester.tap(find.text(five));
        await tester.pump();
        await tester.pump();
        expect(find.textContaining('.csv'), findsNWidgets(9));
        expect(tester.getTopLeft(find.text(five)), line);
        await tester.tap(find.text(five));
        await tester.pump();
        expect(find.textContaining('.csv'), findsNWidgets(4));
      }
    });

    // Fault: a program that knows none of the new fields.
    testWidgets('an older program shows the work without a time', (
      tester,
    ) async {
      await open(
        tester,
        turns: [
          turn(
            'm1',
            'Make the rota',
            work: running(
              began: false,
              doing: {'kind': 'read', 'file': 'a.csv'},
            ),
          ),
        ],
      );
      expect(find.text('Sandy is working'), findsOneWidget);
      expect(find.text('Reading a.csv'), findsOneWidget);
      expect(byKey('stop'), findsOneWidget);
    });

    List<Object?> talk(Map<String, Object?> last) => [
      for (var i = 0; i < 12; i++)
        turn('m$i', 'Request $i', work: work('finished'), reply: answer('.')),
      last,
    ];
    String written(int lines) => [
      'Start here',
      for (var i = 1; i < lines; i++) 'Day $i of the month',
    ].join('\n\n');

    /// Shows [turns] and looks at every frame until they stand there: a place
    /// put right one frame later is seen as a shake.
    Future<void> steady(
      WidgetTester tester,
      List<Object?> turns,
      Finder read,
      String why,
    ) async {
      final at = tester.getTopLeft(read).dy;
      host.show(turns: turns);
      for (var frame = 0; frame < 3; frame++) {
        await tester.pump();
        expect(tester.getTopLeft(read).dy, closeTo(at, 1), reason: why);
      }
    }

    List<Object?> writes(int lines, {List<Object?> after = steps}) => talk(
      turn(
        'm12',
        'Plan',
        work: running(steps: after, writing: written(lines)),
      ),
    );

    // Use: a person looks something up further up while Sandy writes.
    testWidgets('a reader who scrolled up is left there', (tester) async {
      await open(tester, turns: writes(1));
      // Not so far that what Sandy writes is no longer laid out.
      await tester.drag(byKey('extras-chat'), const Offset(0, 450));
      await tester.pumpAndSettle();
      final words = tester
          .widget<EditableText>(
            find
                .descendant(
                  of: byKey('extras-chat'),
                  matching: find.byType(EditableText),
                )
                .hitTestable()
                .first,
          )
          .controller
          .text;
      expect(words, startsWith('Request '));
      for (final lines in [5, 30, 60]) {
        await steady(tester, writes(lines), find.text(words), '$lines');
      }
    });

    // Fault: a chat with long answers is built again every second.
    testWidgets('a second that passes builds only its own words', (
      tester,
    ) async {
      await open(
        tester,
        turns: talk(turn('m12', 'Plan', work: running(steps: steps))),
      );
      final built = <Type>{};
      debugOnRebuildDirtyWidget = (e, _) => built.add(e.widget.runtimeType);
      addTearDown(() => debugOnRebuildDirtyWidget = null);
      now = now.add(const Duration(seconds: 1));
      await tester.pump(const Duration(seconds: 1));
      expect(find.text('Sandy is working, 17 seconds so far'), findsOneWidget);
      expect(built, contains(Elapsed));
      expect(built, isNot(contains(ChatTurn)));
      expect(built, isNot(contains(GeneralScreen)));
      debugOnRebuildDirtyWidget = null;
    });

    // Use: the next message is written while Sandy works on the first.
    testWidgets('a message sent meanwhile does not move the answer', (
      tester,
    ) async {
      await open(
        tester,
        turns: talk(
          turn(
            'm12',
            'Plan',
            work: running(steps: steps, writing: written(3)),
          ),
        ),
      );
      expect(find.text('Write your next message'), findsOneWidget);
      await say(tester, 'And Sunday off');
      await tester.pump(const Duration(seconds: 1));
      expect(find.text('And Sunday off').hitTestable(), findsOneWidget);
      expect(byKey('stop').hitTestable(), findsOneWidget);
    });
  });
}
