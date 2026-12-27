import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/ways.dart';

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
  await pumpApp(
    tester,
    DraftStore(tempDir()),
    host: host,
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

  // Fault: an eleventh does not fit, and the card says what to do.
  testWidgets('explains the limit', (tester) async {
    final host = await _start(tester);
    host.refusal = 'conflict';
    await _press(tester, 'keep');
    expect(find.textContaining('At most 10 ways'), findsOneWidget);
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
