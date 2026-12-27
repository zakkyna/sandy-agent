// The shared exchanges are synthetic. No real tool or computer is contacted.
import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/ports.dart';
import 'package:sandy/tool_card.dart';

import 'question_test.dart' show WebHost, byKey, press, settle;
import 'support.dart';

typedef _Json = Map<String, dynamic>;

_Json _example(int i, [String key = 'reply']) =>
    (fixture('tool-exchanges.json')! as List)[i][key] as _Json;
_Json _chat(int i) => _example(i)['chat'] as _Json;
_Json _work(_Json chat) => chat['turns'][0]['work'] as _Json;
_Json _preview(_Json chat) => _work(chat)['questions'][0] as _Json;

class _Host extends WebHost {
  _Host(super.chat);

  bool loseReply = false, keepChat = false;
  Completer<void>? held;

  List<Map<String, Object?>> get removals => [
    for (final request in asked)
      if (request['operation'] == 'RemoveTool') request,
  ];

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    final remove = request['operation'] == 'RemoveTool';
    if (!remove && request['operation'] != 'AnswerQuestion') {
      return super.exchange(request);
    }
    asked.add(request);
    if (held != null) await held!.future;
    if (loseReply) throw const SocketException('lost');
    final yes = request['answer'] == 'yes';
    final (next, receipt) = remove
        ? (8, 9)
        : yes
        ? (3, 1)
        : (4, 2);
    if (!keepChat) chat = _chat(next);
    final reply = _example(receipt);
    reply['receipt']['commandId'] = request['commandId'];
    return decodeReply(reply);
  }
}

Future<_Host> _open(
  WidgetTester tester, {
  int state = 0,
  _Json? chat,
  bool large = false,
  bool id = false,
}) async {
  final host = _Host(chat ?? _chat(state));
  if (chat == null && state == 0) {
    _preview(host.chat)['expiresAt'] = DateTime.now()
        .add(const Duration(minutes: 10))
        .millisecondsSinceEpoch;
  }
  if (large) {
    tester.platformDispatcher.textScaleFactorTestValue = 2;
    addTearDown(tester.platformDispatcher.clearAllTestValues);
  }
  await pumpApp(
    tester,
    DraftStore(tempDir()),
    host: host,
    ports: Ports(transfer: ManualTransfer()),
    size: const Size(360, 740),
    languages: [id ? 'id-ID' : 'en-US'],
    themeMode: id ? ThemeMode.light : ThemeMode.dark,
  );
  host.show(host.chat);
  await settle(tester);
  return host;
}

const _yes = 'yes-tool_q1', _no = 'no-tool_q1';
const _details = 'tool-details-tool_q1';
const _remove = 'remove-tool-tool_q1', _confirm = 'confirm-remove-tool_q1';
VoidCallback? _action(WidgetTester tester, String key) =>
    tester.widget<TextButton>(byKey(key)).onPressed;

