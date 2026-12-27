// Simulated sends: only the fake service and invented addresses. Every reply
// comes from protocol/fixtures/send-exchanges.json.
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:sandy/client.dart';

import 'support.dart';

final _exchanges = (fixture('send-exchanges.json')! as List<Object?>)
    .cast<Map<String, Object?>>();

Map<String, Object?> exchange(String name) =>
    _exchanges.firstWhere((e) => e['name'] == name);

Map<String, dynamic> copy(Object? json) =>
    jsonDecode(jsonEncode(json)) as Map<String, dynamic>;

/// The chat of [name], free to change.
Map<String, dynamic> chatOf(String name) =>
    copy(exchange(name)['reply'])['chat'] as Map<String, dynamic>;

HostReply decodeChat(Map<String, dynamic> chat) => decodeReply({
  'protocol': {'major': 1, 'minor': 0},
  'status': 'ok',
  'chat': chat,
});

/// The first chat with its send question changed by [change].
HostReply withQuestion(void Function(Map<String, dynamic> question) change) {
  final chat = chatOf('the original simulation in Indonesian');
  final question =
      (chat['turns'][0]['work']['questions'] as List).single
          as Map<String, dynamic>;
  change(question);
  return decodeChat(chat);
}

SendQuestion firstQuestion(String name) {
  final reply = decodeReply(exchange(name)['reply']) as ChatReply;
  return reply.turns.single.work!.questions.whereType<SendQuestion>().single;
}

SimulatedSend onlySend(String name) =>
    (decodeReply(exchange(name)['reply']) as ChatReply).simulatedSends.single;

