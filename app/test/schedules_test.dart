import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/l10n/app_localizations.dart';
import 'package:sandy/plus.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/schedules.dart';

import 'chat_test.dart';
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

Future<void> tell(WidgetTester tester, ClockHost host) async {
  host.news.add(host.view);
  await tester.pump();
  await tester.pump();
}

class FakeClock implements ClockPort {
  final told = <String>[];
  bool opens = false;
  @override
  Future<void> stay(bool on) async => told.add('stay $on');
  @override
  Future<void> askNews() async => told.add('ask');
  @override
  Future<void> news(String title, String text) async =>
      told.add('$title: $text');
  @override
  Future<bool> opensAtStart() async => opens;
  @override
  Future<bool> openAtStart(bool on) async => opens = on;
}

Future<ClockHost> start(
  WidgetTester tester, {
  ClockPort? clock,
  bool on = false,
  String language = 'en-US',
  Size size = const Size(800, 800),
}) async {
  final chat = fixtureChat();
  chat['brain'] = {'state': 'ready'};
  chat['turns'] = <Object?>[
    <String, Object?>{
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
    ports: Ports(clock: clock),
  );
  await tell(tester, host);
  // Until a press counts.
  await tester.pump(const Duration(seconds: 1));
  return host;
}

Future<void> press(WidgetTester tester, String control, String id) async {
  final button = find.byKey(Key('schedule-$control-$id')).last;
  await tester.ensureVisible(button);
  await tester.pump();
  await tester.tap(button);
  await tester.pump();
}

void main() {
  // Use U28: the host's recorded daily word and its late request can be read.
  test('reads the clock protocol fixture', () {
    final reply = decodeReply(
      (fixture('clock-exchanges.json')! as List).first['reply'],
    ) as ChatReply;
    expect(reply.schedules.single.id, 'sch_1');
    expect(reply.turns.last.clock!.late, DateTime(2026, 12, 28, 9));
    expect(reply.turns.last.clock!.missed, 3);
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

  // Fault, U28: missed counts use the right singular and plural in both languages.
  testWidgets('names missed times in both languages', (tester) async {
    for (final language in ['en-US', 'id-ID']) {
      await pumpApp(tester, DraftStore(tempDir()), languages: [language]);
      final t = AppLocalizations.of(
        tester.element(find.byType(Scaffold).first),
      );
      final indonesian = language.startsWith('id');
      expect(
        t.scheduleEarlierMissed(1),
        indonesian
            ? '1 jadwal sebelumnya terlewat: Mac tidur atau mati, atau Sandy belum dibuka.'
            : '1 earlier time was missed: the Mac was asleep or off, or Sandy was not open yet.',
      );
      expect(
        t.scheduleEarlierMissed(3),
        indonesian
            ? '3 jadwal sebelumnya terlewat: Mac tidur atau mati, atau Sandy belum dibuka.'
            : '3 earlier times were missed: the Mac was asleep or off, or Sandy was not open yet.',
      );
    }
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
    await press(tester, 'on', 'sch_1');
    expect(host.asked.last['scheduleId'], 'sch_1');
    expect(find.textContaining('Turned on. Next:'), findsOneWidget);
    expect(find.byKey(const Key('schedules-open')), findsOneWidget);
    await tester.tap(find.byKey(const Key('schedules-open')));
    await tester.pumpAndSettle();
    await tester.pump(const Duration(milliseconds: 500));
    await press(tester, 'off', 'sch_1');
    await tester.pumpAndSettle();
    expect(find.text('Delete'), findsOneWidget);
    // With the last one the page goes too.
    await press(tester, 'delete', 'sch_1');
    await tester.pumpAndSettle();
    expect(find.byType(SchedulesPage), findsNothing);
  });

  // Fault, U28: the words of the answer would push a card down that stood there
  // before them.
  testWidgets('waits for the end of the answer', (tester) async {
    final host = await start(tester);
    final turn = host.chat['turns'][0] as Map<String, dynamic>;
    final reply = turn.remove('reply');
    turn['work'] = work('running');
    await tell(tester, host);
    expect(find.byType(ScheduleCard), findsNothing);
    turn['reply'] = reply;
    turn['work'] = work('finished');
    await tell(tester, host);
    expect(find.byType(ScheduleCard), findsOneWidget);
  });

  // Use, U28: the window is closed when the word of the day comes.
  testWidgets('runs on without a window and tells what came', (tester) async {
    final clock = FakeClock();
    final host = await start(tester, clock: clock);
    expect(clock.told, isEmpty);
    await press(tester, 'on', 'sch_1');
    expect(clock.told, ['stay true', 'ask']);

    Map<String, dynamic> sent(String id, Map<String, Object?> more) => {
      'messageId': id,
      'parts': [
        {'kind': 'text', 'text': 'Teach me a word', 'marks': <Object?>[]},
      ],
      'clock': {'planned': '2026-12-28T07:00'},
      ...more,
    };
    final reply = host.chat['turns'][0]['reply'];
    final turns = host.chat['turns'] as List;
    clock.told.clear();
    // Who has Sandy in front sees it there.
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    turns.add(sent('seen', {'reply': reply}));
    await tell(tester, host);
    tester.binding
      ..handleAppLifecycleStateChanged(AppLifecycleState.inactive)
      ..handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    final long = {
      'text': List.filled(60, 'A line.').join('\n\n'),
      'files': <Object?>[],
      'did': <Object?>[],
    };
    turns.last['reply'] = long;
    turns.add(sent('new', {'work': work('running')}));
    await tell(tester, host);
    expect(clock.told, isEmpty);
    turns.last
      ..['work'] = work('finished')
      ..['reply'] = reply;
    await tell(tester, host);
    await tell(tester, host);
    turns.add(sent('stuck', {'work': work('needs_review')}));
    await tell(tester, host);
    expect(clock.told, [
      'A scheduled result is ready: Sent by a schedule at 07:00',
      'A scheduled request did not work out: Sent by a schedule at 07:00',
    ]);
    clock.told.clear();
    host.chat['schedules'][0]['on'] = false;
    await tell(tester, host);
    expect(clock.told, ['stay false']);
    tester.binding
      ..handleAppLifecycleStateChanged(AppLifecycleState.inactive)
      ..handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    // Who opens the window then sees what the news was about.
    await tester.pumpAndSettle();
    final newest = find.text('Teach me a word').last;
    expect(tester.getTopLeft(newest).dy, inInclusiveRange(60, 300));
  });

  // Fault, U28: a retry stays quiet; its later result is news before stopping.
  testWidgets('waits for retry and reports the final result before leaving', (
    tester,
  ) async {
    final clock = FakeClock();
    final host = await start(tester, on: true, clock: clock);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    final turns = host.chat['turns'] as List;
    final turn = <String, dynamic>{
      'messageId': 'retry',
      'parts': [
        {'kind': 'text', 'text': 'Private request', 'marks': <Object?>[]},
      ],
      'clock': {'planned': '2026-12-28T07:00'},
      'work': {
        ...work('needs_review', trouble: {'code': 'offline'}),
        'goOnAt': 2000000000000,
      },
    };
    turns.add(turn);
    host.chat['schedules'][0]['on'] = false;
    clock.told.clear();
    await tell(tester, host);
    expect(clock.told, isEmpty);
    turn['work'] = work('needs_review');
    await tell(tester, host);
    expect(clock.told, [
      'A scheduled request did not work out: Sent by a schedule at 07:00',
      'stay false',
    ]);
    turn['work'] = work('running');
    await tell(tester, host);
    turn['work'] = work('finished');
    turn['reply'] = host.chat['turns'][0]['reply'];
    await tell(tester, host);
    expect(clock.told.sublist(2), [
      'stay true',
      'A scheduled result is ready: Sent by a schedule at 07:00',
      'stay false',
    ]);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
  });

  // Fault, U28: what came while Sandy was closed is in the chat, not news.
  testWidgets('says nothing of what is there at the start', (tester) async {
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    final clock = FakeClock();
    final chat = fixtureChat()..['brain'] = {'state': 'ready'};
    chat['turns'][0]['clock'] = {'planned': '2026-12-28T07:00'};
    chat['turns'][0]['reply'] ??= {
      'text': 'Sora.',
      'files': <Object?>[],
      'did': <Object?>[],
    };
    final host = ClockHost(chat);
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      ports: Ports(clock: clock),
    );
    await tell(tester, host);
    expect(clock.told.where((one) => !one.startsWith('stay')), isEmpty);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
  });

  // Fault, U28: after a restart nothing goes until Sandy is open again.
  testWidgets('opens when the Mac starts, if the person wants', (tester) async {
    final clock = FakeClock();
    await start(tester, on: true, clock: clock);
    await tester.tap(find.byKey(const Key('schedules-open')));
    await tester.pumpAndSettle();
    SwitchSign sign() => tester.widget(find.byType(SwitchSign));
    expect(sign().on, isFalse);
    await tester.tap(find.byKey(const Key('open-at-start')));
    await tester.pumpAndSettle();
    expect(clock.opens, isTrue);
    expect(sign().on, isTrue);
  });

  // Fault U04: an unrecorded answer and both reasons for a conflict stay visible.
  testWidgets('shows refusal and an answer that was not stored', (
    tester,
  ) async {
    final host = await start(tester);
    for (final code in ['conflict', 'unavailable']) {
      host.refusal = code;
      await press(tester, 'on', 'sch_1');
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
      'missed': 3,
    };
    await tell(tester, host);
    expect(find.textContaining('3 earlier times were missed'), findsOneWidget);
    host.chat['turns'][0]['clock'].remove('late');
    await tell(tester, host);
    expect(find.textContaining('3 earlier times were missed'), findsOneWidget);
  });
  // Use U28: saying no removes a proposed reminder without turning it on.
  testWidgets('no deletes the offer', (tester) async {
    final host = await start(tester);
    await press(tester, 'delete', 'sch_1');
    expect(host.asked.last['control'], 'delete');
    expect(find.byKey(const Key('schedule-delete-sch_1')), findsNothing);
  });

  // Fault U17: a card that appears under a hand ignores the first press.
  testWidgets('ignores an early press', (tester) async {
    final host = await start(tester);
    host.chat['schedules'][0]['scheduleId'] = 'new';
    await tell(tester, host);
    final before = host.asked.length;
    final button = find.byKey(const Key('schedule-on-new')).last;
    await tester.ensureVisible(button);
    await tester.pump();
    expect(button.hitTestable(), findsNothing);
    final finger = await tester.startGesture(tester.getCenter(button));
    await tester.pump(const Duration(milliseconds: 550));
    expect(button.hitTestable(), findsOneWidget);
    await finger.up();
    await tester.pump();
    expect(host.asked.length, before);
    await press(tester, 'on', 'new');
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
    await tell(tester, host);
    await press(tester, 'on', 'sch_1');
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
    await press(tester, 'on', 'sch_1');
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
