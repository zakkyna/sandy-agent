/// Draws the states of the chat box with the fonts of the app and writes them
/// as pictures, to be looked at. Not a test: it runs only when it is named.
///
///     RENDERS=/some/folder flutter test test/renders.dart
///
/// Every state names its origin as docs/real-cases.md defines it.
library;

import 'dart:async';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/fixtures.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/work.dart';

import 'backup_test.dart' hide main;
import 'chat_test.dart' hide main;
import 'projects_test.dart' hide main;
import 'support.dart';
import 'view_test.dart' show asking;

final _out = Platform.environment['RENDERS'];
final _only = Platform.environment['ONLY'];

const _files = [
  IncomingFile('Daftar warga.xlsx', 14336, '/a'),
  IncomingFile('Papan jadwal.jpg', 240000, '/b'),
  IncomingFile('Aturan ronda.docx', 9000, '/c'),
];

/// Draws a page as the previewer of a Mac would hand it over.
Future<Uint8List> _picture(void Function(Canvas canvas) draw) async {
  final recorder = ui.PictureRecorder();
  final canvas = Canvas(recorder)..scale(3);
  draw(canvas);
  final image = await recorder.endRecording().toImage(336, 396);
  final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
  return bytes!.buffer.asUint8List();
}

void _write(
  Canvas canvas,
  String words,
  double x,
  double y, {
  double size = 6.5,
  FontWeight weight = FontWeight.w400,
  Color color = const Color(0xFF14241F),
  double width = 200,
}) {
  TextPainter(
      text: TextSpan(
        text: words,
        style: TextStyle(
          fontFamily: 'Atkinson',
          fontSize: size,
          fontWeight: weight,
          color: color,
          height: 1.45,
        ),
      ),
      textDirection: TextDirection.ltr,
    )
    ..layout(maxWidth: width)
    ..paint(canvas, Offset(x, y));
}

void _sheetOfNames(Canvas canvas) {
  const names = [
    ('No', 'Nama', 'Blok'),
    ('1', 'Bambang S.', 'A1'),
    ('2', 'Ratna W.', 'A2'),
    ('3', 'Yohanes T.', 'A4'),
    ('4', 'Dewi L.', 'A7'),
    ('5', 'Agus P.', 'B1'),
    ('6', 'Made S.', 'B3'),
    ('7', 'Siti R.', 'B4'),
    ('8', 'Hendra K.', 'B6'),
    ('9', 'Lina M.', 'C2'),
  ];
  canvas
    ..drawColor(const Color(0xFFFFFFFF), BlendMode.src)
    ..drawRect(
      const Rect.fromLTWH(6, 8, 100, 13.5),
      Paint()..color = const Color(0xFFE3ECE4),
    );
  final line = Paint()
    ..color = const Color(0xFFD5DCD7)
    ..strokeWidth = .5;
  for (final (i, (a, b, c)) in names.indexed) {
    final y = 8 + i * 13.5;
    final weight = i == 0 ? FontWeight.w600 : FontWeight.w400;
    _write(canvas, a, 9, y + 2, weight: weight);
    _write(canvas, b, 28, y + 2, weight: weight);
    _write(canvas, c, 83, y + 2, weight: weight);
    canvas.drawLine(Offset(6, y + 13.5), Offset(106, y + 13.5), line);
  }
  for (final x in [6.0, 25.0, 80.0, 106.0]) {
    canvas.drawLine(Offset(x, 8), Offset(x, 140), line);
  }
}

void _board(Canvas canvas) {
  canvas
    ..drawColor(const Color(0xFFB9C4B6), BlendMode.src)
    ..drawRect(
      const Rect.fromLTWH(0, 104, 112, 28),
      Paint()..color = const Color(0xFF7D8877),
    )
    ..drawRect(
      const Rect.fromLTWH(12, 20, 88, 72),
      Paint()..color = const Color(0xFF6B4A35),
    )
    ..drawRect(
      const Rect.fromLTWH(15, 23, 82, 66),
      Paint()..color = const Color(0xFFF7F2EA),
    );
  _write(
    canvas,
    'RONDA DESEMBER',
    21,
    26,
    size: 8,
    weight: FontWeight.w600,
    color: const Color(0xFF8A2D22),
  );
  final ink = Paint()
    ..color = const Color(0xFF2B4A7A)
    ..style = PaintingStyle.stroke
    ..strokeWidth = 1;
  for (var row = 0; row < 5; row++) {
    for (var col = 0; col < 3; col++) {
      final x = 21.0 + col * 25, y = 42.0 + row * 9;
      canvas.drawPath(
        Path()
          ..moveTo(x, y)
          ..relativeQuadraticBezierTo(4, -4, 8, 0)
          ..relativeQuadraticBezierTo(4, 4, 8, 0),
        ink,
      );
    }
  }
}

void _rules(Canvas canvas) {
  canvas.drawColor(const Color(0xFFFFFFFF), BlendMode.src);
  _write(
    canvas,
    'Aturan ronda RT 05',
    10,
    12,
    size: 7.5,
    weight: FontWeight.w600,
  );
  _write(
    canvas,
    '1. Kumpul di pos pukul 22.00.\n2. Empat orang setiap malam.\n'
    '3. Yang berhalangan mencari pengganti paling lambat pukul 18.00.\n'
    '4. Catat tamu yang menginap.\n5. Kunci pos dititipkan ke warung Bu Lina.',
    10,
    25,
    width: 92,
  );
}

/// A program that can search and asks first.
const _asking = {
  'state': 'ask',
  'readers': ['Exa', 'Parallel'],
};

/// An earlier talk, a request and what has become of it.
List<Object?> _talk(bool id, [Map<String, Object?>? work, Object? reply]) => [
  turn(
    'm1',
    id
        ? 'Apa saja yang perlu dibawa untuk ronda malam?'
        : 'What should we bring for the night watch?',
    work: {'workId': 'w1', 'state': 'finished', 'revision': '2'},
    reply: answer(
      id
          ? 'Yang paling berguna untuk satu malam:\n\n- Senter dan baterai '
                'cadangan\n- Peluit\n- Jas hujan\n- Buku tamu dan pulpen'
                '\n\n---\n\nTermos dan gelas bisa disimpan di pos, jadi '
                'tidak perlu dibawa pulang setiap pagi.'
          : 'Most useful for one night:\n\n- A torch and spare batteries\n'
                '- A whistle\n- A raincoat\n- The guest book and a pen'
                '\n\n---\n\nThe flask and the cups can stay in the hut, so '
                'nobody has to carry them home every morning.',
    ),
  ),
  if (work != null)
    turn('m2', _asked(id), work: work, reply: reply as Map<String, Object?>?),
];

String _asked(bool id) => id
    ? 'Buatkan jadwal ronda Januari dan jelaskan cara membaginya'
    : 'Make the January watch rota and explain how the turns are shared';

String _told(bool id) => [
  id
      ? 'Jadwal ronda Januari sudah jadi, **satu halaman A4**. Setiap malam '
            'ada 4 orang, dan 24 warga mendapat giliran yang hampir sama.'
      : 'The January rota is ready, **one A4 page**. There are 4 people '
            'every night, and 24 neighbours get nearly the same number of turns.',
  for (var week = 1; week <= 5; week++)
    id
        ? 'Minggu $week dimulai dengan warga blok A, lalu blok B dan C. Yang '
              'berhalangan bisa bertukar dengan orang di baris yang sama, '
              'asal memberi tahu ketua regu sebelum pukul 18.00.'
        : 'Week $week begins with block A, then come blocks B and C. Whoever '
              'cannot come swaps with somebody in the same row, and tells '
              'the leader of the group before 6 pm.',
].join('\n\n');

String _dues(bool id) {
  final months = id
      ? 'Jan Feb Mar Apr Mei Jun Jul Agu Sep Okt Nov Des'
      : 'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec';
  String row(String name, Iterable<String> cells) =>
      '| $name | ${cells.join(' | ')} |';
  return [
    id ? 'Iuran ronda tahun 2027:' : 'The dues for the watch in 2027:',
    '',
    row(id ? 'Nama' : 'Name', months.split(' ')),
    row('---', List.filled(12, '---')),
    for (final name in ['Bambang', 'Ratna', 'Yohanes', 'Dewi'])
      row(name, List.filled(12, '25.000')),
    '',
    id
        ? 'Jumlahnya sama untuk setiap warga. Ringkasnya:'
        : 'It is the same for every neighbour. In short:',
    '',
    if (id) '| Warga | Setahun |' else '| Neighbour | A year |',
    '| --- | --- |',
    '| Bambang | 300.000 |',
    '| Ratna | 300.000 |',
    '',
    id
        ? 'Yang membayar setahun sekaligus cukup datang sekali.'
        : 'Whoever pays for the whole year comes only once.',
  ].join('\n');
}