void main() {
  // Use U45: check each recipient, cost and file.
  test('the question shows the account, people, words, files and cost', () {
    final reply = decodeReply(
      exchange('the original simulation in Indonesian')['reply'],
    ) as ChatReply;
    final work = reply.turns.single.work!;
    expect(work.state, 'needs_permission');
    expect(work.questions.single, isA<SendQuestion>());
    final question = work.questions.whereType<SendQuestion>().single;
    expect(question.questionId, 'qst_1');
    expect(question.send.account, 'sandy@example.invalid');
    expect(question.send.recipients, [
      'ayu@example.invalid',
      'ari@example.invalid',
    ]);
    expect(question.send.text, 'Catatan rapat\nRabu pukul 10.');
    expect(question.send.attachments.single.name, 'catatan.txt');
    expect(question.send.attachments.single.size, 5);
    expect(
      question.send.attachments.single.digest,
      'sha256:c8bb596f694568d42b0da23d8960419fc051b45997187ab6f00514f7f450f5be',
    );
    expect(question.send.cost, 0);
    expect(
      question.send.expiresAt,
      DateTime.fromMillisecondsSinceEpoch(1900000900000),
    );
    expect(question.send.mayHaveSent, isFalse);
    expect(reply.sendHeld, isFalse);
    expect(reply.simulatedSends, isEmpty);
  });

  // Use U45: change the day.
  test('revise send follows the recorded exchange', () {
    final entry = exchange('edit before approval');
    expect(
      reviseSend(
        commandId: 'edit',
        authorityGeneration: '1',
        questionId: 'qst_1',
        expectedRevision: '1',
        text: 'Catatan rapat\nKamis pukul 10.',
      ),
      entry['request'],
    );
    final reply = decodeReply(entry['reply']);
    expect(reply, isA<ControlReply>());
    expect((reply as ControlReply).state, 'needs_permission');
  });

  // Misuse: words that say nothing are not a message.
  test('revise send refuses blank words', () {
    for (final text in ['', '   ', '\n\t']) {
      expect(
        () => reviseSend(
          commandId: 'edit',
          authorityGeneration: '1',
          questionId: 'qst_1',
          expectedRevision: '1',
          text: text,
        ),
        throwsArgumentError,
      );
    }
  });

  // Use U45: approve on the second screen.
  test('the edited words come as a new question', () {
    final question = firstQuestion('fresh preview for the edited words');
    expect(question.questionId, 'qst_2');
    expect(question.send.text, 'Catatan rapat\nKamis pukul 10.');
  });

  // Fault U04: a late yes.
  test('a late yes stays refused as a conflict', () {
    final reply = decodeReply(
      exchange('the first screen still shows the old words')['reply'],
    );
    expect(reply, isA<RefusedReply>());
    expect((reply as RefusedReply).code, 'conflict');
    final yes = decodeReply(
      exchange('yes to exactly the revised words')['reply'],
    );
    expect(yes, isA<ControlReply>());
  });

  // Use U45, U38, U34 and Fault U04: what became of the send.
  test('every status of a simulated send is read with its words', () {
    final cases = {
      'simulated send accepted': SendStatus.accepted,
      'simulated send declined': SendStatus.declined,
      'simulated send canceled': SendStatus.canceled,
      'simulated send uncertain': SendStatus.uncertain,
    };
    for (final MapEntry(:key, :value) in cases.entries) {
      final sent = onlySend(key);
      expect(sent.status, value, reason: key);
      expect(sent.messageId, 'msg_1');
      expect(sent.questionId, 'qst_2');
      expect(sent.at, DateTime.fromMillisecondsSinceEpoch(1900000001000));
      expect(sent.preview!.text, 'Catatan rapat\nKamis pukul 10.');
      expect(sent.preview!.recipients, hasLength(2));
      expect(sent.preview!.cost, 0);
    }
    final reply =
        decodeReply(exchange('simulated send accepted')['reply']) as ChatReply;
    expect(reply.turns.single.work!.state, 'finished');
    expect(
      reply.turns.single.work!.questions.whereType<SendQuestion>(),
      isEmpty,
    );
  });

  // Fault U04: ask again with changed text.
  test('a new question remembers the send may already have gone out', () {
    final question = firstQuestion(
      'a new approval warns of the earlier uncertainty',
    );
    expect(question.send.mayHaveSent, isTrue);
    expect(question.send.text, 'Please check the minutes attached.');
  });

  // Fault U18: a dispatch record survived restore.
  test('a recovered record may lack its message and words', () {
    final sent = onlySend('an older backup lacks the message');
    expect(sent.status, SendStatus.uncertain);
    expect(sent.messageId, isNull);
    expect(sent.preview, isNull);
    expect(sent.questionId, 'qst_2');
  });

  // Fault U18: a gap holds all simulations.
  test('held history blocks every yes', () {
    final held = decodeReply(
      exchange('unresolved recovery history')['reply'],
    ) as ChatReply;
    expect(held.sendHeld, isTrue);
    final open = firstQuestion('the original simulation in Indonesian');
    final now = DateTime.fromMillisecondsSinceEpoch(1900000000000);
    expect(held.mayApproveSend(open, now), isFalse);
    final clear = decodeReply(
      exchange('the original simulation in Indonesian')['reply'],
    ) as ChatReply;
    expect(clear.mayApproveSend(open, now), isTrue);
  });

  // Fault U04: a yes that has run out is not a yes.
  test('a question past its expiry cannot be approved', () {
    final open = firstQuestion('the original simulation in Indonesian');
    final clear = decodeReply(
      exchange('the original simulation in Indonesian')['reply'],
    ) as ChatReply;
    expect(
      clear.mayApproveSend(
        open,
        DateTime.fromMillisecondsSinceEpoch(1900000899999),
      ),
      isTrue,
    );
    expect(
      clear.mayApproveSend(
        open,
        DateTime.fromMillisecondsSinceEpoch(1900000900000),
      ),
      isFalse,
    );
  });

  // Misuse: an address that is not invented never becomes a question.
  test('a real-looking address is never decoded', () {
    final bad = [
      'ayu@example.com',
      'ayu@example.invalid.com',
      'ayu@sub.example.invalid',
      'ayu @example.invalid',
      'ayu@example.invalid, boss@example.com',
      '<ayu@example.invalid>',
      '@example.invalid',
      'example.invalid',
      '',
    ];
    for (final address in bad) {
      expect(
        withQuestion((q) => q['recipients'] = ['ayu@example.invalid', address]),
        isA<UpdateNeededReply>(),
        reason: 'recipient $address',
      );
      expect(
        withQuestion((q) => q['account'] = address),
        isA<UpdateNeededReply>(),
        reason: 'account $address',
      );
    }
  });

  // Misuse: several invented people are fine, a repeat or a missing list is not.
  test('recipients are many, invented and not repeated', () {
    final many = withQuestion(
      (q) => q['recipients'] = [
        'a@example.invalid',
        'b@example.invalid',
        'c@example.invalid',
      ],
    );
    expect(many, isA<ChatReply>());
    expect(
      ((many as ChatReply).turns.single.work!.questions
          .whereType<SendQuestion>()
          .single
          .send
          .recipients),
      hasLength(3),
    );
    for (final recipients in [
      <Object?>[],
      ['a@example.invalid', 'A@example.invalid'],
      ['a@example.invalid', 7],
      'a@example.invalid',
      null,
    ]) {
      expect(
        withQuestion((q) => q['recipients'] = recipients),
        isA<UpdateNeededReply>(),
        reason: '$recipients',
      );
    }
    expect(
      withQuestion((q) => q.remove('recipients')),
      isA<UpdateNeededReply>(),
    );
  });

  // Misuse: any charge, or one that is not a number, is never approvable.
  test('only a cost of nothing is read', () {
    expect(withQuestion((q) => q['cost'] = 0.0), isA<ChatReply>());
    for (final cost in [1, 0.01, -1, '0', null, true, 1e-9]) {
      expect(
        withQuestion((q) => q['cost'] = cost),
        isA<UpdateNeededReply>(),
        reason: 'cost $cost',
      );
    }
    expect(withQuestion((q) => q.remove('cost')), isA<UpdateNeededReply>());
  });

  // Misuse: blank words say nothing and are not asked about.
  test('blank text is not a send', () {
    for (final text in ['', '  ', '\n \t', null, 5]) {
      expect(
        withQuestion((q) => q['text'] = text),
        isA<UpdateNeededReply>(),
        reason: '$text',
      );
    }
  });

  // Fault U04: a question missing a part is not shown in part.
  test('missing or unreadable data is never a question', () {
    for (final key in [
      'questionId',
      'account',
      'text',
      'attachments',
      'cost',
      'expiresAt',
      'mayHaveSent',
    ]) {
      expect(
        withQuestion((q) => q.remove(key)),
        isA<UpdateNeededReply>(),
        reason: 'without $key',
      );
    }
    final wrong = {
      'expiresAt': ['1900000900000', 0, -5, 1.5],
      'mayHaveSent': ['false', 0, null],
      'attachments': ['catatan.txt', null, {}],
    };
    for (final MapEntry(:key, :value) in wrong.entries) {
      for (final bad in value) {
        expect(
          withQuestion((q) => q[key] = bad),
          isA<UpdateNeededReply>(),
          reason: '$key $bad',
        );
      }
    }
  });

  // Fault U04: a file that cannot be told apart is not listed as checked.
  test('attachments need a plain name, a size and a sha256 digest', () {
    const digest =
        'sha256:c8bb596f694568d42b0da23d8960419fc051b45997187ab6f00514f7f450f5be';
    expect(
      withQuestion((q) => q['attachments'] = <Object?>[]),
      isA<ChatReply>(),
    );
    final bad = <Map<String, Object?>>[
      {'name': '', 'size': 5, 'digest': digest},
      {'name': '../catatan.txt', 'size': 5, 'digest': digest},
      {'name': 'a\\b.txt', 'size': 5, 'digest': digest},
      {'name': 'catatan.txt', 'size': -1, 'digest': digest},
      {'name': 'catatan.txt', 'size': '5', 'digest': digest},
      {'name': 'catatan.txt', 'size': 5, 'digest': 'sha256:abc'},
      {'name': 'catatan.txt', 'size': 5, 'digest': 'md5:${'0' * 32}'},
      {'name': 'catatan.txt', 'size': 5},
      {'size': 5, 'digest': digest},
    ];
    for (final file in bad) {
      expect(
        withQuestion((q) => q['attachments'] = [file]),
        isA<UpdateNeededReply>(),
        reason: '$file',
      );
    }
  });

  // Misuse: one bad question makes the whole chat unreadable, so it is never
  // half shown beside a good one.
  test('an unknown kind of question is not read as a send', () {
    expect(
      withQuestion((q) => q['kind'] = 'payment'),
      isA<UpdateNeededReply>(),
    );
    expect(withQuestion((q) => q.remove('kind')), isA<UpdateNeededReply>());
  });

  // Fault U18: an unknown or unconfirmed status is never success.
  test('statuses that are unknown or unsupported by their record fail', () {
    Map<String, dynamic> accepted() => chatOf('simulated send accepted');
    for (final status in ['sent', 'delivered', 'Accepted', '', null, 1]) {
      final chat = accepted();
      (chat['simulatedSends'] as List).single['status'] = status;
      expect(decodeChat(chat), isA<UpdateNeededReply>(), reason: '$status');
    }
    // Taken by the service says which message and which words.
    for (final key in ['messageId', 'preview']) {
      final chat = accepted();
      (chat['simulatedSends'] as List).single.remove(key);
      expect(decodeChat(chat), isA<UpdateNeededReply>(), reason: 'no $key');
    }
    // A record that did not finish is told as it is.
    final chat = chatOf('simulated send declined');
    (chat['simulatedSends'] as List).single.remove('messageId');
    final reply = decodeChat(chat) as ChatReply;
    expect(reply.simulatedSends.single.status, SendStatus.declined);
    expect(reply.simulatedSends.single.messageId, isNull);
  });

  // Misuse: a preview with a real address or a charge is not a record.
  test('a preview follows the same rules as a question', () {
    for (final change in <void Function(Map<String, dynamic>)>[
      (p) => p['recipients'] = ['ayu@example.com'],
      (p) => p['cost'] = 3,
      (p) => p['text'] = ' ',
      (p) => p.remove('mayHaveSent'),
    ]) {
      final chat = chatOf('simulated send accepted');
      change(
        (chat['simulatedSends'] as List).single['preview']
            as Map<String, dynamic>,
      );
      expect(decodeChat(chat), isA<UpdateNeededReply>());
    }
    final chat = chatOf('simulated send accepted');
    (chat['simulatedSends'] as List).single['preview'] = 'ok';
    expect(decodeChat(chat), isA<UpdateNeededReply>());
  });

  // Fault U18: held and simulated lists are read only in their own shape.
  test('malformed lists and flags are unreadable, not empty', () {
    final held = chatOf('unresolved recovery history');
    held['sendHeld'] = 'yes';
    expect(decodeChat(held), isA<UpdateNeededReply>());
    final list = chatOf('simulated send accepted');
    list['simulatedSends'] = {'status': 'accepted'};
    expect(decodeChat(list), isA<UpdateNeededReply>());
    final item = chatOf('simulated send accepted');
    item['simulatedSends'] = ['accepted'];
    expect(decodeChat(item), isA<UpdateNeededReply>());
  });

  // Misuse: the one dummy account is the only one a yes can name, however
  // invented the other one looks.
  test('only the dummy account is the account', () {
    for (final account in [
      'other@example.invalid',
      'SANDY@example.invalid',
      'sandy2@example.invalid',
      'ayu@example.invalid',
    ]) {
      expect(
        withQuestion((q) => q['account'] = account),
        isA<UpdateNeededReply>(),
        reason: account,
      );
    }
  });

  // Misuse: a list of recipients is short, and each name is plain ASCII.
  test('at most 20 recipients, each with a local part of 1 to 64', () {
    List<String> people(int n) => [
      for (var i = 0; i < n; i++) 'p$i@example.invalid',
    ];
    expect(withQuestion((q) => q['recipients'] = people(20)), isA<ChatReply>());
    expect(
      withQuestion((q) => q['recipients'] = people(21)),
      isA<UpdateNeededReply>(),
    );
    expect(
      withQuestion((q) => q['recipients'] = ['${'a' * 64}@example.invalid']),
      isA<ChatReply>(),
    );
    expect(
      withQuestion((q) => q['recipients'] = ['AYU@EXAMPLE.INVALID']),
      isA<ChatReply>(),
    );
    for (final who in [
      '${'a' * 65}@example.invalid',
      '.a@example.invalid',
      'a b@example.invalid',
      'ayü@example.invalid',
      'Ka@example.invalid',
      'a\n@example.invalid',
      'a@example.invalid\n',
    ]) {
      expect(
        withQuestion((q) => q['recipients'] = [who]),
        isA<UpdateNeededReply>(),
        reason: who.runes.toList().toString(),
      );
    }
  });

  // Misuse: files are few, and two with one name cannot be told apart.
  test('at most 10 files, none with the same name', () {
    const digest =
        'sha256:c8bb596f694568d42b0da23d8960419fc051b45997187ab6f00514f7f450f5be';
    List<Map<String, Object?>> files(Iterable<String> names) => [
      for (final name in names) {'name': name, 'size': 5, 'digest': digest},
    ];
    expect(
      withQuestion(
        (q) => q['attachments'] = files([for (var i = 0; i < 10; i++) 'f$i']),
      ),
      isA<ChatReply>(),
    );
    expect(
      withQuestion(
        (q) => q['attachments'] = files([for (var i = 0; i < 11; i++) 'f$i']),
      ),
      isA<UpdateNeededReply>(),
    );
    expect(
      withQuestion((q) => q['attachments'] = files(['a.txt', 'a.txt'])),
      isA<UpdateNeededReply>(),
    );
    // The host compares names exactly.
    expect(
      withQuestion((q) => q['attachments'] = files(['a.txt', 'A.txt'])),
      isA<ChatReply>(),
    );
    for (final name in [
      'a\u202eb.txt',
      'a\u200b.txt',
      'a\u007f',
      '\u0085',
      ' ',
    ]) {
      expect(
        withQuestion((q) => q['attachments'] = files([name])),
        isA<UpdateNeededReply>(),
        reason: name.runes.toList().toString(),
      );
    }
  });

  // Misuse: pasted text hides characters that change what is read.
  test('text with a character nobody sees is refused, new lines are not', () {
    const hidden = [
      '\u0000',
      '\u0007',
      '\r',
      '\u007f',
      '\u0085',
      '­',
      '͏',
      '؜',
      'ᅟ',
      'ᅠ',
      '឴',
      '᠋',
      '᠏',
      '\u200b',
      '‏',
      ' ',
      ' ',
      '\u202e',
      '⁠',
      '⁯',
      '⠀',
      'ㅤ',
      '︀',
      '️',
      '﻿',
      'ﾠ',
      '￰',
      '￻',
      '\u{1bca0}',
      '\u{1d173}',
      '\u{e0041}',
      '\u{e0fff}',
    ];
    for (final c in hidden) {
      final reason = c.runes.first.toRadixString(16);
      expect(sendTextProblem('a${c}b'), SendTextProblem.hidden, reason: reason);
      expect(hiddenIn('a${c}b$c'), 2, reason: reason);
      expect(
        withQuestion((q) => q['text'] = 'a${c}b'),
        isA<UpdateNeededReply>(),
        reason: reason,
      );
      expect(
        () => reviseSend(
          commandId: 'edit',
          authorityGeneration: '1',
          questionId: 'qst_1',
          expectedRevision: '1',
          text: 'a${c}b',
        ),
        throwsArgumentError,
        reason: reason,
      );
    }
    // Blanks of other widths, and signs next to the ranges, are text.
    for (final c in [
      '\n',
      '\t',
      ' ',
      ' ',
      ' ',
      '　',
      '®',
      '᠊',
      '᠐',
      '‧',
      '⁰',
      '︐',
      '￼',
      '\u{1bca4}',
      '\u{e1000}',
    ]) {
      expect(
        sendTextProblem('a${c}b'),
        isNull,
        reason: c.runes.first.toString(),
      );
    }
    expect(
      withQuestion((q) => q['text'] = 'Rapat\n\tRabu pukul 10.'),
      isA<ChatReply>(),
    );
  });

  // Misuse: the host counts code points, and never cuts a text that is long.
  test('8000 characters is the most, counted as the host counts', () {
    expect(sendTextProblem('a' * 8000), isNull);
    expect(sendTextProblem('a' * 8001), SendTextProblem.tooLong);
    // One emoji is two UTF-16 units and one character.
    expect(sendTextProblem('\u{1f600}' * 8000), isNull);
    expect(sendTextProblem('\u{1f600}' * 8001), SendTextProblem.tooLong);
    // A mark on a letter is a character of its own.
    expect(sendTextProblem('á' * 4000), isNull);
    expect(sendTextProblem('á' * 4001), SendTextProblem.tooLong);
    expect(withQuestion((q) => q['text'] = 'a' * 8000), isA<ChatReply>());
    expect(
      withQuestion((q) => q['text'] = 'a' * 8001),
      isA<UpdateNeededReply>(),
    );
    expect(
      reviseSend(
        commandId: 'edit',
        authorityGeneration: '1',
        questionId: 'qst_1',
        expectedRevision: '1',
        text: 'a' * 8000,
      )['text'],
      hasLength(8000),
    );
    expect(
      () => reviseSend(
        commandId: 'edit',
        authorityGeneration: '1',
        questionId: 'qst_1',
        expectedRevision: '1',
        text: 'a' * 8001,
      ),
      throwsArgumentError,
    );
  });

  // Fault U04: half of a surrogate pair cannot be written as UTF-8.
  test('a half of a surrogate pair is no text', () {
    for (final text in [
      'a\ud83d',
      '\ude00a',
      '\ud83d\ud83d',
      'a\ude00\ud83d',
    ]) {
      expect(
        sendTextProblem(text),
        SendTextProblem.hidden,
        reason: text.codeUnits.toString(),
      );
      expect(
        withQuestion((q) => q['text'] = text),
        isA<UpdateNeededReply>(),
        reason: text.codeUnits.toString(),
      );
    }
    expect(sendTextProblem('😀'), isNull);
  });

  // Misuse: a blank message is none, however it is written, also on revision.
  test('blank words stay blank for every kind of blank', () {
    for (final text in ['', ' ', '\n\t', ' ', '　 ']) {
      expect(sendTextProblem(text), SendTextProblem.blank, reason: text);
      expect(
        () => reviseSend(
          commandId: 'edit',
          authorityGeneration: '1',
          questionId: 'qst_1',
          expectedRevision: '1',
          text: text,
        ),
        throwsArgumentError,
      );
    }
  });

  // Use U45: a preview in a record is held to the same rules as a question.
  test('a preview that the host would refuse is not a record', () {
    for (final change in <void Function(Map<String, dynamic>)>[
      (p) => p['account'] = 'other@example.invalid',
      (p) => p['text'] = 'a\u200bb',
      (p) => p['text'] = 'a' * 8001,
      (p) => p['recipients'] = [
        for (var i = 0; i < 21; i++) 'p$i@example.invalid',
      ],
    ]) {
      final chat = chatOf('simulated send accepted');
      change(
        (chat['simulatedSends'] as List).single['preview']
            as Map<String, dynamic>,
      );
      expect(decodeChat(chat), isA<UpdateNeededReply>());
    }
  });

  // Use U45: a program that does not send anything keeps working.
  test('a chat without sends reads as before', () {
    final reply = decodeChat({
      'revision': 'rev_1',
      'brain': {'state': 'ready'},
      'turns': <Object?>[],
    });
    expect(reply, isA<ChatReply>());
    expect((reply as ChatReply).simulatedSends, isEmpty);
    expect(reply.sendHeld, isFalse);
  });

  // Fault U04: a work that needs a yes with nothing to say yes to stands still.
  test('needs permission with no question is still unreadable', () {
    final chat = chatOf('the original simulation in Indonesian');
    chat['turns'][0]['work']['questions'] = <Object?>[];
    expect(decodeChat(chat), isA<UpdateNeededReply>());
  });
}
