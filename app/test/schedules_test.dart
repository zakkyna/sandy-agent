import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/schedules.dart';

import 'support.dart';

Map<String, dynamic> fixtureChat() =>
    (jsonDecode(
          jsonEncode((fixture('clock-exchanges.json')! as List).first['reply']),
        ) as Map<String, dynamic>)['chat']
        as Map<String, dynamic>;

class ClockHost implements HostClient {
  ClockHost(this.chat);
  final Map<String, dynamic> chat;
  final news = StreamController<HostReply>.broadcast();
  final asked = <Map<String, Object?>>[];
  String? refusal;
  Completer<HostReply>? held;
  HostReply get view => decodeReply({
    'protocol': {'major': 1, 'minor': 0},
    'status': 'ok',
    'chat': chat,
  });
  @override
  Stream<HostReply> get updates => news.stream;
  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    asked.add(request);
    if (request['operation'] == 'GetChat') return view;
    if (request['operation'] != 'ControlSchedule') {
      return const RefusedReply('unavailable');
    }
    if (held case final pending?) return pending.future;
    if (refusal != null) return RefusedReply(refusal!);
    final schedules = chat['schedules'] as List;
    final schedule = schedules.firstWhere(
      (s) => s['scheduleId'] == request['scheduleId'],
    );
    if (request['control'] == 'delete') {
      schedules.remove(schedule);
    } else {
      schedule['on'] = request['control'] == 'on';
      schedule['next'] = '2026-12-28T07:00';
    }
    return view;
  }
}

Future<ClockHost> start(
  WidgetTester tester, {
  bool on = false,
  String language = 'en-US',
  Size size = const Size(800, 800),
}) async {
  final chat = fixtureChat();
  chat['brain'] = {'state': 'ready'};
  chat['turns'] = [
    {
      'messageId': 'msg_1',
      'parts': [
        {
          'kind': 'text',
          'text': 'Weather for my bicycle ride',
          'marks': <Object?>[],
        },
      ],
      'reply': {
        'text': 'I can do that.',
        'files': <Object?>[],
        'did': <Object?>[],
      },
    },
  ];
  chat['schedules'][0]['on'] = on;
  final host = ClockHost(chat);
  await pumpApp(
    tester,
    DraftStore(tempDir()),
    host: host,
    languages: [language],
    size: size,
  );
  host.news.add(host.view);
  await tester.pump();
  await tester.pump(const Duration(seconds: 1));
  return host;
}

