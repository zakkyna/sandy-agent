import 'dart:async';
import 'dart:convert';

import 'package:flutter/rendering.dart' show RenderParagraph;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/ways.dart';

import 'backup_test.dart' show FixtureBackups;
import 'support.dart';

final Map<String, dynamic> _exchange =
    (fixture('way-exchanges.json')! as List).first as Map<String, dynamic>;

class _WayHost implements HostClient {
  final Map<String, dynamic> chat =
      (jsonDecode(jsonEncode(_exchange['reply'])) as Map)['chat']
          as Map<String, dynamic>;
  final news = StreamController<HostReply>.broadcast();
  final asked = <Map<String, Object?>>[];
  String? refusal;

  /// The reply waits for it.
  Completer<void>? slow;

  /// Another kept way, or one that is only proposed.
  void add(String id, {bool kept = true, String? replaces}) => ways.add({
    ...ways.first as Map<String, dynamic>,
    'wayId': id,
    'name': 'Letter $id',
    'kept': kept,
    'replaces': ?replaces,
  });
  List<dynamic> get ways => chat['ways'] as List;
  HostReply get view => decodeReply({
    'protocol': {'major': 1, 'minor': 0},
    'status': 'ok',
    'chat': chat,
  });
  @override
  Stream<HostReply> get updates => news.stream;
  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    if (request['operation'] == 'GetChat') return view;
    if (request['operation'] != 'ControlWay') {
      return const RefusedReply('unavailable');
    }
    asked.add(request);
    await slow?.future;
    if (refusal != null) return RefusedReply(refusal!);
    final way = ways.firstWhere((one) => one['wayId'] == request['wayId']);
    if (request['control'] == 'delete') {
      ways.remove(way);
    } else {
      way['kept'] = true;
      way['how'] = request['how'] ?? way['how'];
    }
    return view;
  }
}

Future<_WayHost> _start(
  WidgetTester tester, {
  bool kept = false,
  bool allActions = false,
  String language = 'en-US',
  Size size = const Size(800, 800),
}) async {
  final host = _WayHost();
  host.chat['brain'] = {'state': 'ready'};
  host.chat['turns'][0]['reply'] = {
    'text': 'Login works again.',
    'files': <Object?>[],
    'did': <Object?>[],
  };
  host.ways.first['kept'] = kept;
  if (allActions) {
    final clock = (fixture('clock-exchanges.json')! as List).first;
    final schedules = jsonDecode(
      jsonEncode(clock['reply']['chat']['schedules']),
    );
    schedules[0]['on'] = true;
    host.chat['schedules'] = schedules;
  }
  await pumpApp(
    tester,
    DraftStore(tempDir()),
    host: host,
    ports: Ports(backups: allActions ? FixtureBackups() : null),
    languages: [language],
    size: size,
  );
  host.news.add(host.view);
  await tester.pumpAndSettle();
  // Until a press counts.
  await tester.pump(const Duration(seconds: 1));
  return host;
}

Future<void> _press(WidgetTester tester, String control) async {
  final button = find.byKey(Key('way-$control-way_1')).last;
  await tester.ensureVisible(button);
  await tester.pump(const Duration(seconds: 1));
  await tester.tap(button);
  await tester.pumpAndSettle();
}

