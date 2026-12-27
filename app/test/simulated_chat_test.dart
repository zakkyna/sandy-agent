// A simulated send in the chat: the question, the edit, the warning and the
// receipts. Every reply comes from protocol/fixtures/send-exchanges.json, with
// invented .invalid addresses, and nothing here leaves the test.
import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';

import 'question_test.dart' show byKey, press, settle, shown;
import 'support.dart';

const _edit = 'sim-edit-qst_1';
const _editField = 'sim-field-qst_1';
const _editSave = 'sim-save-qst_1';

final _exchanges = (fixture('send-exchanges.json')! as List<Object?>)
    .cast<Map<String, Object?>>();

Map<String, Object?> _exchange(String name) =>
    _exchanges.firstWhere((e) => e['name'] == name);

Map<String, dynamic> _copy(Object? json) =>
    jsonDecode(jsonEncode(json)) as Map<String, dynamic>;

Map<String, dynamic> _chatOf(String name) =>
    _copy(_exchange(name)['reply'])['chat'] as Map<String, dynamic>;

/// A program that shows one chat. A revision shows [next] and every answer is
/// the receipt of the fixture, for the command that was sent.
class SendHost implements HostClient {
  SendHost(this.chat, {this.next});
  Map<String, dynamic> chat;
  Map<String, dynamic>? next;
  bool loseEdit = false;
  final asked = <Map<String, Object?>>[];
  final news = StreamController<HostReply>.broadcast();

  List<Map<String, Object?>> of(String operation) => [
    for (final r in asked)
      if (r['operation'] == operation) r,
  ];

  HostReply get _chat => decodeReply({
    'protocol': {'major': 1, 'minor': 0},
    'status': 'ok',
    'chat': chat,
  });

  void show() => news.add(_chat);

  @override
  Stream<HostReply> get updates => news.stream;

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    asked.add(request);
    switch (request['operation']) {
      case 'GetChat':
        return _chat;
      case 'ReviseSend':
        if (loseEdit) throw TimeoutException('simulation interrupted');
        final reply = _copy(_exchange('edit before approval')['reply']);
        reply['receipt']['commandId'] = request['commandId'];
        if (next != null) chat = next!;
        return decodeReply(reply);
      case 'AnswerQuestion':
        final reply = _copy(
          _exchange('yes to exactly the revised words')['reply'],
        );
        reply['receipt']['commandId'] = request['commandId'];
        return decodeReply(reply);
      default:
        return const RefusedReply('unavailable');
    }
  }
}

Future<SendHost> _open(
  WidgetTester tester,
  Map<String, dynamic> chat, {
  Map<String, dynamic>? next,
  String language = 'en-US',
  Size size = const Size(1280, 800),
}) async {
  final host = SendHost(chat, next: next);
  addTearDown(host.news.close);
  await pumpApp(
    tester,
    DraftStore(tempDir()),
    host: host,
    languages: [language],
    size: size,
  );
  host.show();
  await settle(tester);
  return host;
}