void main() {
  // Use U28: the host's recorded daily word and its late request can be read.
  test('reads the clock protocol fixture', () {
    final reply = decodeReply(
      (fixture('clock-exchanges.json')! as List).first['reply'],
    ) as ChatReply;
    expect(reply.schedules.single.id, 'sch_1');
    expect(reply.turns.last.clock!.late, DateTime(2026, 12, 28, 9));
    final json = fixtureChat();
    json['schedules'].add({...json['schedules'][0], 'days': 'unknown'});
    json['schedules'].add({...json['schedules'][0], 'at': '25:00'});
    final read = decodeReply({
      'protocol': {'major': 1},
      'status': 'ok',
      'chat': json,
    }) as ChatReply;
    expect(read.schedules.length, 1);
  });

  // Use U28: daily, weekdays, one weekday, rent day and one date in both languages.
  testWidgets('names each kind of day', (tester) async {
    for (final language in ['en-US', 'id-ID']) {
      await pumpApp(tester, DraftStore(tempDir()), languages: [language]);
      final t = AppLocalizations.of(
        tester.element(find.byType(Scaffold).first),
      );
      final id = language.startsWith('id');
      final cases = id
          ? {
              'daily': 'Setiap hari pukul 07.00',
              'weekdays': 'Setiap Senin sampai Jumat pukul 07.00',
              'wednesday': 'Setiap Rabu pukul 07.00',
              'monthly:15': 'Setiap tanggal 15 pukul 07.00',
              '2026-12-31': 'Kamis, 31 Desember 2026 pukul 07.00',
            }
          : {
              'daily': 'Every day at 07:00',
              'weekdays': 'Monday to Friday at 07:00',
              'wednesday': 'Every Wednesday at 07:00',
              'monthly:15': 'Every month on day 15 at 07:00',
              '2026-12-31': 'Thursday, 31 December 2026 at 07:00',
            };
      for (final entry in cases.entries) {
        expect(whenWords(t, t.localeName, entry.key, '07:00'), entry.value);
      }
    }
  });

  // Use U28 and Fault U04: a press turns on the daily word, or deletes it.
  testWidgets('turn on and delete', (tester) async {
    final host = await start(tester);
    expect(find.byKey(const Key('schedules-open')), findsNothing);
    await tester.tap(find.byKey(const Key('schedule-on-sch_1')));
    await tester.pump();
    expect(host.asked.last['scheduleId'], 'sch_1');
    expect(find.textContaining('On. Next:'), findsOneWidget);
    expect(find.byKey(const Key('schedules-open')), findsOneWidget);
    await tester.tap(find.byKey(const Key('schedules-open')));
    await tester.pumpAndSettle();
    await tester.pump(const Duration(milliseconds: 500));
    await tester.tap(find.byKey(const Key('schedule-off-sch_1')).last);
    await tester.pumpAndSettle();
    expect(find.text('Delete'), findsOneWidget);
  });

  // Fault U04: an unrecorded answer and both reasons for a conflict stay visible.
  testWidgets('shows refusal and an answer that was not stored', (
    tester,
  ) async {
    final host = await start(tester);
    for (final code in ['conflict', 'unavailable']) {
      host.refusal = code;
      await tester.tap(find.byKey(const Key('schedule-on-sch_1')));
      await tester.pump();
      expect(
        find.textContaining(
          code == 'conflict' ? 'That time is over' : 'Not saved',
        ),
        findsWidgets,
      );
    }
  });

  // Fault U28: the computer was asleep when the word was due.
  testWidgets('explains a late scheduled request', (tester) async {
    final host = await start(tester, on: true);
    host.chat['turns'][0]['clock'] = {
      'planned': '2026-12-28T07:00',
      'late': '2026-12-28T09:12',
    };
    host.news.add(host.view);
    await tester.pump();
    expect(find.textContaining('the Mac was asleep or off'), findsOneWidget);
  });
  // Use U28: saying no removes a proposed reminder without turning it on.
  testWidgets('no deletes the offer', (tester) async {
    final host = await start(tester);
    await tester.tap(find.byKey(const Key('schedule-delete-sch_1')));
    await tester.pump();
    expect(host.asked.last['control'], 'delete');
    expect(find.byKey(const Key('schedule-delete-sch_1')), findsNothing);
  });

  // Fault U17: a card that appears under a hand ignores the first press.
  testWidgets('ignores an early press', (tester) async {
    final host = await start(tester);
    host.chat['schedules'][0]['scheduleId'] = 'new';
    host.news.add(host.view);
    await tester.pump();
    final before = host.asked.length;
    await tester.tap(find.byKey(const Key('schedule-on-new')));
    await tester.pump();
    expect(host.asked.length, before);
    await tester.pump(const Duration(milliseconds: 500));
    await tester.tap(find.byKey(const Key('schedule-on-new')));
    await tester.pump();
    expect(host.asked.last['scheduleId'], 'new');
  });

  // Fault U28: ten active reminders prevent an eleventh from starting.
  testWidgets('explains the ten schedule limit', (tester) async {
    final host = await start(tester);
    final original = host.chat['schedules'][0] as Map<String, dynamic>;
    host.chat['schedules'].addAll(
      List.generate(
        10,
        (i) => {
          ...original,
          'scheduleId': 'active$i',
          'messageId': 'other',
          'on': true,
        },
      ),
    );
    host.refusal = 'conflict';
    host.news.add(host.view);
    await tester.pump();
    await tester.tap(find.byKey(const Key('schedule-on-sch_1')));
    await tester.pump();
    expect(find.textContaining('At most 10 schedules'), findsOneWidget);
  });

  // Use U17: large letters fit on a narrow phone in both languages.
  testWidgets('fits a narrow phone with large letters', (tester) async {
    for (final language in ['id-ID', 'en-US']) {
      tester.platformDispatcher.textScaleFactorTestValue = 2;
      final host = await start(
        tester,
        on: true,
        language: language,
        size: const Size(360, 740),
      );
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await tester.tap(find.byKey(const Key('schedules-open')));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(const SizedBox());
      await host.news.close();
    }
    tester.platformDispatcher.clearTextScaleFactorTestValue();
  });
  // Fault U04: a slow response leaves both choices at rest until it arrives.
  testWidgets('waits for the answer before accepting another press', (
    tester,
  ) async {
    final host = await start(tester);
    host.held = Completer<HostReply>();
    await tester.tap(find.byKey(const Key('schedule-on-sch_1')));
    await tester.pump();
    final on = tester.widget<TextButton>(
      find.byKey(const Key('schedule-on-sch_1')),
    );
    final no = tester.widget<TextButton>(
      find.byKey(const Key('schedule-delete-sch_1')),
    );
    expect(on.onPressed, isNull);
    expect(no.onPressed, isNull);
    host.held!.complete(host.view);
    await tester.pump();
    await tester.pump();
    expect(
      tester
          .widget<TextButton>(find.byKey(const Key('schedule-on-sch_1')))
          .onPressed,
      isNotNull,
    );
  });
}