const _steps = [
  {'kind': 'read', 'count': 3, 'millis': 1200},
  {'kind': 'write', 'file': 'Jadwal ronda Januari.pdf', 'millis': 9100},
  {'kind': 'run', 'millis': 4000},
];

/// Nine steps, as when many lists are put together.
List<Object?> _nine(bool id) => [
  for (final month in ['Juli', 'Agustus', 'September', 'Oktober', 'November'])
    {'kind': 'read', 'file': 'Ronda $month.xlsx', 'millis': 1100},
  {
    'kind': 'internet',
    'words': id ? 'libur 2027' : 'holidays 2027',
    'millis': 2300,
  },
  ..._steps,
];

/// A program with a page of a made file to show.
class _Program extends FakeHost {
  late Uint8List page;
  FoundReply? found;

  /// Holds the answer on what skills there are.
  Completer<HostReply>? slow;

  /// Why a request that is sent finds no program, when set.
  NoHelper? gone;

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    if (request['operation'] == 'Find' && found != null) return found!;
    if (request['operation'] == 'ControlSkills' && slow != null) {
      return slow!.future;
    }
    if (gone != null && request['operation'] == 'SubmitMessage') {
      throw const NotSent();
    }
    return request['operation'] == 'ReadFile' && request['page'] != null
        ? ArtifactReply(Uint8List.sublistView(page, request['offset']! as int))
        : super.exchange(request);
  }
}

/// Shows the chat of a named exchange of protocol/fixtures/send-exchanges.json.
Future<void> _simulated(WidgetTester tester, _Stage stage, String name) async {
  final exchange = (fixture('send-exchanges.json')! as List<Object?>)
      .cast<Map<String, Object?>>()
      .firstWhere((e) => e['name'] == name);
  stage.host.news.add(
    decodeReply(Map<String, Object?>.from(exchange['reply']! as Map)),
  );
  await tester.pumpAndSettle();
}

const _guestBrain = {
  'state': 'missing',
  'ways': offeredWays,
  'guestOffer': 'kilo-free-text-v1:0123456789abcdef0123456789abcdef',
};

/// What the host found on the owner's own computer on 28 December 2026.
const _programs = [
  {'assistant': 'chatgpt', 'state': 'ready', 'cost': 'plan'},
  {'assistant': 'claude', 'state': 'ready', 'cost': 'plan'},
  {'assistant': 'gemini', 'state': 'ready', 'cost': 'unstated'},
  {'assistant': 'copilot', 'state': 'ready', 'cost': 'unstated'},
  {'assistant': 'grok', 'state': 'signed_out', 'cost': 'unstated'},
  {'assistant': 'meta', 'state': 'missing', 'cost': 'unstated'},
  {'assistant': 'deepseek', 'state': 'ready', 'cost': 'unstated'},
  {'assistant': 'kimi', 'state': 'missing', 'cost': 'unstated'},
  {'assistant': 'qwen', 'state': 'ready', 'cost': 'per_use'},
  {'assistant': 'cursor', 'state': 'missing', 'cost': 'unstated'},
  {'assistant': 'mistral', 'state': 'missing', 'cost': 'unstated'},
  {'assistant': 'goose', 'state': 'missing', 'cost': 'unstated'},
  {'assistant': 'kiro', 'state': 'missing', 'cost': 'unstated'},
];

/// An everyday request of somebody without an account.
String _guestWords(bool id) => id
    ? 'Tolong tuliskan pesan singkat untuk pemilik kontrakan: keran dapur '
          'bocor sejak dua hari lalu, bisa diperbaiki minggu ini?'
    : 'Write a short message to my landlord: the kitchen tap has been leaking '
          'for two days, can it be fixed this week?';

/// Draws a few frames: a line that shows work never is still.
Future<void> _frames(WidgetTester tester) async {
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 300));
  }
}

Future<void> _tap(WidgetTester tester, String key) async {
  await tester.ensureVisible(byKey(key));
  await tester.pump(const Duration(milliseconds: 300));
  await tester.tap(byKey(key));
  await _frames(tester);
}

/// The first screen without an account, with or without the yes.
Future<void> _guest(
  WidgetTester tester,
  _Stage stage, {
  bool agreed = true,
}) async {
  stage.host
    ..search = null
    ..show(brain: _guestBrain);
  await tester.pumpAndSettle();
  if (agreed) await _tap(tester, 'guest-agree');
}

/// One message without an account in the chat, answered or not.
Future<void> _guestSent(
  WidgetTester tester,
  _Stage stage, {
  required bool answered,
}) async {
  final id = stage.id;
  await _guest(tester, stage);
  stage.host.show(
    turns: [
      turn(
        'm1',
        _guestWords(id),
        work: {...work(answered ? 'finished' : 'needs_review'), 'guest': true},
        reply: answered
            ? answer(
                id
                    ? 'Selamat siang, Pak/Bu. Keran dapur bocor sejak dua hari '
                          'lalu. Apakah bisa diperbaiki minggu ini? Terima '
                          'kasih.'
                    : 'Hello, the kitchen tap has been leaking for two days. '
                          'Could it be fixed this week? Thank you.',
              )
            : null,
      ),
    ],
  );
  await tester.pumpAndSettle();
}

/// Everyday requests of one person, sent one after the other.
List<Object?> _side(bool id, int now, {bool allWork = false}) {
  Map<String, Object?> at(String job, String state, int ago) => {
    'workId': job,
    'state': state,
    'revision': '1',
    'began': now - ago,
  };
  return [
    turn(
      't1',
      id
          ? 'Carikan tiket kereta Jakarta ke Yogyakarta untuk Ibu dan Bapak, '
                'berangkat Jumat pagi'
          : 'Find train tickets from Jakarta to Yogyakarta for my parents, '
                'leaving Friday morning',
      work: {
        ...at('w1', 'running', 95000),
        'steps': [
          {
            'kind': 'internet',
            'words': id ? 'tiket' : 'tickets',
            'millis': 2300,
          },
        ],
        'doing': {'kind': 'internet', 'site': 'kai.id'},
      },
    ),
    turn(
      't2',
      id
          ? 'Buatkan surat ke pemilik kontrakan soal atap dapur yang bocor'
          : 'Write a letter to the landlord about the leaking kitchen roof',
      work: allWork
          ? {
              ...at('w2', 'running', 40000),
              'doing': {
                'kind': 'write',
                'file': id ? 'Surat atap.docx' : 'Roof letter.docx',
              },
            }
          : {...asking('the first search asks'), 'workId': 'w2'},
    ),
    turn(
      't3',
      id
          ? 'Bandingkan harga mesin cuci di bawah 4 juta'
          : 'Compare washing machines under 4 million',
      work: allWork
          ? at('w3', 'running', 8000)
          : {
              'workId': 'w3',
              'state': 'pending',
              'revision': '1',
              'waitsFor': 'w1',
            },
    ),
  ];
}

Future<void> _load(String family, List<String> files) async {
  final loader = FontLoader(family);
  for (final file in files) {
    loader.addFont(File(file).readAsBytes().then(ByteData.sublistView));
  }
  await loader.load();
}