void main() {
  // Owner U37, U40. Host and app agree on every tool exchange.
  test('host and app agree on every tool exchange and command', () {
    final chat = decodeReply(_example(0)) as ChatReply;
    final work = chat.turns.single.work!;
    final preview = work.questions.single as ToolQuestion;
    expect(preview.files.single.name, 'notes.txt');
    expect(preview.output, 'draft.txt');
    expect(preview.expiresAt.millisecondsSinceEpoch, 1900000900000);
    for (final index in [1, 2]) {
      final receipt = decodeReply(_example(index)) as ControlReply;
      expect(
        answerQuestion(
          commandId: receipt.commandId,
          authorityGeneration: chat.authorityGeneration,
          questionId: preview.questionId,
          expectedRevision: work.revision,
          yes: index == 1,
        ),
        _example(index, 'request'),
      );
    }
    for (final (index, status) in ToolStatus.values.indexed) {
      final reply = decodeReply(_example(index + 3)) as ChatReply;
      final record = reply.toolSetups.single;
      expect(record.status, status);
      expect(record.workId, work.workId);
      expect(record.questionId, preview.questionId);
      expect(record.digest, preview.digest);
      if (status == ToolStatus.ready) {
        expect(
          removeTool(
            commandId: 'remove',
            authorityGeneration: reply.authorityGeneration,
            setup: record,
          ),
          _example(9, 'request'),
        );
      }
    }
    expect((decodeReply(_example(9)) as AppliedReply).workId, work.workId);
    expect((decodeReply(_example(10)) as RefusedReply).code, 'conflict');
    final held = _example(9);
    held['receipt']['held'] = ['wrk_1'];
    expect(decodeReply(held), isA<UpdateNeededReply>());
    // The host can add a suffix to distinguish identical input names.
    final renamed = _example(0);
    _preview(renamed['chat'])['files'][0]['name'] = '${'a' * 196} (2).txt';
    expect(decodeReply(renamed), isA<ChatReply>());
  });

  // Misuse. A missing fact or broader effect never enables approval.
  test('a missing fact or broader effect never enables the decision', () {
    void refused(void Function(_Json chat, _Json question) change) {
      final reply = _example(0);
      final chat = reply['chat'] as _Json;
      change(chat, _preview(chat));
      expect(decodeReply(reply), isA<UpdateNeededReply>(), reason: '$reply');
    }

    for (final key in _preview(_chat(0)).keys) {
      refused((chat, q) => q.remove(key));
    }
    for (final item in <String, Object?>{
      'unknownEffect': true,
      'network': true,
      'cost': 1,
      'access': 'all_files',
      'computer': 'remote',
      'questionId': '',
      'toolId': 'other',
      'version': 'latest',
      'publisher': '  ',
      'purpose': 'A\u202etool',
      'source': 'fixture:other@1.2.3',
      'digest': 'sha256:abc',
      'size': 4194305,
      'expiresAt': -1,
      'files': [],
      'accepts': ['image/png'],
      'produces': ['*/*'],
      'output': '../copy.txt',
    }.entries) {
      refused((chat, q) => q[item.key] = item.value);
    }
    refused((chat, q) => q['files'][0]['size'] = 8388609);
    refused((chat, q) => q['files'][0]['digest'] = '');
    refused((chat, q) => q['output'] = '${'a' * 200}.txt');
    refused((chat, q) => q['files'][0]['name'] = '..');
    refused((chat, q) => q['files'].add(q['files'][0]));
    refused((chat, q) => chat.remove('authorityGeneration'));
    refused((chat, q) => chat['channelId'] = 'other');
    refused((chat, q) => _work(chat)['revision'] = '');
    refused((chat, q) => _work(chat)['state'] = 'finished');
    refused((chat, q) => _work(chat)['questions'].add(q));
    refused((chat, q) => chat['toolSetups'] = _chat(3)['toolSetups']);
    refused((chat, q) {
      final record = _chat(3)['toolSetups'][0];
      record['questionId'] = 'other';
      chat['toolSetups'] = [record];
    });
    for (final key in ['messageId', 'status', 'digest']) {
      final reply = _example(3);
      reply['chat']['toolSetups'][0][key] = 'other';
      expect(decodeReply(reply), isA<UpdateNeededReply>());
    }
  });

  // Owner U37, U40. Setup keeps every fact across language changes.
  testWidgets('setup keeps every fact when the language changes', (
    tester,
  ) async {
    final host = await _open(tester);
    final q = _preview(host.chat);
    expect(find.byType(ToolConsent), findsOneWidget);
    expect(find.textContaining('Test computer · 19 B · Free'), findsOneWidget);
    expect(
      find.textContaining('Synthetic publisher · Version 1.2.3'),
      findsOneWidget,
    );
    expect(
      find.textContaining('only read the files you select'),
      findsOneWidget,
    );
    expect(find.textContaining('works offline'), findsOneWidget);
    expect(find.textContaining('won’t download'), findsOneWidget);
    expect(find.textContaining('Decide by'), findsOneWidget);
    await press(tester, _details);
    for (final language in ['id', 'en']) {
      await chooseLanguage(tester, language);
      await settle(tester);
      expect(find.textContaining('notes.txt · 5 B'), findsOneWidget);
      expect(find.text('draft.txt'), findsOneWidget);
      expect(find.text(q['purpose']), findsOneWidget);
      expect(find.text(q['source']), findsOneWidget);
      expect(find.text(q['license']), findsOneWidget);
      expect(find.text(q['digest']), findsOneWidget);
      expect(find.textContaining(q['files'][0]['digest']), findsOneWidget);
      expect(find.text('text/plain'), findsNWidgets(2));
      expect(
        find.textContaining(language == 'id' ? '19 B · Gratis' : '19 B · Free'),
        findsOneWidget,
      );
      expect(host.answers, isEmpty);
    }
    await press(tester, _yes);
    expect({
      ...host.answers.single,
      'commandId': 'yes',
    }, _example(1, 'request'));
    expect(find.byType(ToolConsent), findsNothing);
    expect(
      find.textContaining('Sandy can use Test formatter 1.2.3'),
      findsOneWidget,
    );
    expect(find.text('Done'), findsNothing);
    expect(byKey(_remove), findsOneWidget);
    expect(host.removals, isEmpty);
  });

  // Owner U37, U40. People using large text can read the details and decline.
  testWidgets('200% Indonesian at 360px can decline after inspecting details', (
    tester,
  ) async {
    final host = await _open(tester, large: true, id: true);
    await press(tester, _details);
    await press(tester, _no);
    expect({...host.answers.single, 'commandId': 'no'}, _example(2, 'request'));
    expect(find.textContaining('Tidak ada yang diunduh'), findsOneWidget);
    expect(byKey(_remove), findsNothing);
  });

  // Fault. An expired question cannot be approved.
  testWidgets('an expired question cannot be approved', (tester) async {
    final chat = _chat(0);
    _preview(chat)['expiresAt'] = 1;
    final host = await _open(tester, chat: chat);
    expect(_action(tester, _yes), isNull);
    expect(find.textContaining('Time’s up'), findsOneWidget);
    await press(tester, _no);
    expect(host.answers.single['answer'], 'no');
  });

  // Fault. Offline or replaced cards cannot reuse an old press.
  testWidgets(
    'offline, unsupported and replaced cards cannot reuse an old press',
    (tester) async {
      final host = await _open(tester);
      final previous = _action(tester, _yes)!;
      host.news.add(const UnreachableReply());
      await settle(tester);
      expect(_action(tester, _yes), isNull);
      previous();
      final changed = _chat(0);
      _preview(changed)['network'] = true;
      host.show(changed);
      await settle(tester);
      expect(_action(tester, _yes), isNull);
      previous();
      final next = _chat(0);
      _preview(next)['output'] = 'later.txt';
      _work(next)['revision'] = '2';
      host.show(next);
      await settle(tester);
      previous();
      expect(host.answers, isEmpty);
      expect(find.text('later.txt'), findsOneWidget);
      await press(tester, _yes);
      expect(host.answers.single['expectedRevision'], '2');
    },
  );

  // Misuse. A held press cannot approve a changed file on release.
  testWidgets('a held finger cannot approve a different file on release', (
    tester,
  ) async {
    final host = await _open(tester);
    await tester.ensureVisible(byKey(_yes));
    await settle(tester);
    final gesture = await tester.startGesture(tester.getCenter(byKey(_yes)));
    await tester.pump();
    final replacement = _chat(0);
    _preview(replacement)['files'][0]['digest'] = digestB;
    _work(replacement)['revision'] = '2';
    host.show(replacement);
    await settle(tester);
    await gesture.up();
    await settle(tester);
    expect(host.answers, isEmpty);
    await press(tester, _yes);
    expect(host.answers.single['expectedRevision'], '2');
  });

  // Misuse. Removal consent does not carry to another release.
  testWidgets('removal consent does not carry over to another release', (
    tester,
  ) async {
    final host = await _open(tester, state: 3);
    await press(tester, _remove);
    await tester.ensureVisible(byKey(_confirm));
    await settle(tester);
    final gesture = await tester.startGesture(
      tester.getCenter(byKey(_confirm)),
    );
    await tester.pump();
    final replacement = _chat(3);
    replacement['toolSetups'][0]['digest'] = digestB;
    host.show(replacement);
    await settle(tester);
    await gesture.up();
    await settle(tester);
    expect(host.removals, isEmpty);
    expect(byKey(_confirm), findsNothing);
    await press(tester, _remove);
    await press(tester, _confirm);
    expect(host.removals.single['digest'], digestB);
  });

  // Fault U04. A lost reply still needs a fresh decision for a new revision.
  testWidgets(
    'a newly reviewed revision needs a fresh decision even after a lost reply',
    (tester) async {
      final host = await _open(tester);
      host.loseReply = true;
      await press(tester, _yes);
      final changed = _chat(0);
      _preview(changed)['files'][0]['digest'] = digestB;
      _work(changed)['revision'] = '2';
      host.show(changed);
      await settle(tester);
      expect(host.answers, hasLength(1));
      expect(find.textContaining('couldn’t confirm your choice'), findsNothing);
      host.loseReply = false;
      await press(tester, _yes);
      expect(host.answers, hasLength(2));
      expect(host.answers.last['expectedRevision'], '2');
      expect(
        host.answers.last['commandId'],
        isNot(host.answers.first['commandId']),
      );
    },
  );

  // Fault U04. After a lost reply, repeated presses use one decision.
  testWidgets(
    'double presses and retries use one decision after a lost reply',
    (tester) async {
      final host = await _open(tester);
      host.loseReply = true;
      final yes = _action(tester, _yes)!;
      yes();
      yes();
      await settle(tester);
      expect(host.answers, hasLength(1));
      expect(
        find.textContaining('couldn’t confirm your choice'),
        findsOneWidget,
      );
      expect(byKey(_remove), findsNothing);
      host.loseReply = false;
      await press(tester, _yes);
      expect(host.answers, hasLength(2));
      expect(host.answers.last, host.answers.first);
    },
  );

  // Owner U37, U40. Removal can be canceled and names one release.
  testWidgets(
    'removal can be canceled and identifies one release after switching languages',
    (tester) async {
      final host = await _open(tester, state: 3, large: true);
      await press(tester, _remove);
      await press(tester, 'keep-tool-tool_q1');
      expect(host.removals, isEmpty);
      await press(tester, _remove);
      await press(tester, _details);
      await chooseLanguage(tester, 'id');
      await settle(tester);
      expect(find.text('Hapus Test formatter 1.2.3?'), findsOneWidget);
      expect(find.textContaining('File Anda tetap ada'), findsOneWidget);
      expect(find.text(_chat(3)['toolSetups'][0]['digest']), findsOneWidget);
      await press(tester, _confirm);
      expect({
        ...host.removals.single,
        'commandId': 'remove',
      }, _example(9, 'request'));
      expect(find.textContaining('File Anda tetap utuh'), findsOneWidget);
      expect(byKey(_remove), findsNothing);
    },
  );

  // Fault U04. Retrying an unconfirmed removal reuses the same ID.
  testWidgets(
    'a receipt alone cannot confirm removal, retries use the same command',
    (tester) async {
      final host = await _open(tester, state: 7);
      expect(
        find.textContaining('won’t try again automatically'),
        findsOneWidget,
      );
      host.keepChat = true;
      await press(tester, _remove);
      await press(tester, _confirm);
      expect(find.textContaining('couldn’t confirm removal'), findsOneWidget);
      expect(find.textContaining('Sandy removed'), findsNothing);
      host.keepChat = false;
      await press(tester, _confirm);
      expect(host.removals, hasLength(2));
      expect(host.removals.last, host.removals.first);
      expect(find.textContaining('Sandy removed'), findsOneWidget);
    },
  );

  // Fault. A restore dismisses removal and ignores a late response.
  testWidgets('a restore dismisses removal and ignores a late response', (
    tester,
  ) async {
    final host = await _open(tester, state: 6);
    final hold = Completer<void>();
    host.held = hold;
    await press(tester, _remove);
    final old = _action(tester, _confirm)!;
    old();
    old();
    await settle(tester);
    expect(host.removals, hasLength(1));
    host.show(_chat(3)..['authorityGeneration'] = '2');
    await settle(tester);
    old();
    hold.complete();
    await settle(tester);
    expect(host.removals, hasLength(1));
    expect(byKey(_confirm), findsNothing);
    expect(byKey(_remove), findsOneWidget);
    expect(find.textContaining('Sandy removed'), findsNothing);
    host.show(_chat(5));
    await settle(tester);
    expect(byKey(_remove), findsNothing);
    expect(find.textContaining('was canceled'), findsOneWidget);
  });
}