void main() {
  // Fault U04, Use U45. An old press may outlast the full delay on an
  // edited preview. Reusing its id is not permission for a changed send.
  for (final change in [
    'words',
    'recipient',
    'attachment bytes',
    'warning',
    'deadline',
    'work revision',
    'replacement job',
    'restored authority',
    'a temporary hold',
    'identical refresh',
  ]) {
    testWidgets('a held yes on an edited preview after $change', (
      tester,
    ) async {
      final host = await _open(
        tester,
        _chatOf('fresh preview for the edited words'),
      );
      const key = 'sim-yes-qst_2';
      final yes = byKey(key);
      await tester.ensureVisible(yes);
      await settle(tester);
      final previous = tester.widget<TextButton>(yes).onPressed!;
      final gesture = await tester.startGesture(tester.getCenter(yes));
      await tester.pump();
      final next = _copy(host.chat);
      final work = next['turns'][0]['work'] as Map;
      final question = work['questions'][0] as Map;
      switch (change) {
        case 'words':
          question['text'] = 'Catatan rapat\nJumat pukul 10.';
        case 'recipient':
          question['recipients'][0] = 'rina@example.invalid';
        case 'attachment bytes':
          question['attachments'][0]['digest'] = digestB;
        case 'warning':
          question['mayHaveSent'] = true;
        case 'deadline':
          question['expiresAt'] += 1000;
        case 'work revision':
          work['revision'] = '2';
        case 'replacement job':
          work['workId'] = 'wrk_2';
        case 'restored authority':
          next['authorityGeneration'] = '2';
        case 'a temporary hold':
          host.chat['sendHeld'] = true;
          host.show();
          await settle(tester);
          expect(tester.widget<TextButton>(yes).onPressed, isNull);
      }
      host.chat = next;
      host.show();
      await settle(tester);
      await gesture.up();
      await settle(tester);
      if (change != 'identical refresh') {
        expect(host.of('AnswerQuestion'), isEmpty);
        previous();
        await settle(tester);
        expect(host.of('AnswerQuestion'), isEmpty);
        await press(tester, key);
      }
      final command = host.of('AnswerQuestion').single;
      expect(command['questionId'], 'qst_2');
      expect(command['expectedRevision'], work['revision']);
      expect(command['authorityGeneration'], next['authorityGeneration']);
      expect(command['answer'], 'yes');
    });
  }

  // Fault: on a phone the way down covered the edit action on the first card.
  testWidgets('the way down leaves approval controls clear', (tester) async {
    await _open(
      tester,
      _chatOf('the original simulation in Indonesian'),
      language: 'id-ID',
      size: const Size(360, 740),
    );
    await Scrollable.ensureVisible(tester.element(byKey(_edit)), alignment: 1);
    await settle(tester);
    expect(byKey(_edit), findsOneWidget);
    final down = byKey('to-end');
    expect(down, findsOneWidget);
    final bounds = tester.getRect(down);
    for (final key in [_edit, 'sim-no-qst_1', 'sim-yes-qst_1']) {
      final visible = tester
          .getRect(byKey(key))
          .intersect(tester.getRect(byKey('extras-chat')));
      if (!visible.isEmpty) {
        expect(bounds.overlaps(visible), isFalse, reason: key);
      }
    }
    await tester.tap(down);
    await settle(tester);
    expect(byKey('sim-yes-qst_1').hitTestable(), findsOneWidget);
  });

  // Use U45: a yes names the question and the work it was shown with, and one
  // press is one answer.
  testWidgets('a yes names the exact question and counts once', (tester) async {
    final host = await _open(
      tester,
      _chatOf('the original simulation in Indonesian'),
    );
    expect(shown('Catatan rapat'), findsWidgets);
    expect(shown('ayu@example.invalid'), findsWidgets);
    await press(tester, 'sim-yes-qst_1');
    final sent = host.of('AnswerQuestion').single;
    expect(sent, {
      'protocol': {'major': 1, 'minor': 0},
      'operation': 'AnswerQuestion',
      'commandId': sent['commandId'],
      'authorityGeneration': '1',
      'questionId': 'qst_1',
      'expectedRevision': '1',
      'answer': 'yes',
    });
    // The chat still shows the question; a second press asks nothing.
    await press(tester, 'sim-yes-qst_1');
    expect(host.of('AnswerQuestion'), hasLength(1));
  });

  // Use U45: new words are a revision, never an answer. The yes that follows is
  // to the new question, and the old one is never answered.
  testWidgets('an edit revises, and a separate yes is to the new question', (
    tester,
  ) async {
    final host = await _open(
      tester,
      _chatOf('the original simulation in Indonesian'),
      next: _chatOf('fresh preview for the edited words'),
    );
    await press(tester, _edit);
    await tester.enterText(byKey(_editField), 'Catatan rapat\nKamis pukul 10.');
    await tester.pump();
    await press(tester, _editSave);
    final revised = host.of('ReviseSend').single;
    expect(revised, {
      ...(_exchange('edit before approval')['request']! as Map),
      'commandId': revised['commandId'],
    });
    expect(host.of('AnswerQuestion'), isEmpty);
    expect(shown('Kamis pukul 10.'), findsWidgets);
    expect(byKey('sim-yes-qst_1'), findsNothing);
    await press(tester, 'sim-yes-qst_2');
    final sent = host.of('AnswerQuestion').single;
    expect(sent['questionId'], 'qst_2');
    expect(sent['answer'], 'yes');
    expect(sent['commandId'], isNot(revised['commandId']));
  });

  // Fault U04: losing a revision keeps its exact words and never approves it.
  testWidgets('a failed edit can be tried again without a yes', (tester) async {
    final host = await _open(
      tester,
      _chatOf('the original simulation in Indonesian'),
      next: _chatOf('fresh preview for the edited words'),
    );
    const draft = 'Catatan rapat\nKamis pukul 10.';
    host.loseEdit = true;
    await press(tester, _edit);
    await tester.enterText(byKey(_editField), draft);
    await tester.pump();
    await press(tester, _editSave);
    expect(tester.widget<TextField>(byKey(_editField)).controller!.text, draft);
    expect(host.of('AnswerQuestion'), isEmpty);
    expect(host.of('ReviseSend').single['text'], draft);
    host.loseEdit = false;
    await press(tester, _editSave);
    expect(host.of('ReviseSend'), hasLength(2));
    expect(host.of('ReviseSend').last['text'], draft);
    expect(host.of('AnswerQuestion'), isEmpty);
    expect(byKey('sim-yes-qst_1'), findsNothing);
    expect(byKey('sim-yes-qst_2'), findsOneWidget);
  });

  // Fault U04: an earlier try may have gone out, and a new yes may repeat it.
  testWidgets('a new question warns that the earlier try may have gone', (
    tester,
  ) async {
    const warning = 'Sandy could not confirm the last attempt.';
    await _open(tester, _chatOf('the original simulation in Indonesian'));
    expect(shown(warning), findsNothing);
    final host = await _open(
      tester,
      _chatOf('a new approval warns of the earlier uncertainty'),
    );
    expect(shown(warning), findsOneWidget);
    await press(tester, 'sim-yes-qst_3');
    expect(host.of('AnswerQuestion').single['questionId'], 'qst_3');
  });

  // Use U38 and Fault U18: a no is its own answer, and a hold takes the yes
  // away while Sandy checks what happened before.
  testWidgets('a no is answered, and a hold blocks every yes', (tester) async {
    final host = await _open(
      tester,
      _chatOf('the original simulation in Indonesian'),
    );
    await press(tester, 'sim-no-qst_1');
    expect(host.of('AnswerQuestion').single['answer'], 'no');
    await tester.pumpWidget(const SizedBox());

    final held = _chatOf('the original simulation in Indonesian')
      ..['sendHeld'] = true;
    final blocked = await _open(tester, held);
    expect(shown('Simulations are on hold.'), findsOneWidget);
    if (byKey('sim-yes-qst_1').evaluate().isNotEmpty) {
      await tester.ensureVisible(byKey('sim-yes-qst_1'));
      await tester.tap(byKey('sim-yes-qst_1'), warnIfMissed: false);
      await settle(tester);
    }
    expect(blocked.of('AnswerQuestion'), isEmpty);
    expect(blocked.of('ReviseSend'), isEmpty);
  });

  // Fault U18: the hold shows with no message in the chat at all.
  testWidgets('the hold is said in a chat without turns', (tester) async {
    final chat = _chatOf('unresolved recovery history');
    expect(chat['turns'], isEmpty);
    final host = await _open(tester, chat);
    expect(shown('Simulations are on hold.'), findsOneWidget);
    expect(
      shown('Sandy could not verify the previous results.'),
      findsOneWidget,
    );
    expect(host.of('AnswerQuestion'), isEmpty);
  });

  // Use U45, U38, U34 and Fault U04: each end of a send is its own receipt,
  // and none says that something was really sent.
  testWidgets('each status has its own receipt', (tester) async {
    for (final (name, words) in const [
      ('simulated send accepted', 'Simulation completed. No message was sent.'),
      ('simulated send declined', 'You declined the simulation.'),
      ('simulated send canceled', 'Stopped before the simulation started.'),
      (
        'simulated send uncertain',
        'Sandy could not confirm the simulation. No real message was sent.',
      ),
    ]) {
      await _open(tester, _chatOf(name));
      expect(shown(words), findsOneWidget, reason: name);
      expect(shown('ayu@example.invalid'), findsWidgets, reason: name);
      expect(byKey('sim-yes-qst_2'), findsNothing, reason: name);
      await tester.pumpWidget(const SizedBox());
    }
  });

  // Fault U18: an older backup returned without the message. The record stays
  // visible as uncertain, and nothing in it can be said yes to.
  testWidgets('an uncertain send without its message is still shown', (
    tester,
  ) async {
    await _open(tester, _chatOf('an older backup lacks the message'));
    expect(tester.takeException(), isNull);
    expect(
      shown(
        'Sandy could not confirm the simulation. No real message was sent.',
      ),
      findsOneWidget,
    );
    expect(byKey('sim-yes-qst_2'), findsNothing);
  });
}