void main() {
  late Map<String, Preview> pages;
  const window = Size(900, 640);

  Future<void> save(WidgetTester tester, String name) async {
    await tester.runAsync(() async {
      final view = tester.binding.renderViews.single;
      final layer = view.debugLayer! as OffsetLayer;
      // On a phone everything is drawn finer.
      final image = await layer.toImage(Offset.zero & view.size, pixelRatio: 2);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$_out/$name.png')
        ..createSync(recursive: true)
        ..writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  /// Pictures are decoded outside the clock of a test.
  Future<void> settle(WidgetTester tester) async {
    await tester.pumpAndSettle();
    await tester.runAsync(() async {
      for (final image in find.byType(Image).evaluate()) {
        await precacheImage(
          (image.widget as Image).image,
          image,
          // A damaged one is drawn as words.
          onError: (_, _) {},
        );
      }
    });
    await tester.pumpAndSettle();
  }

  // Time stands still, so that the seconds are the same in every picture.
  final now = DateTime.now();
  var passed = Duration.zero;
  workClock = () => now.add(passed);
  List<Object?> writes(_Stage stage, [List<Object?> steps = _steps]) =>
      _talk(stage.id, {
        ...work('running'),
        'began': now.millisecondsSinceEpoch - 16000,
        'since': now.millisecondsSinceEpoch - 7000,
        'steps': steps,
        'writing': _told(stage.id),
      });

  Future<void> finish(
    WidgetTester tester,
    _Stage stage,
    String words,
    int files,
  ) async {
    stage.host.show(turns: writes(stage));
    await tester.pumpAndSettle();
    stage.host.show(
      turns: _talk(
        stage.id,
        work('finished'),
        answer(
          words,
          files: [
            for (final month in ['Januari', 'Februari', 'Maret'].take(files))
              file('Jadwal ronda $month.pdf', 'application/pdf', pages: 1),
          ],
        ),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> ended(
    WidgetTester tester,
    _Stage stage, {
    required bool stopped,
  }) async {
    final words = _told(stage.id);
    stage.host.show(turns: writes(stage));
    await tester.pumpAndSettle();
    final toEnd = find.byKey(const Key('to-end'));
    if (toEnd.evaluate().isNotEmpty) await tester.tap(toEnd);
    await tester.pumpAndSettle();
    stage.host.show(
      turns: stopped
          ? _talk(stage.id, {
              ...work('stopped'),
              'steps': _steps,
              'writing': words,
            })
          : _talk(stage.id, work('finished'), answer(words)),
    );
    await tester.pumpAndSettle();
  }

  final states = <String, Future<void> Function(WidgetTester, _Stage)>{
    // Owner, U08: a new user or a saved plan with no proof against extra costs.
    for (final saved in [false, true])
      (saved ? 'plan-paused' : 'start-free'): (tester, stage) async {
        stage.host.show(
          brain: {
            'state': saved ? 'unavailable' : 'missing',
            if (saved) 'with': 'chatgpt',
            if (saved) 'problem': 'billing_unknown',
            'ways': {'openrouter': <String, Object?>{}},
          },
        );
      },
    for (final name in [
      'tool-setup',
      'tool-details',
      'tool-choice',
      'tool-ready',
      'tool-remove',
    ])
      name: (tester, stage) async {
        final asking = name != 'tool-ready' && name != 'tool-remove';
        final cases = fixture('tool-exchanges.json')! as List;
        final reply = cases[asking ? 0 : 3]['reply'] as Map;
        final turn = reply['chat']['turns'][0] as Map;
        if (stage.id) {
          turn['parts'][0]['text'] = 'Buat salinan baru catatan saya.';
        }
        if (asking) {
          final question = turn['work']['questions'][0] as Map;
          question['expiresAt'] = DateTime.now()
              .add(const Duration(minutes: 10))
              .millisecondsSinceEpoch;
          if (stage.id) {
            question['purpose'] =
                'Membuat file baru dari teks yang Anda pilih.';
          }
        }
        stage.host.news.add(decodeReply(reply));
        await tester.pumpAndSettle();
        final open = switch (name) {
          'tool-details' => 'tool-details-tool_q1',
          'tool-remove' => 'remove-tool-tool_q1',
          _ => null,
        };
        if (open != null) {
          final button = find.byKey(Key(open));
          await tester.ensureVisible(button);
          await tester.pumpAndSettle();
          await tester.tap(button);
          await tester.pumpAndSettle();
        }
        if (name == 'tool-details') {
          final source = turn['work']['questions'][0]['source'] as String;
          await Scrollable.ensureVisible(
            tester.element(find.text(source)),
            alignment: .2,
          );
        }
        if (name == 'tool-choice') {
          await Scrollable.ensureVisible(
            tester.element(find.byKey(const Key('yes-tool_q1'))),
            alignment: .45,
          );
        }
      },
    // Use, U28: a person asks for a word each day and comes back to it.
    for (final name in ['schedule', 'schedule-on', 'schedules'])
      name: (tester, stage) async {
        final on = name != 'schedule';
        final today = DateTime.now();
        String moment(int hour) =>
            '${today.year.toString().padLeft(4, '0')}-${today.month.toString().padLeft(2, '0')}-${today.day.toString().padLeft(2, '0')}T${hour.toString().padLeft(2, '0')}:00';
        Map<String, Object?> schedule(
          String id,
          bool enabled, {
          bool missed = false,
        }) => {
          'scheduleId': id,
          'messageId': 'm1',
          'text': switch (id) {
            'ride' =>
              stage.id
                  ? 'Lihat cuaca pagi ini di Depok untuk bersepeda, dalam dua kalimat'
                  : 'Look up this morning’s weather in Depok for a bicycle ride, in two sentences',
            'rent' =>
              stage.id
                  ? 'Ingatkan saya membayar sewa rumah'
                  : 'Remind me to pay the rent',
            _ =>
              stage.id
                  ? 'Ajarkan satu kata bahasa Jepang, dengan contoh kalimat'
                  : 'Teach me one Japanese word, with an example',
          },
          'at': '07:00',
          'days': switch (id) {
            'ride' => 'weekdays',
            'rent' => 'monthly:1',
            _ => 'daily',
          },
          'on': enabled,
          if (enabled) 'next': moment(7),
          if (missed) 'leftOut': moment(7),
        };
        final turns = <Object?>[
          turn(
            'm1',
            stage.id
                ? 'Ajari saya satu kata bahasa Jepang setiap pagi'
                : 'Teach me a Japanese word every morning',
            work: work('finished'),
            reply: answer(
              stage.id
                  ? 'Tekan Nyalakan di bawah, dan mulai besok ada satu kata setiap pagi.'
                  : 'Press Turn on below, and from tomorrow there is a word every morning.',
            ),
          ),
        ];
        if (name == 'schedule-on') {
          turns.add({
            'messageId': 'm2',
            'parts': [
              {
                'kind': 'text',
                'text': stage.id
                    ? 'Ajarkan satu kata bahasa Jepang, dengan contoh kalimat'
                    : 'Teach me one Japanese word, with an example',
                'marks': <Object?>[],
              },
            ],
            'clock': {'planned': moment(7), 'late': moment(9)},
            'reply': answer(
              stage.id
                  ? '**Sora** artinya langit. Contoh: Sora ga aoi, langitnya biru.'
                  : '**Sora** means sky. Example: Sora ga aoi, the sky is blue.',
            ),
          });
        }
        stage.host.news.add(
          decodeReply({
            'protocol': {'major': 1, 'minor': 0},
            'status': 'ok',
            'chat': {
              'revision': '1',
              'brain': ready,
              'turns': turns,
              'schedules': [
                schedule('one', on),
                if (name == 'schedules') ...[
                  schedule('ride', true, missed: true),
                  schedule('rent', false),
                ],
              ],
            },
          }),
        );
        await tester.pumpAndSettle();
        if (name == 'schedules') {
          await tester.tap(find.byKey(const Key('schedules-open')));
          await tester.pumpAndSettle();
        }
      },
    // Use: a person corrects the report for a client the same way each time.
    // Owner: "bangun ingatan otomatis, supaya tidak perlu ganti sesi".
    for (final name in ['noted', 'notes'])
      name: (tester, stage) async {
        final id = stage.id;
        Map<String, Object?> note(String key, String of, String text) => {
          'source': 'chat',
          'id': key,
          'messageId': of,
          'text': text,
          'at': 1,
        };
        stage.host.memory = [
          note(
            'n1',
            'm1',
            id
                ? 'Acara kantor 14 November 2027: katering Dapur Melati, Rp45.000 per orang.'
                : 'Office event on 14 November 2027: Dapur Melati caters, Rp45,000 a person.',
          ),
          if (name == 'notes') ...[
            note('n2', 'm0', id ? 'Tinggal di Bandung.' : 'Lives in Bandung.'),
            note(
              'n3',
              'm0',
              id ? 'Kedai kopi bernama Kopi Lereng, buka Januari 2028.' : 'The coffee shop is called Kopi Lereng and opens in January 2028.',
            ),
          ],
        ];
        stage.host
          ..turns = [
            turn(
              'm1',
              id
                  ? 'Untuk acara kantor 14 November 2027 kami sepakat pakai Dapur Melati, 120 orang, Rp45.000 per orang. Berapa totalnya?'
                  : 'For the office event on 14 November 2027 we agreed on Dapur Melati, 120 people, Rp45,000 each. What is the total?',
              work: work('finished'),
              reply: answer(
                id ? 'Totalnya Rp5.400.000.' : 'It is Rp5,400,000.',
              ),
            ),
          ]
          ..show(brain: ready);
        await _frames(tester);
        if (name == 'noted') return;
        await _tap(tester, 'brain');
        await _tap(tester, 'memory-open');
      },
    for (final name in ['way', 'way-better', 'way-kept', 'ways', 'ways-edit'])
      name: (tester, stage) async {
        final id = stage.id;
        Map<String, Object?> way(
          String key,
          (String, String, String) words, {
          required bool kept,
        }) => {
          'wayId': key,
          'messageId': key == 'report' ? 'm1' : 'm0',
          'name': words.$1,
          'when': words.$2,
          'how': words.$3,
          'kept': kept,
          'revision': key,
          if (name == 'way-better')
            'replaces': id
                ? 'Satu baris untuk tiap perubahan.'
                : 'One line for each change.',
        };
        stage.host.news.add(
          decodeReply({
            'protocol': {'major': 1, 'minor': 0},
            'status': 'ok',
            'chat': {
              'revision': '1',
              'brain': ready,
              'turns': [
                turn(
                  'm1',
                  id
                      ? 'Yang singkat saja, untuk saya laporkan ke klien. Jangan terkesan AI'
                      : 'Keep it short, I send this to the client. It should not sound like AI',
                  work: work('finished'),
                  reply: answer(
                    id
                        ? 'Update hari ini:\n\n- Jadwal bisa dikirim otomatis\n- Berkas lama bisa dicari lagi\n- Login yang kadang gagal sudah beres'
                        : 'Done today:\n\n- Schedules can be sent on their own\n- Old files can be found again\n- The login that sometimes failed works',
                  ),
                ),
              ],
              'ways': [
                if (name.startsWith('ways'))
                  way(
                    'meeting',
                    id
                        ? (
                            'Catatan rapat',
                            'Merapikan catatan rapat',
                            'Keputusan dulu, lalu siapa mengerjakan apa.',
                          )
                        : (
                            'Meeting notes',
                            'Tidying notes of a meeting',
                            'Decisions first, then who does what.',
                          ),
                    kept: true,
                  ),
                way(
                  'report',
                  id
                      ? (
                          'Laporan ke klien',
                          'Laporan perubahan yang dikirim ke klien',
                          'Singkat, langsung ke isi.\nSatu baris untuk tiap perubahan.\nBahasa sehari-hari, jangan terkesan ditulis AI.',
                        )
                      : (
                          'Report to the client',
                          'Reports of what changed, sent to the client',
                          'Short, straight to the point.\nOne line for each change.\nEveryday words, nothing that sounds like AI.',
                        ),
                  kept: !{'way', 'way-better'}.contains(name),
                ),
              ],
            },
          }),
        );
        await tester.pumpAndSettle();
        if (!name.startsWith('ways')) return;
        await tester.tap(find.byKey(const Key('ways-open')));
        await tester.pumpAndSettle();
        if (name == 'ways') return;
        await tester.pump(const Duration(seconds: 1));
        await tester.tap(find.byKey(const Key('way-edit-report')).last);
        await tester.pumpAndSettle();
      },
    // Use U01: earlier requests and their files can be found again.
    for (final state in [
      'find-files',
      'find-words',
      'find-closest',
      'find-none',
      'find-delete',
    ])
      state: (tester, stage) async {
        final id = stage.id;
        if (state == 'find-delete') {
          stage.host.schedules.add({
            'scheduleId': 'sch_1',
            'messageId': 'm24',
            'text': id ? 'Siapkan undangan' : 'Prepare invitations',
            'at': '07:00',
            'days': '2026-12-26',
            'on': false,
          });
        }
        stage.host.show(turns: _talk(id));
        FoundFile made(String name, {int version = 1, int? pages}) =>
            FoundFile.made(
              MadeFile(
                name,
                name,
                'application/pdf',
                version: version,
                pages: pages,
              ),
            );
        FoundHit hit(
          int day,
          FoundBy by,
          String words, [
          List<FoundFile> files = const [],
        ]) => FoundHit(
          'm$day',
          DateTime(2026, 12, day).millisecondsSinceEpoch,
          by,
          null,
          words,
          files,
        );
        stage.host.found = FoundReply(
          [
            if (state != 'find-none') ...[
              hit(
                24,
                FoundBy.you,
                id
                    ? 'Tolong buat undangan untuk semua tamu'
                    : 'Please make an invitation for all guests',
                [
                  made(
                    id ? 'undangan.pdf' : 'invitation.pdf',
                    version: 2,
                    pages: 1,
                  ),
                  FoundFile.given(
                    'guests',
                    id ? 'daftar tamu.xlsx' : 'guest list.xlsx',
                    '1',
                    digestA,
                    2048,
                  ),
                ],
              ),
              hit(
                20,
                FoundBy.sandy,
                id
                    ? 'Jadwal kelas sudah siap, undangan rapat ada di bawahnya'
                    : 'The class schedule is ready, with the meeting '
                          'invitation below it',
                [made(id ? 'jadwal kelas.pdf' : 'class schedule.pdf')],
              ),
              if (state != 'find-files')
                hit(
                  18,
                  FoundBy.you,
                  id
                      ? 'Berapa lama sebelum acara undangan dikirim?'
                      : 'How long before a party is an invitation sent?',
                ),
            ],
          ],
          false,
          state != 'find-closest',
        );
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('find-open')));
        await tester.pumpAndSettle();
        if (state != 'find-files') {
          await tester.enterText(
            find.byType(TextField).last,
            state == 'find-closest'
                ? (id ? 'undangan nenek' : 'invitation grandmother')
                : (id ? 'undangan' : 'invitation'),
          );
          await tester.pump(const Duration(milliseconds: 250));
        }
        if (state == 'find-delete') {
          await tester.pumpAndSettle();
          await tester.ensureVisible(find.byKey(const Key('forget-m24')));
          await tester.pumpAndSettle();
          await tester.tap(find.byKey(const Key('forget-m24')));
        }
      },
    // Use U18: the chat is saved in a file and brought back.
    'backup-menu': (tester, stage) =>
        tester.tap(find.byKey(const Key('backup'))),
    'backup-working': (tester, stage) async {
      stage.backups.busy = Completer();
      await chooseBackup(tester, 'backup-save');
      // The menu goes first, then the card comes.
      await tester.pump();
      await tester.pump();
    },
    'backup-saved': (tester, stage) => chooseBackup(tester, 'backup-save'),
    'backup-ask': (tester, stage) async {
      stage.host.show(turns: _talk(stage.id));
      await tester.pumpAndSettle();
      await chooseBackup(tester, 'backup-restore');
    },
    'backup-restored': (tester, stage) async {
      await chooseBackup(tester, 'backup-restore');
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('backup-go')));
    },
    // Fault: files were damaged, in the backup and in the chat that was here.
    'backup-damaged': (tester, stage) async {
      stage.backups.restored = const BackupRestored(
        BackupInfo(128, 14, 1),
        kept: true,
        keptLeftOut: 2,
        setAside: '/damaged-1',
      );
      await chooseBackup(tester, 'backup-restore');
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('backup-go')));
    },
    // Fault: the chosen file is damaged.
    'backup-refused': (tester, stage) {
      stage.backups.checked = const BackupRefused('damaged');
      return chooseBackup(tester, 'backup-restore');
    },
    // Use: a photo, a Word and an Excel file come with a request.
    'files': (tester, stage) async {
      stage.files.drop(_files);
      await settle(tester);
      await tester.enterText(
        find.byKey(const Key('composer')),
        stage.id
            ? 'Buatkan jadwal ronda Januari dari daftar ini. '
                  'Empat orang setiap malam, satu halaman A4'
            : 'Make the January watch rota from this list. '
                  'Four people every night, one A4 page',
      );
    },
    // Use: files are dragged onto the box.
    'drop': (tester, stage) async => stage.files.hold(3),
    // Owner: the plus menu of the pictures approved on 26 December 2026.
    'menu': (tester, stage) async {
      await tester.tap(find.byKey(const Key('add')));
      await tester.pumpAndSettle();
    },
    // Owner (28 December 2026): research, "built in Sandy, and combined".
    'research-menu': (tester, stage) async {
      stage.host
        ..brain = {'state': 'ready', 'with': 'openrouter'}
        ..search = {..._asking, 'state': 'on', 'research': true}
        ..show();
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('add')));
      await tester.pumpAndSettle();
    },
    'research-on': (tester, stage) async {
      stage.host
        ..search = {..._asking, 'state': 'on', 'research': true}
        ..show();
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('add')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('research-switch')));
      await tester.pumpAndSettle();
      await tester.enterText(
        find.byKey(const Key('composer')),
        stage.id
            ? 'Panel surya untuk rumah 1.300 watt: berapa biayanya dan kapan '
                  'balik modal'
            : 'Solar panels for a small house: what do they cost and when do '
                  'they pay off',
      );
    },
    'research-working': (tester, stage) async {
      final id = stage.id;
      Map<String, Object?> looked(String words, int millis) => {
        'kind': 'internet',
        'research': true,
        'words': words,
        'millis': millis,
      };
      stage.host.show(
        turns: _talk(id, {
          'workId': 'w1',
          'revision': 'r1',
          'state': 'running',
          'steps': [
            looked(
              id
                  ? 'Berapa harga pasang panel surya atap 1.300 watt di '
                        'Indonesia tahun 2026, termasuk inverter dan pemasangan?'
                  : 'What does a 1,300 watt rooftop solar system cost in 2026, '
                        'with inverter and installation?',
              94000,
            ),
            looked(
              id
                  ? 'Apa aturan PLN terbaru untuk panel surya atap?'
                  : 'What are the newest grid rules for rooftop solar?',
              12000,
            ),
          ],
          'doing': {
            'kind': 'internet',
            'research': true,
            'by': 'Claude',
            'count': 3,
            'words': id ? 'Panel surya 1.300 watt' : 'Solar for a small house',
          },
        }),
      );
      await tester.pumpAndSettle();
    },
    // Owner: a quick and a careful pace, from the same pictures.
    'pace': (tester, stage) async {
      // Only a program that can take a pace offers one.
      stage.host
        ..brain = {'state': 'ready', 'with': 'openrouter'}
        ..show();
      await tester.pumpAndSettle();
      await tester.enterText(
        find.byKey(const Key('composer')),
        stage.id
            ? 'Bandingkan tiga penawaran renovasi ini, mana yang paling lengkap'
            : 'Compare these three renovation offers, which is most complete',
      );
      await tester.pump();
      await tester.tap(find.byKey(const Key('pace')));
      await tester.pumpAndSettle();
    },
    // Use: a request is spoken instead of typed.
    'voice': (tester, stage) async {
      await tester.tap(find.byKey(const Key('mic')));
      await tester.pump();
      passed = const Duration(seconds: 12);
      final (words, settled) = stage.id
          ? (
              'Buatkan jadwal ronda Januari dari daftar ini, empat orang '
                  'setiap malam, terus yang rumahnya',
              71,
            )
          : (
              'Make the January watch rota from this list, four people '
                  'every night, and those whose house',
              68,
            );
      stage.capture.hear(words, settled: settled);
      for (var i = 0; i < 160; i++) {
        stage.capture.loud(
          (.5 + .5 * math.sin(i * .9) * math.sin(i * .17)).abs() *
              (i % 40 > 30 ? .15 : 1),
        );
      }
      await tester.pump(const Duration(seconds: 1));
    },
    // Use: before the first spoken words the box says who hears them.
    'company': (tester, stage) async {
      stage.capture.company = 'Apple';
      await tester.tap(find.byKey(const Key('mic')));
      await tester.pumpAndSettle();
    },
    // Use: a request with three files is worked on.
    'work': (tester, stage) async {
      stage.host.show(
        turns: [
          {
            'messageId': 'm1',
            'work': {
              'workId': 'w',
              'state': 'running',
              'revision': '4',
              'began': now.millisecondsSinceEpoch - 16000,
              'steps': _steps,
              'writing': stage.id
                  ? 'Jadwal ronda Januari sudah jadi, satu halaman A4. '
                        'Setiap malam ada 4 orang, dan 24 warga mendapat '
                        'giliran yang hampir sama: 5 atau 6 kali sebulan.'
                        '\n\nDi foto papan, nama untuk tanggal 14 tidak'
                  : 'The January rota is ready, one A4 page. There are 4 '
                        'people every night, and 24 neighbours get nearly '
                        'the same number of turns: 5 or 6 a month.'
                        '\n\nIn the photo of the board, the name for the '
                        '14th cannot',
            },
            'parts': [
              {
                'kind': 'text',
                'text': stage.id
                    ? 'Buatkan jadwal ronda Januari dari daftar ini. '
                          'Empat orang setiap malam, satu halaman A4'
                    : 'Make the January watch rota from this list. '
                          'Four people every night, one A4 page',
                'marks': <Object?>[],
              },
              for (final (i, file) in _files.indexed)
                {
                  'kind': 'attachment',
                  'itemId': 'f$i',
                  'name': file.name,
                  'version': '1',
                  'digest': digestA,
                },
            ],
          },
        ],
      );
      await tester.pumpAndSettle();
    },
    // Use: a request was just sent.
    'sent': (tester, stage) async {
      stage.host.show(turns: _talk(stage.id));
      await tester.pumpAndSettle();
      await tester.enterText(
        find.byKey(const Key('composer')),
        _asked(stage.id),
      );
      await tester.pump();
      // With large letters the box stands in the talk.
      await tester.ensureVisible(find.byKey(const Key('send')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('send')));
    },
    // Use: a long answer while it is written, with the way down to its end.
    'writing': (tester, stage) async => stage.host.show(turns: writes(stage)),
    // Fault: a first-time reader on 27 December 2026. A step is done and Sandy
    // thinks about the next one.
    'still': (tester, stage) async => stage.host.show(
      turns: _talk(stage.id, {
        ...work('running'),
        'began': now.millisecondsSinceEpoch - 16000,
        'since': now.millisecondsSinceEpoch - 7000,
        'steps': _steps,
      }),
    ),
    // Use: a job of many steps is watched.
    'nine': (tester, stage) async =>
        stage.host.show(turns: writes(stage, _nine(stage.id))),
    // Use: a file is made, seen by who was there while Sandy worked: under a long
    // answer, brought into view, and under a short one.
    'finished': (tester, stage) => finish(tester, stage, _told(stage.id), 1),
    'card': (tester, stage) async {
      await finish(tester, stage, _told(stage.id), 1);
      await tester.ensureVisible(find.byKey(const Key('show-files')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('show-files')));
    },
    'short': (tester, stage) => finish(
      tester,
      stage,
      stage.id ? 'Jadwalnya sudah jadi.' : 'The rota is ready.',
      1,
    ),
    // Fault: a page that cannot be drawn, beside the name in a low window.
    'damaged': (tester, stage) async {
      stage.host.page = Uint8List(8);
      await finish(tester, stage, _told(stage.id).split('\n\n').first, 1);
    },
    // Use: one request makes three files.
    'many': (tester, stage) => finish(tester, stage, _told(stage.id), 3),
    // Use: Stop is pressed while the answer is written.
    'stopped': (tester, stage) async {
      stage.host.show(turns: writes(stage));
      await tester.pumpAndSettle();
      stage.host.show(
        turns: _talk(stage.id, {
          ...work('stopped'),
          'steps': _steps,
          'writing': _told(stage.id).split('\n\n').first,
        }),
      );
    },
    // Fault: a review of 27 December 2026. For who reads the last words while they
    // come, the line above the box goes, or the box grows over them.
    'end': (tester, stage) => ended(tester, stage, stopped: false),
    'end-stopped': (tester, stage) => ended(tester, stage, stopped: true),
    'end-files': (tester, stage) async {
      await ended(tester, stage, stopped: false);
      stage.files.drop(_files);
      await settle(tester);
    },
    // Fault: the drive of 27 December 2026. Files written one after another are one
    // step.
    'set': (tester, stage) async => stage.host.show(
      turns: writes(stage, [
        _steps.first,
        {
          'kind': 'write',
          'file': 'Daftar hadir.txt',
          'count': 3,
          'millis': 9100,
        },
        _steps.last,
      ]),
    ),
    // Fault: the same drive. Twelve months are wider than the talk, two columns are
    // not.
    'table': (tester, stage) async => stage.host.show(
      turns: _talk(
        stage.id,
        work('finished'),
        answer(_dues(stage.id), did: const []),
      ),
    ),
    // Use: a message to pass on to the neighbours, set apart as a quote. Seen in
    // the trial of the installed app on 26 December 2026.
    'quote': (tester, stage) async => stage.host.show(
      turns: _talk(
        stage.id,
        work('finished'),
        answer(
          stage.id
              ? 'Ini pesan untuk grup warga:\n\n> Halo tetangga! Minggu ini '
                    'kita **kerja bakti** bersama.\n>\n> - Sabtu pukul 07.00\n'
                    '> - Bawa sapu dan sarung tangan\n\n'
                    'Mau dibuat lebih pendek?'
              : 'Here is the message for the group:\n\n> Hello neighbours! '
                    'This week we **clean up** together.\n>\n> - Saturday at '
                    '7 am\n> - Bring a broom and gloves\n\n'
                    'Should it be shorter?',
        ),
      ),
    ),
    // Use, U45 and U08: the same message as something to hand on, with few steps
    // left for today.
    'words': (tester, stage) async => stage.host.show(
      brain: {
        'state': 'ready',
        'with': 'openrouter',
        'free': {'used': 43, 'left': 7},
      },
      turns: _talk(
        stage.id,
        work('finished'),
        answer(
          stage.id
              ? 'Ini pesan untuk grup warga:\n\n```text\nHalo tetangga! 👋\n\n'
                    'Minggu ini kita kerja bakti bersama.\nSabtu pukul 07.00, '
                    'kumpul di pos.\nTolong bawa sapu dan sarung tangan.\n```\n\n'
                    'Titik kumpulnya saya tebak. Betulkan bila lain.'
              : 'Here is the message for the group:\n\n```text\nHello '
                    'neighbours! 👋\n\nThis week we clean up together.\n'
                    'Saturday at 7 am, meet at the gate.\nPlease bring a broom '
                    'and gloves.\n```\n\n'
                    'I guessed the meeting place. Change it if it is wrong.',
        ),
      ),
    ),
    // Fault: the three reasons why there is no helper, and what is typed then.
    // It cannot be started, an older Sandy opens newer chats, or Sandy was moved.
    for (final (name, why) in const [
      ('failed', NoHelper.failed),
      ('newer', NoHelper.newerChats),
      ('moved', NoHelper.moved),
    ])
      name: (tester, stage) async {
        // A newer Sandy's chats cannot be read, so none is shown.
        if (why != NoHelper.newerChats) {
          stage.host.show(turns: _talk(stage.id));
        }
        stage.host
          ..gone = why
          ..news.add(UnreachableReply(why));
        await tester.pumpAndSettle();
        await tester.enterText(
          find.byKey(const Key('composer')),
          stage.id ? 'Buat lebih pendek' : 'Make it shorter',
        );
        await tester.pump();
        // With large letters the box stands in the talk.
        await tester.ensureVisible(find.byKey(const Key('send')));
        await tester.pump();
        await tester.tap(find.byKey(const Key('send')));
      },
    // Fault: Sandy is moved while a job runs. Seen in the second look on 26
    // December 2026: what was done stands, nothing works.
    'moved-working': (tester, stage) async {
      stage.host.show(
        turns: _talk(stage.id, {
          ...work('running'),
          'began': DateTime.now().millisecondsSinceEpoch - 11000,
          'steps': _steps,
        }),
      );
      await tester.pumpAndSettle();
      stage.host.news.add(const UnreachableReply(NoHelper.moved));
    },
    // Use: somebody turned the search off and looks for the switch.
    'search': (tester, stage) async {
      stage.host
        ..search = {..._asking, 'state': 'off'}
        ..show();
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('add')));
    },
    // Use U45: a simulated send waits for a yes, with the words as typed.
    // Nothing is sent, the addresses are invented.
    'sim-send': (tester, stage) =>
        _simulated(tester, stage, 'the original simulation in Indonesian'),
    // Use U45: the words are changed before the yes.
    'sim-send-edit': (tester, stage) async {
      await _simulated(tester, stage, 'the original simulation in Indonesian');
      await tester.ensureVisible(find.byKey(const Key('sim-edit-qst_1')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('sim-edit-qst_1')));
      await tester.pump();
    },
    // Fault U04: the lower part, an earlier try may have gone, and the yes
    // below it. It is brought into view as a thumb would scroll.
    'sim-send-warning': (tester, stage) async {
      await _simulated(
        tester,
        stage,
        'a new approval warns of the earlier uncertainty',
      );
      await tester.ensureVisible(find.byKey(const Key('sim-yes-qst_3')));
      await tester.pump();
    },
    // Fault U18: an older backup is back and Sandy cannot confirm the send.
    'sim-send-restored': (tester, stage) =>
        _simulated(tester, stage, 'an older backup lacks the message'),
  };

  final looks = [
    for (final id in [true, false])
      for (final mode in [ThemeMode.light, ThemeMode.dark])
        for (final (size, scale) in [
          (window, 1.0),
          (const Size(1200, 800), 1.0),
          (const Size(390, 844), 1.0),
          (const Size(360, 740), 1.0),
          (window, 2.0),
          (const Size(390, 844), 2.0),
          (const Size(360, 740), 2.0),
        ])
          (id, mode, size, scale),
  ];

  // Owner: use without an account, every state of it.
  final guest = <String, Future<void> Function(WidgetTester, _Stage)>{
    'guest-onboarding': (tester, stage) => _guest(tester, stage, agreed: false),
    'ai-choice': (tester, stage) async {
      stage.host
        ..search = null
        ..programs = _programs
        ..show(brain: {..._guestBrain, 'assistants': <Object?>[]});
      await _frames(tester);
    },
    // Owner: "impor memory dulu, taruh setelah pilih AI".
    'memory': (tester, stage) async => _memory(tester, stage),
    // Owner: "tinggal button click import gitu … loading dan success import".
    'memory-app': (tester, stage) => _apps(tester, stage),
    'memory-app-asked': (tester, stage) async {
      await _apps(tester, stage);
      await _tap(tester, 'memory-import');
      stage.host.show();
      await _frames(tester);
    },
    'memory-app-told': (tester, stage) async {
      await _apps(tester, stage);
      stage.host
        ..recalls = [
          {'source': 'chatgpt_app', 'state': 'limit'},
        ]
        ..memory = [
          {'source': 'claude_app', 'text': 'Bandung', 'at': 1},
        ]
        ..show();
      await _frames(tester);
    },
    'memory-app-none': (tester, stage) async {
      await _apps(tester, stage);
      stage.host
        ..recalls = [
          {'source': 'chatgpt_app', 'state': 'limit'},
          {'source': 'claude_app', 'state': 'failed'},
        ]
        ..show();
      await _frames(tester);
    },
    'memory-app-menu': (tester, stage) async {
      stage.host.memory = [
        {'source': 'claude_app', 'text': 'Bandung', 'at': 1},
      ];
      await _apps(tester, stage);
      await _tap(tester, 'brain');
      await _tap(tester, 'memory-open');
    },
    'memory-ask': (tester, stage) async {
      await _memory(tester, stage);
      await _tap(tester, 'memory-copy');
      await _tap(tester, 'memory-put');
    },
    'memory-read': (tester, stage) async {
      await _memory(tester, stage);
      await _tap(tester, 'memory-put');
      await tester.enterText(
        find.byKey(const Key('memory-words')),
        stage.id
            ? '- Suka jawaban singkat, tanpa banyak penjelasan\n- Bekerja dalam bahasa Indonesia\n\nSandy\n- Disetujui: aplikasi memakai Flutter\n- Masih terbuka: review pengganti Codex'
            : '- Likes short answers without long explanations\n- Works in Indonesian\n\nSandy\n- Confirmed: the app uses Flutter\n- Open: what replaces the Codex review',
      );
      await _frames(tester);
    },
    // Owner: "lanjut impor skill, taruh di onboarding setelah impor memory".
    'skills': (tester, stage) => _skills(tester, stage),
    // Owner: "lanjut impor plugin, taruh di onboarding disatukan dengan skill
    // import".
    'skills-plugins': (tester, stage) => _skills(tester, stage, plugins: true),
    'skills-plugins-open': (tester, stage) async {
      await _skills(tester, stage, plugins: true);
      await _tap(tester, 'plugin-open');
      await _tap(tester, 'plugin-finance');
    },
    // Owner: "Impor koneksi, tanya sebelum mengubah".
    for (final name in ['connect', 'connect-wait', 'connect-no', 'change'])
      'service-$name': (tester, stage) async {
        stage.host.services = [
          _place('notion', 'mcp.notion.com', switch (name) {
            'connect-wait' => 'signing_in',
            _ => 'off',
          }, name == 'connect-no' ? 'declined' : null),
        ];
        stage.host.show(
          brain: ready,
          turns: [
            _atNotion(stage.id, now.millisecondsSinceEpoch, name == 'change'),
          ],
        );
        await _frames(tester);
      },
    'service-list': (tester, stage) async {
      stage.host
        ..skills = _someSkills(stage.id, kept: 3)
        ..turns = []
        ..services = [
          _place('notion', 'mcp.notion.com', 'on'),
          _place('linear', 'mcp.linear.app', 'signing_in'),
          _place('atlassian', 'mcp.atlassian.com', 'off'),
          _place('slack', 'mcp.slack.com', 'off', 'not_admitted'),
        ]
        ..show(brain: ready);
      await _frames(tester);
      await _tap(tester, 'brain');
      await _tap(tester, 'services-open');
    },
    'skills-some': (tester, stage) async {
      await _skills(tester, stage);
      await _tap(tester, 'skill-all');
      await _tap(tester, 'skill-laporan-mingguan');
    },
    'skills-wait': (tester, stage) async {
      stage.host.slow = Completer();
      await _skills(tester, stage);
    },
    'skills-kept': (tester, stage) async {
      stage.host
        ..skills = _someSkills(stage.id, kept: 3)
        ..turns = []
        ..show(brain: ready);
      await _frames(tester);
      await _tap(tester, 'brain');
      await _tap(tester, 'skills-open');
    },
    'memory-kept': (tester, stage) async {
      stage.host.memory = [
        {'source': 'chatgpt', 'text': '- Flutter', 'at': 1},
      ];
      await _memory(tester, stage);
      await _tap(tester, 'brain');
      await _tap(tester, 'memory-open');
    },
    'ai-search': (tester, stage) async {
      stage.host
        ..search = null
        ..programs = [
          for (final one in _programs) {...one, 'state': 'checking'},
        ]
        ..show(brain: {..._guestBrain, 'assistants': <Object?>[]});
      await _frames(tester);
    },
    'ai-choice-none': (tester, stage) async {
      stage.host
        ..search = null
        ..programs = [
          for (final one in _programs) {...one, 'state': 'missing'},
        ]
        ..show(brain: {..._guestBrain, 'assistants': <Object?>[]});
      await _frames(tester);
    },
    'ai-choice-free': (tester, stage) async {
      stage.host
        ..search = null
        ..programs = [
          for (final one in _programs) {...one, 'state': 'missing'},
        ]
        ..show(brain: {..._guestBrain, 'assistants': <Object?>[]});
      await _frames(tester);
      await _tap(tester, 'guest-agree');
    },
    'ai-choice-find': (tester, stage) async {
      stage.host
        ..search = null
        ..programs = _programs
        ..show(brain: {..._guestBrain, 'assistants': <Object?>[]});
      await _frames(tester);
      await tester.enterText(find.byKey(const Key('ai-find')), 'go');
      await _frames(tester);
    },
    'guest-services': (tester, stage) async {
      await _guest(tester, stage, agreed: false);
      await _tap(tester, 'guest-services');
    },
    'guest-first': (tester, stage) => _guest(tester, stage),
    'guest-answered': (tester, stage) =>
        _guestSent(tester, stage, answered: true),
    'guest-noanswer': (tester, stage) =>
        _guestSent(tester, stage, answered: false),
    'guest-agents': (tester, stage) async {
      await _guest(tester, stage);
      await _tap(tester, 'agent-options');
    },
  };

  final guestLooks = [
    for (final id in [true, false])
      for (final (size, scale) in [
        (const Size(1280, 800), 1.0),
        (const Size(390, 844), 1.0),
        (const Size(360, 740), 1.0),
        (const Size(390, 844), 2.0),
      ])
        (id, ThemeMode.light, size, scale),
  ];

  // Owner: several requests of one chat go on side by side.
  final tasks = <String, Future<void> Function(WidgetTester, _Stage)>{
    for (final name in ['tasks-mixed', 'tasks-working', 'tasks-sheet'])
      name: (tester, stage) async {
        stage.host.show(
          turns: _side(
            stage.id,
            now.millisecondsSinceEpoch,
            allWork: name == 'tasks-working',
          ),
        );
        await tester.pumpAndSettle();
        if (name == 'tasks-sheet') await _tap(tester, 'tasks-line');
      },
    // Owner: "misal codex untuk menulis, claude memeriksa".
    for (final name in ['project-works', 'project-ready', 'project-own'])
      name: (tester, stage) async {
        final works = name == 'project-works';
        stage.host.projects = [
          {
            ...project(
              folder: name == 'project-own' ? '/Users/me/Situs' : null,
            ),
            if (works)
              'doneBy': [
                {'role': 'write', 'by': 'chatgpt'},
              ],
          },
        ];
        stage.host.show(
          brain: {...ready, 'assistants': <Object?>[], 'roles': divided},
          turns: [
            turn(
              'm1',
              stage.id
                  ? 'Buatkan catatan kas RT yang bisa dibuka di HP'
                  : 'Make a cash book for our street that opens on a phone',
              work: works
                  ? {
                      ...work(
                        'running',
                        doing: {'kind': 'run', 'role': 'check', 'by': 'claude'},
                      ),
                      'began': now.millisecondsSinceEpoch - 252000,
                      'since': now.millisecondsSinceEpoch - 40000,
                      'steps': [
                        {
                          'kind': 'run',
                          'role': 'write',
                          'by': 'chatgpt',
                          'millis': 212000,
                        },
                      ],
                    }
                  : work('finished'),
              reply: works
                  ? null
                  : answer(
                      stage.id
                          ? 'Catatan kas sudah jadi. Anda bisa mencatat uang '
                                'masuk dan keluar, dan saldonya dihitung '
                                'sendiri.'
                          : 'The cash book is ready. You write down what comes '
                                'in and goes out, and it keeps the balance.',
                    ),
            ),
          ],
        );
        await tester.pumpAndSettle();
        if (name == 'project-own') {
          await _tap(tester, 'project-files-prj_1');
        }
      },
    'project-roles': (tester, stage) async {
      stage.host.show(
        brain: {...ready, 'assistants': <Object?>[], 'roles': divided},
      );
      await tester.pumpAndSettle();
      await _tap(tester, 'brain');
      await _tap(tester, 'roles-open');
    },
  };

  final taskLooks = [
    for (final id in [true, false])
      for (final (size, scale) in [
        (const Size(1280, 800), 1.0),
        (const Size(390, 844), 1.0),
        (const Size(360, 740), 1.0),
        (const Size(1280, 800), 2.0),
        (const Size(390, 844), 2.0),
      ])
        (id, ThemeMode.light, size, scale),
    for (final size in const [Size(1280, 800), Size(390, 844)])
      (true, ThemeMode.dark, size, 1.0),
  ];

  for (final (MapEntry(key: name, value: show), its) in [
    for (final state in tasks.entries)
      (
        state,
        // A wide window has the list beside the chat, with nothing to open.
        [
          for (final look in taskLooks)
            if (state.key != 'tasks-sheet' || look.$3.width < 900) look,
        ],
      ),
    for (final state in states.entries) (state, looks),
    for (final state in guest.entries)
      (
        state,
        [
          ...guestLooks,
          // The screen a person decides on, also in the dark.
          if (const {
            'guest-onboarding',
            'ai-choice',
            'ai-search',
            'memory',
            'memory-read',
            'memory-app',
            'memory-app-told',
            'skills',
            'skills-plugins',
            'service-connect',
            'service-change',
          }.contains(state.key))
            for (final (id, _, size, scale) in guestLooks)
              (id, ThemeMode.dark, size, scale),
        ],
      ),
  ]) {
    for (final (id, mode, size, scale) in its) {
      final file =
          '$name-${size.width.round()}x${size.height.round()}'
          '${scale == 1 ? '' : '-besar'}-${mode.name}-${id ? 'id' : 'en'}';
      testWidgets(
        file,
        (tester) async {
          await tester.runAsync(() async {
            const folder = 'assets/fonts/AtkinsonHyperlegible';
            await _load('Atkinson', [
              for (final weight in ['Regular', 'Medium', 'SemiBold'])
                '${folder}Next-$weight.ttf',
            ]);
            if (name.startsWith('tool-') || name == 'project-own') {
              await _load('AtkinsonMono', ['${folder}Mono-Regular.ttf']);
            }
            await _load('MaterialIcons', [
              '${Platform.environment['FLUTTER_ROOT']}'
                  '/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf',
            ]);
            pages = {
              _files[0].name: Preview(await _picture(_sheetOfNames)),
              _files[1].name: Preview(await _picture(_board)),
              _files[2].name: Preview(await _picture(_rules), pages: 1),
            };
          });
          debugDefaultTargetPlatformOverride = size.width < 600
              ? TargetPlatform.android
              : TargetPlatform.macOS;
          tester.platformDispatcher.textScaleFactorTestValue = scale;
          addTearDown(tester.platformDispatcher.clearAllTestValues);
          final host = _Program()
            ..search = _asking
            ..page = pages[_files[2].name]!.picture;
          folderCalled(tester, id ? 'Dokumen' : 'Documents');
          final stage = _Stage(host, FixtureFiles(), FixtureCapture(), id);
          await pumpApp(
            tester,
            DraftStore(tempDir()),
            languages: [id ? 'id-ID' : 'en-US'],
            host: host,
            size: size,
            themeMode: mode,
            ports: Ports(
              backups: stage.backups,
              keep: FixtureKeeper(),
              clock: const _Clock(),
              share: (at, {text, path}) async {},
              files: stage.files,
              capture: stage.capture,
              previews: FixturePreviews(pages),
              browse: name.startsWith('guest-') ? (_) async {} : null,
              folder: () async => null,
            ),
          );
          host.show();
          await tester.pumpAndSettle();
          debugDisableShadows = false;
          passed = Duration.zero;
          await show(tester, stage);
          // What moves on its own never settles.
          if (const [
            'voice',
            'sent',
            'backup-working',
            'sim-send-edit',
          ].contains(name)) {
            await tester.pump(const Duration(seconds: 1));
          } else {
            await settle(tester);
          }
          await tester.pump();
          await save(tester, file);
          debugDisableShadows = true;
          await tester.pumpWidget(const SizedBox());
          debugDefaultTargetPlatformOverride = null;
        },
        skip: _out == null || (_only != null && !RegExp(_only!).hasMatch(file)),
      );
    }
  }
}

