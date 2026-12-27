import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/sandy_logo.dart';

import 'backup_test.dart' show FixtureBackups;
import 'chat_test.dart' show FakeHost, turn, work, answer;
import 'support.dart';

final _logo = find.byKey(const Key('sandy-logo'));
final _message = find.byKey(const Key('sandy-message'));
final _visor = find.descendant(
  of: find.byType(SandyLogo),
  matching: find.byType(CustomPaint),
);

class _FullStore extends DraftStore {
  _FullStore(super.directory);

  @override
  bool saveSettings(Settings settings) =>
      settings.logo.message.isEmpty && super.saveSettings(settings);
}

// Look for mint light at one point on the actual screen, independent of the
// launcher art, the device's pixel density or the presence of a system font.
Future<bool> _lit(WidgetTester tester, int x, int y) async {
  final painter = tester.widget<CustomPaint>(_visor).painter!;
  final recorder = ui.PictureRecorder();
  painter.paint(Canvas(recorder), const Size.square(100));
  final picture = recorder.endRecording();
  final lit = await tester.runAsync(() async {
    final image = await picture.toImage(100, 100);
    final bytes = await image.toByteData();
    image.dispose();
    return bytes!.getUint8((y * 100 + x) * 4 + 1) > 200;
  });
  picture.dispose();
  return lit!;
}

Future<void> _open(WidgetTester tester) async {
  expect(_logo, findsOneWidget);
  await tester.tap(_logo);
  await tester.pumpAndSettle();
}