void main() {
  // Use: the app sends what the host's recorded exchange has.
  test('asks as the protocol fixture does', () {
    expect(
      controlWay(
        authorityGeneration: '1',
        wayId: 'way_1',
        control: 'keep',
        how: 'At most five lines.',
        seen: 'r1',
      ),
      _exchange['request'],
    );
    final way = (decodeReply(_exchange['reply']) as ChatReply).ways.single;
    expect((way.name, way.kept), ('Report for the client', true));
  });

  // Use: the person sees all of what would be kept, and decides.
  testWidgets('shows all of a proposal and keeps or drops it', (tester) async {
    for (final (language, ask, keep, no) in [
      ('en-US', 'Keep this way?', 'Keep', 'No'),
      ('id-ID', 'Simpan cara ini?', 'Simpan', 'Tidak'),
    ]) {
      for (final yes in [true, false]) {
        final host = await _start(tester, language: language);
        final way = host.ways.first as Map;
        expect(find.text(ask), findsOneWidget);
        expect(find.textContaining(way['name'] as String), findsOneWidget);
        expect(find.textContaining(way['when'] as String), findsOneWidget);
        expect(find.text(way['how'] as String), findsOneWidget);
        expect(find.text(keep), findsOneWidget);
        expect(find.text(no), findsOneWidget);
        expect(find.byKey(const Key('ways-open')), findsNothing);
        await _press(tester, yes ? 'keep' : 'delete');
        expect(host.asked.single['control'], yes ? 'keep' : 'delete');
        expect(host.asked.single['seen'], way['revision']);
        expect(find.byType(WayCard), yes ? findsOneWidget : findsNothing);
        expect(
          find.byKey(const Key('ways-open')),
          yes ? findsOneWidget : findsNothing,
        );
        await tester.pumpWidget(const SizedBox());
      }
    }
  });

  // Use: the rules are not quite right, and later no longer wanted.
  testWidgets('changes the words and deletes on the page', (tester) async {
    final host = await _start(tester, kept: true);
    // The card under the answer leads to the page with its words open.
    await _press(tester, 'edit');
    final rules = find.byKey(const Key('way-rules-way_1'));
    await tester.enterText(rules, 'Three lines.');
    host.refusal = 'unavailable';
    await _press(tester, 'save');
    // Not saved: nothing the person wrote is lost.
    expect(find.textContaining('Not saved'), findsWidgets);
    expect(find.text('Three lines.'), findsOneWidget);
    host.refusal = null;
    await _press(tester, 'save');
    expect(host.asked.last['how'], 'Three lines.');
    expect(rules, findsNothing);
    await _press(tester, 'delete');
    expect(host.asked.last['control'], 'delete');
    expect(find.byType(WaysPage), findsNothing);
  });

  // Fault: an eleventh does not fit, and the card says what to do. With room it
  // was changed in another window.
  testWidgets('explains why it was not kept', (tester) async {
    for (final (others, why) in [
      (10, 'At most 10 ways'),
      (1, 'in the meantime'),
    ]) {
      final host = await _start(tester);
      for (var n = 0; n < others; n++) {
        host.add('way_x$n');
      }
      host.news.add(host.view);
      await tester.pumpAndSettle();
      host.refusal = 'conflict';
      await _press(tester, 'keep');
      expect(host.asked.single['seen'], host.ways.first['revision']);
      expect(find.textContaining(why), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
    }
  });

  // Fault: another window changes the way after this card was drawn. No and Delete
  // still name the card that the person saw.
  testWidgets('names the card that was shown on No and Delete', (tester) async {
    for (final kept in [false, true]) {
      final host = await _start(tester, kept: kept);
      final shown = host.ways.first['revision'];
      host.ways.first['revision'] = 'r9';
      await _press(tester, 'delete');
      expect(host.asked.single['control'], 'delete');
      expect(host.asked.single['seen'], shown);
      expect(host.asked.single['seen'], isNot('r9'));
      await tester.pumpWidget(const SizedBox());
    }
  });

  // Fault: a replacement arrives while the person is still holding the button.
  testWidgets('a held press cannot accept or delete a changed way', (
    tester,
  ) async {
    for (final (action, revision) in [
      ('keep', 'r3'),
      ('delete', 'r3'),
      ('keep', 'r2'),
    ]) {
      final host = await _start(tester);
      final button = find.byKey(Key('way-$action-way_1'));
      await tester.ensureVisible(button);
      await tester.pump(const Duration(seconds: 1));
      final finger = await tester.startGesture(tester.getCenter(button));
      await tester.pump();
      host.ways.first['how'] = 'Use ten lines.';
      host.ways.first['revision'] = revision;
      host.news.add(host.view);
      await tester.pumpAndSettle();
      expect(find.text('Use ten lines.'), findsOneWidget);
      await tester.pump(const Duration(seconds: 1));
      await finger.up();
      await tester.pumpAndSettle();
      expect(host.asked, isEmpty);
      await _press(tester, action);
      expect(host.asked.single['seen'], revision);
      expect(host.asked.single['control'], action);
      await tester.pumpWidget(const SizedBox());
    }
  });

  // Fault: the finger lands during the guard and lifts just after it ends.
  testWidgets('a press begun too soon cannot keep or delete a way', (
    tester,
  ) async {
    for (final action in ['keep', 'delete']) {
      final host = await _start(tester);
      final button = find.byKey(Key('way-$action-way_1'));
      await tester.ensureVisible(button);
      await tester.pump();
      host.ways.first['revision'] = 'r3';
      host.ways.first['how'] = 'Use ten lines.';
      host.news.add(host.view);
      await tester.pump();
      await tester.pump();
      expect(find.text('Use ten lines.'), findsOneWidget);
      await tester.pump(const Duration(milliseconds: 450));
      final finger = await tester.startGesture(tester.getCenter(button));
      await tester.pump(const Duration(milliseconds: 100));
      await finger.up();
      await tester.pumpAndSettle();
      expect(host.asked, isEmpty);
      await _press(tester, action);
      expect(host.asked.single['seen'], 'r3');
      expect(host.asked.single['control'], action);
      await tester.pumpWidget(const SizedBox());
    }
  });

  // Use: Sandy proposes a better one of a name that is kept. The person sees what
  // goes before they press.
  testWidgets('shows the rules that go', (tester) async {
    final host = await _start(tester);
    host.ways.first['replaces'] = 'No greeting.';
    host.news.add(host.view);
    await tester.pumpAndSettle();
    expect(find.text('No greeting.'), findsOneWidget);
    expect(find.textContaining('Replaces'), findsOneWidget);
  });

  // Fault: while the person writes, another window deletes the way above this one
  // and changes this one. Their words stay, and they see what they would replace.
  testWidgets('keeps the words being written', (tester) async {
    final host = await _start(tester, kept: true);
    host.ways.insert(0, {...host.ways.first as Map, 'wayId': 'way_0'});
    host.news.add(host.view);
    await tester.pumpAndSettle();
    await _press(tester, 'edit');
    final rules = find.byKey(const Key('way-rules-way_1'));
    await tester.enterText(rules, 'Three lines.');
    host.ways.removeAt(0);
    host.ways.first['how'] = 'Four lines.';
    host.ways.first['revision'] = 'r9';
    host.news.add(host.view);
    await tester.pumpAndSettle();
    expect(find.text('Three lines.'), findsOneWidget);
    expect(
      find.descendant(
        of: find.byType(WaysPage),
        matching: find.text('Four lines.'),
      ),
      findsOneWidget,
    );
    await _press(tester, 'save');
    expect(host.asked.last['how'], 'Three lines.');
    expect(host.asked.last['seen'], 'r9');
  });

  // Fault: the reply is slow, and the person goes on writing.
  testWidgets('takes no words while it saves', (tester) async {
    final host = await _start(tester, kept: true);
    await _press(tester, 'edit');
    final rules = find.byKey(const Key('way-rules-way_1'));
    await tester.enterText(rules, 'Three lines.');
    host.slow = Completer();
    await _press(tester, 'save');
    expect(tester.widget<TextField>(rules).readOnly, isTrue);
    host.slow!.complete();
    await tester.pumpAndSettle();
    expect(rules, findsNothing);
  });

  // Fault: the program counts an emoji of several parts as several characters.
  testWidgets('counts as the program does', (tester) async {
    final host = await _start(tester, kept: true);
    await _press(tester, 'edit');
    final rules = find.byKey(const Key('way-rules-way_1'));
    final save = find.byKey(const Key('way-save-way_1'));
    await tester.enterText(rules, '\u{1f1ee}\u{1f1e9}' * 401);
    await tester.pump();
    expect(find.textContaining('at most 800'), findsOneWidget);
    expect(tester.widget<TextButton>(save).onPressed, isNull);
    await tester.enterText(rules, '\u{1f1ee}\u{1f1e9}' * 400);
    await tester.pump();
    expect(find.text('800/800'), findsOneWidget);
    await _press(tester, 'save');
    expect(host.asked.last['how'], hasLength(1600));
  });

  // Use: ten ways are kept, and the person changes the last from its card.
  testWidgets('opens the one that was pressed', (tester) async {
    final host = await _start(tester, kept: true);
    for (var n = 0; n < 9; n++) {
      host.ways.insert(0, {
        ...host.ways.first as Map,
        'wayId': 'way_x$n',
        'messageId': 'msg_other',
      });
    }
    host.news.add(host.view);
    await tester.pumpAndSettle();
    await _press(tester, 'edit');
    final rules = find.byKey(const Key('way-rules-way_1'));
    expect(rules.hitTestable(), findsOneWidget);
  });

  // Fault, U17: all the controls compete for the same strip of space.
  testWidgets('the header stays readable with saved ways and schedules', (
    tester,
  ) async {
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
    for (final language in ['id-ID', 'en-US']) {
      for (final width in [320.0, 360.0, 481.0, 800.0, 1280.0]) {
        for (final scale in [1.0, 2.0]) {
          tester.platformDispatcher.textScaleFactorTestValue = scale;
          await _start(
            tester,
            kept: true,
            allActions: true,
            language: language,
            size: Size(width, 780),
          );
          final why = '$language, $width at $scale';
          expect(tester.takeException(), isNull, reason: why);
          for (final key in [
            'schedules-open',
            'ways-open',
            'find-open',
            'brain',
            'backup',
            'language',
          ]) {
            final button = find.byKey(Key(key)).hitTestable();
            expect(button, findsOneWidget, reason: '$why, $key');
            expect(
              tester.getSize(button).width,
              greaterThanOrEqualTo(44),
              reason: '$why, $key',
            );
          }
          final name = tester.renderObject<RenderParagraph>(
            find.text('Sandy').first,
          );
          expect(
            name.getMaxIntrinsicWidth(double.infinity),
            lessThanOrEqualTo(name.size.width + 0.1),
            reason: why,
          );
          final tag = find.text(
            language == 'id-ID' ? 'Asisten AI Anda' : 'Your AI assistant',
          );
          if (width == 1280) expect(tag, findsOneWidget, reason: why);
          for (final line in tester.renderObjectList<RenderParagraph>(tag)) {
            expect(line.didExceedMaxLines, isFalse, reason: why);
          }
        }
      }
    }
  });

  // Use U17: large letters fit on a narrow phone in both languages.
  testWidgets('fits a narrow phone with large letters', (tester) async {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
    for (final language in ['id-ID', 'en-US']) {
      await _start(
        tester,
        kept: true,
        language: language,
        size: const Size(360, 740),
      );
      await tester.tap(find.byKey(const Key('ways-open')));
      await tester.pumpAndSettle();
      await _press(tester, 'edit');
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox());
    }
  });
}