Future<void> _memory(WidgetTester tester, _Stage stage) async {
  // The message that Sandy copied is all there is in the clipboard.
  final messenger = tester.binding.defaultBinaryMessenger;
  Object? copied;
  messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
    if (call.method == 'Clipboard.setData') copied = call.arguments;
    return call.method == 'Clipboard.getData' ? copied : null;
  });
  addTearDown(
    () => messenger.setMockMethodCallHandler(SystemChannels.platform, null),
  );
  stage.host
    ..search = null
    ..memory ??= []
    ..programs = _programs
    ..show(brain: {..._guestBrain, 'assistants': <Object?>[]});
  await _frames(tester);
  await _tap(tester, 'guest-agree');
}

/// The page as it is where ChatGPT and Claude are chosen.
Future<void> _apps(WidgetTester tester, _Stage stage) async {
  await _memory(tester, stage);
  stage.host
    ..skills = const []
    ..show(
      brain: {
        ...ready,
        'assistants': _programs,
        'chosen': ['chatgpt', 'claude'],
      },
    );
  await _frames(tester);
}

Map<String, Object?> _place(
  String name,
  String site,
  String state, [
  String? problem,
]) => {
  'name': name,
  'site': site,
  'address': 'https://$site/mcp',
  'state': state,
  'problem': ?problem,
};