void main() {
  // Fault: an old or damaged display setting must not displace the device ID.
  test('invalid display data leaves the other preferences alone', () {
    final dir = tempDir();
    File('${dir.path}/settings.json').writeAsStringSync(
      '{"language":"id","deviceId":"here","logo":{"speed":0,'
      '"message":"${"a" * 33}"}}',
    );
    final settings = DraftStore(dir).settings();
    expect(settings.deviceId, 'here');
    expect(settings.language, 'id');
    expect(settings.logo.message, isEmpty);
    expect(settings.logo.speed, 1);
    expect(LogoSettings.read(null).motion, isTrue);
  });

  // Owner, U16: customize Sandy on this device without changing a request.
  testWidgets('the logo previews a local message and keeps it after restart', (
    tester,
  ) async {
    final dir = tempDir();
    final state = await pumpApp(tester, DraftStore(dir), languages: ['id-ID']);
    await tester.enterText(find.byKey(const Key('composer')), 'Catatan');
    await _open(tester);
    expect(find.text('Tampilan Sandy'), findsOneWidget);
    await tester.tapAt(
      tester.getTopRight(find.byType(Slider)) + const Offset(-12, 20),
    );
    await tester.pump();
    expect(find.text('150%'), findsOneWidget);
    await tester.enterText(_message, 'Halo Sandy');
    await tester.tap(find.text('Simpan'));
    await tester.pumpAndSettle();
    expect(state.composer.text, 'Catatan');
    expect(state.outbox.requests, isEmpty);
    await restart(tester, dir);
    await _open(tester);
    expect(find.text('Halo Sandy'), findsOneWidget);
    expect(find.text('150%'), findsOneWidget);
    await tester.enterText(_message, 'Discard me');
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    await _open(tester);
    expect(find.text('Halo Sandy'), findsOneWidget);
    expect(find.text('Discard me'), findsNothing);
  });

  // Fault: a full disk keeps the editor open and the old eyes in use.
  testWidgets('a failed save can be cancelled without applying the preview', (
    tester,
  ) async {
    final store = _FullStore(tempDir());
    await pumpApp(tester, store);
    await _open(tester);
    await tester.enterText(_message, 'New text');
    await tester.tap(find.text('Save'));
    await tester.pump();
    expect(find.text('Not saved. Try again'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(
      tester.widget<SandyLogo>(find.byType(SandyLogo)).settings.message,
      isEmpty,
    );
    expect(store.settings().logo.message, isEmpty);
  });

  // Owner: changing the speed previews the blink straight away.
  testWidgets(
    'a new speed blinks once without waiting through the idle pause',
    (tester) async {
      Future<void> view(double speed) => tester.pumpWidget(
        MaterialApp(
          home: Center(
            child: SandyLogo(size: 100, settings: LogoSettings(speed: speed)),
          ),
        ),
      );
      await view(1);
      expect(await _lit(tester, 37, 44), isTrue);
      await view(1.5);
      await tester.pump(const Duration(milliseconds: 80));
      expect(await _lit(tester, 37, 44), isFalse);
      await tester.pump(const Duration(milliseconds: 80));
      expect(await _lit(tester, 37, 44), isTrue);
      await tester.pumpWidget(const SizedBox());
    },
  );

  // Owner: the eyes follow real work, never a stale or unrelated reply.
  testWidgets('only a matching answer earns a brief smile', (tester) async {
    final host = FakeHost();
    await pumpApp(tester, DraftStore(tempDir()), host: host);
    expect(await _lit(tester, 37, 49), isTrue);
    Future<void> show(String id, String state) async {
      host.show(
        turns: [
          turn(
            id,
            'Question',
            work: work(state),
            reply: state == 'finished' ? answer('Answer') : null,
          ),
        ],
      );
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 250));
    }

    await show('a', 'running');
    expect(await _lit(tester, 50, 49), isTrue);
    await show('b', 'finished');
    expect(await _lit(tester, 37, 49), isTrue);
    await show('c', 'running');
    await show('c', 'finished');
    expect(await _lit(tester, 37, 49), isFalse);
    expect(await _lit(tester, 37, 45), isTrue);
    await tester.pump(const Duration(seconds: 2));
    expect(await _lit(tester, 37, 49), isTrue);
  });

  // Owner: speech takes priority over an idle message.
  testWidgets('dictation shows a wave instead of the idle words', (
    tester,
  ) async {
    final store = DraftStore(tempDir());
    store.saveSettings(Settings(logo: const LogoSettings(message: 'Hello')));
    await pumpApp(
      tester,
      store,
      host: FakeHost(),
      ports: Ports(capture: FixtureCapture()),
    );
    await tester.tap(find.byKey(const Key('mic')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 200));
    expect(tester.widget<SandyLogo>(find.byType(SandyLogo)).listening, isTrue);
    expect(await _lit(tester, 32, 49), isTrue);
    expect(await _lit(tester, 68, 49), isTrue);
  });

  // Owner, U17: motion on the device takes precedence over the saved choice.
  testWidgets('pause, resume and respect reduced motion', (tester) async {
    final store = DraftStore(tempDir());
    await pumpApp(tester, store);
    await _open(tester);
    await tester.tap(find.byType(Switch));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    expect(store.settings().logo.motion, isFalse);
    expect(_visor, findsNothing);
    await _open(tester);
    await tester.tap(find.byType(Switch));
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    expect(_visor, findsOneWidget);
    tester.platformDispatcher.accessibilityFeaturesTestValue =
        const FakeAccessibilityFeatures(disableAnimations: true);
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    await tester.pumpAndSettle();
    await _open(tester);
    expect(_visor, findsNothing);
    expect(
      tester.widget<SwitchListTile>(find.byType(SwitchListTile)).onChanged,
      isNull,
    );
    expect(store.settings().logo.motion, isTrue);
  });

  // Use, U17: long header labels must leave every action reachable.
  testWidgets('the portrait leaves room for the language and chat menus', (
    tester,
  ) async {
    await pumpApp(tester, DraftStore(tempDir()), size: const Size(320, 640));
    expect(tester.takeException(), isNull);
    expect(find.text('Sandy'), findsOneWidget);
    expect(find.byKey(const Key('language')).hitTestable(), findsOneWidget);
    final host = FakeHost();
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      ports: Ports(backups: FixtureBackups()),
      size: const Size(520, 800),
    );
    host.show(
      turns: [
        turn('a', 'Question', work: work('finished'), reply: answer('Answer')),
      ],
    );
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    for (final key in [
      'sandy-logo',
      'find-open',
      'brain',
      'backup',
      'language',
    ]) {
      expect(find.byKey(Key(key)).hitTestable(), findsOneWidget);
    }
  });

  // Owner, U17: the picture and its controls fit on a small phone.
  testWidgets('the logo remains usable at large text sizes', (tester) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearAllTestValues);
    await pumpApp(tester, DraftStore(tempDir()), size: const Size(320, 480));
    expect(find.text('Sandy'), findsOneWidget);
    await _open(tester);
    expect(tester.getSize(_logo).shortestSide, greaterThanOrEqualTo(48));
    expect(tester.takeException(), isNull);
    await tester.ensureVisible(find.text('Save'));
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    expect(_message, findsNothing);
  });
}