/// Use: the owner keeps notes of meetings in Notion.
Map<String, Object?> _atNotion(bool id, int at, bool change) => {
  'messageId': 'msg_notion',
  'at': at,
  'parts': [
    {
      'kind': 'text',
      'text': id
          ? 'Rapikan catatan rapat kemarin di Notion.'
          : "Tidy up yesterday's meeting notes in Notion.",
      'marks': <Object?>[],
    },
  ],
  'work': {
    'workId': 'wrk_notion',
    'state': 'needs_permission',
    'revision': '1',
    'questions': [
      {
        'questionId': 'qst_notion',
        'kind': change ? 'change' : 'connect',
        'service': 'notion',
        'site': 'mcp.notion.com',
        if (!change) 'address': 'https://mcp.notion.com/mcp',
        if (change) ...{
          'act': 'Create a page',
          'call': 'c',
          'sends': [
            {
              'name': 'title',
              'value': id ? 'Rapat 28 Desember' : 'Meeting, 28 December',
            },
            {
              'name': 'content',
              'value': id
                  ? '## Keputusan\n- Rilis ditunda ke 12 Januari\n- Rina menyiapkan daftar harga baru\n\n## Tugas\n- Dimas: hubungi percetakan sebelum Jumat\n- Sari: kirim rincian biaya ke klien\n- Rina: cek ulang daftar harga\n\n## Belum diputuskan\n- Tempat acara, menunggu jawaban dua gedung\n- Siapa yang memegang akun media sosial selama libur\n'
                  : '## Decisions\n- The release moves to 12 January\n- Rina prepares the new price list\n\n## Tasks\n- Dimas: call the printer before Friday\n- Sari: send the costs to the client\n- Rina: check the price list again\n\n## Open\n- The venue, two places have yet to answer\n- Who looks after the social media account during the holidays\n',
            },
          ],
        },
      },
    ],
  },
};

/// Use: some of what the owner has on in Claude Code and on claude.ai.
List<Skill> _somePlugins() => [
  for (final (name, holds, connects, services) in const [
    ('basecamp', 1, false, <String>[]),
    ('data', 10, true, ['amplitude', 'atlassian', 'bigquery', 'hex']),
    ('design', 7, true, ['asana', 'atlassian', 'figma', 'linear', 'notion']),
    ('figma', 17, false, ['figma']),
    ('finance', 8, true, <String>[]),
    ('firebase', 0, true, <String>[]),
    ('legal', 9, true, ['atlassian', 'box', 'slack']),
    ('superpowers', 15, false, <String>[]),
  ])
    (
      name: name,
      about: '',
      kept: false,
      tooBig: false,
      holds: holds,
      connects: connects,
      services: services,
    ),
];

Future<void> _skills(
  WidgetTester tester,
  _Stage stage, {
  bool plugins = false,
}) async {
  stage.host.skills = [
    if (plugins) ..._somePlugins(),
    ..._someSkills(stage.id),
  ];
  await _memory(tester, stage);
  await _tap(tester, 'memory-done');
}

/// Use: what a person who works with Claude and Codex has on their computer.
List<Skill> _someSkills(bool id, {int kept = 0}) {
  final all = {
    'arsip-foto': id
        ? 'Menamai foto kegiatan menurut tanggal dan tempatnya.'
        : 'Names photos of events after their day and place.',
    'balas-email': id
        ? 'Membalas email pelanggan dengan sopan dan singkat.'
        : 'Answers customers politely and briefly.',
    'kimai-handler': id
        ? 'Mengisi lembar waktu kerja harian di Kimai dari catatan rapat dan daftar tugas.'
        : 'Fills in the daily time sheet in Kimai from meeting notes and the task list.',
    'laporan-mingguan': id
        ? 'Menyusun laporan mingguan untuk klien. Mulai dari angka.'
        : 'Writes the weekly report for clients. Starts with the numbers.',
    'notulen-rapat': id
        ? 'Merapikan catatan rapat menjadi keputusan dan tugas.'
        : 'Turns meeting notes into decisions and tasks.',
    'obsidian-markdown': 'Create and edit Obsidian Flavored Markdown.',
    'pdf': 'Read, split, merge and fill in PDF files.',
    'pustaka-foto': '',
    'surat-resmi': id
        ? 'Menulis surat resmi dengan kop dan nomor surat.'
        : 'Writes formal letters with a letterhead and number.',
    'unslop': 'Remove the signs of AI writing from a text.',
  };
  return [
    for (final (at, one) in all.entries.indexed)
      (
        name: one.key,
        about: one.value,
        kept: at < kept,
        tooBig: one.key == 'pustaka-foto',
        holds: null,
        connects: false,
        services: const [],
      ),
  ];
}

class _Stage {
  _Stage(this.host, this.files, this.capture, this.id);
  final _Program host;
  final FixtureFiles files;
  final FixtureCapture capture;
  final backups = FixtureBackups();

  /// In Indonesian.
  final bool id;
}

class _Clock implements ClockPort {
  const _Clock();
  @override
  Future<void> stay(bool on) async {}
  @override
  Future<void> askNews() async {}
  @override
  Future<void> news(String title, String text) async {}
  @override
  Future<bool> opensAtStart() async => true;
  @override
  Future<bool> openAtStart(bool on) async => on;
}
