import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

/// The protocol major this client can read.
const protocolMajor = 1;

/// The authority of a program on this computer. A restore (T09) changes it.
const localAuthority = '1';

const workStates = {
  'pending',
  'pending_inputs',
  'running',
  'waiting',
  'needs_permission',
  'changed',
  'paused',
  'interrupted',
  'needs_review',
  'finished',
  'stopped',
};

enum WorkControl { pause, resume, stop }

Map<String, Object?> controlWork({
  required String commandId,
  required String authorityGeneration,
  required String workId,
  required String expectedRevision,
  required WorkControl control,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ControlWork',
  'commandId': commandId,
  'authorityGeneration': authorityGeneration,
  'workId': workId,
  'expectedRevision': expectedRevision,
  'control': control.name,
};

class ControlReply extends HostReply {
  const ControlReply(
    this.commandId,
    this.workId,
    this.state,
    this.resultId,
    this.resultVersion,
  );
  final String commandId, workId, state;
  final String? resultId, resultVersion;
  @override
  bool get operationEnabled => true;
}

Map<String, Object?> putInput({
  required String authorityGeneration,
  required String itemId,
  required String version,
  required String name,
  required int size,
  required String digest,
  required int offset,
  required String data,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'PutInput',
  'authorityGeneration': authorityGeneration,
  'itemId': itemId,
  'version': version,
  'name': name,
  'size': size,
  'digest': digest,
  'offset': offset,
  'data': data,
};

/// How much of an attached file the host holds.
class InputReply extends HostReply {
  const InputReply(this.itemId, this.version, this.received, this.available);
  final String itemId, version;
  final int received;
  final bool available;
  @override
  bool get operationEnabled => true;
}

const _refusals = {
  'invalid_request',
  'unsupported_operation',
  'upgrade_required',
  'unavailable',
  'conflict',
  'expired',
  'storage_unavailable',
};

/// A decoded host reply. Anything this client cannot read with certainty is
/// [UpdateNeededReply], never success.
sealed class HostReply {
  const HostReply();
  bool get operationEnabled => false;
}

enum SandyReplyCode {
  needsFile,
  cannotDoYet,
  oneFileOnly,
  fileUnclear,
  whichFile,
  listStopped,

  /// A file came without a word; the app offers the sentence for it.
  whatToDo,

  /// Every price the request asks for is already so.
  already,

  /// The list asked for is already made.
  alreadyMade,

  /// The list is asked for while a question about it waits.
  stillAsking,

  /// A newer answer: Sandy did answer, but this app cannot word it.
  other,
}

/// Sandy's answer to a message it cannot work on. The app writes the sentence.
class SandyReply {
  const SandyReply(
    this.messageId,
    this.code,
    this.scripted, {
    this.name,
    this.reason,
    this.stated,
    this.sum,
    this.item,
    this.amount,
    this.can = const [],
    this.choices = const [],
  });
  final String messageId;
  final SandyReplyCode code;

  /// Whether fixed rules gave the answer, not a model.
  final bool scripted;
  final String? name, reason;

  /// The file's own total and the sum of its rows, when they differ.
  final String? stated, sum;

  /// The name in the file that Sandy cannot print.
  final String? item;

  /// The price that is already so.
  final String? amount;
  final List<String> can;

  /// The files the person may have meant, the newest first.
  final List<FileChoice> choices;
}

/// A finished file to pick from.
class FileChoice {
  const FileChoice(this.resultId, this.version, this.title, this.name);
  final String resultId, version, title, name;
}

/// The program holds the request under [messageId].
class SentReply extends HostReply {
  const SentReply(this.commandId, this.messageId);
  final String commandId, messageId;
  @override
  bool get operationEnabled => true;
}

/// Asks what became of a command whose reply was lost.
Map<String, Object?> getReceipt(String commandId) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'GetReceipt',
  'commandId': commandId,
};

/// A request as the program holds it.
class SentMessage {
  const SentMessage(this.messageId, this.parts);
  final String messageId;
  final List<Object?> parts;
}

/// What a person may do with a file now. The host decides.
enum CardState { checked, incomplete, outdated, changedOutside }

enum CheckOutcome { pass, fail, missing, stated }

/// One value that differs from the version before.
class ResultChange {
  const ResultChange(
    this.name,
    this.before,
    this.after,
    this.at, [
    this.page = 1,
  ]);
  final String name, before, after;

  /// The page the new value stands on, counted from one.
  final int page;

  /// Left, top, right and bottom of the new value, as shares of that page.
  final List<double>? at;
}

class ResultCheck {
  const ResultCheck(
    this.name,
    this.outcome, {
    this.item = '',
    this.expected = '',
    this.found = '',
  });
  final String name;
  final CheckOutcome outcome;
  final String item, expected, found;
}

/// A finished file. A result the host cannot describe has only its id, its
/// version and its state.
class ResultCard {
  const ResultCard({
    required this.id,
    required this.version,
    required this.state,
    this.workId = '',
    this.messageId = '',
    this.current = false,
    this.language = '',
    this.title = '',
    this.items = 0,
    this.total,
    this.sourceName = '',
    this.othersMatch = false,
    this.changes = const [],
    this.checks = const [],
    this.olderVersions = const [],
    this.pageWidth,
    this.pageHeight,
    this.pages = 1,
    this.cut,
    this.size = 0,
    this.scripted = false,
  });
  final String id, version, workId, messageId, language, title, sourceName;
  final CardState state;
  final bool current, othersMatch, scripted;
  final int items, size;

  /// The sum printed under the rows, for a list that has one.
  final String? total;
  final List<ResultChange> changes;
  final List<ResultCheck> checks;
  final List<String> olderVersions;
  final double? pageWidth, pageHeight;
  final int pages;

  /// The part of the pictured page a card shows, as shares of its height, cut
  /// between lines, and how many items come after it.
  final ({double top, double bottom, int more})? cut;

  /// The page whose picture the card shows: the first with a change.
  int get shownPage => changes.firstOrNull?.page ?? 1;
}

class ResultReply extends HostReply {
  const ResultReply(this.card);
  final ResultCard card;
  @override
  bool get operationEnabled => true;
}

/// A part of a file or of a page picture.
class ArtifactReply extends HostReply {
  const ArtifactReply(this.bytes);
  final Uint8List bytes;
  @override
  bool get operationEnabled => true;
}

Map<String, Object?> openResult({
  required String resultId,
  required String version,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'OpenResult',
  'resultId': resultId,
  'version': version,
};

/// Asks for part of the file, or with [page] for part of that page's picture.
Map<String, Object?> readArtifact({
  required String resultId,
  required String version,
  required int offset,
  required int length,
  int? page,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ReadArtifact',
  'resultId': resultId,
  'version': version,
  'offset': offset,
  'length': length,
  'page': ?page,
};

/// A ready answer. Tapping it sends [text].
class QuestionChoice {
  const QuestionChoice(
    this.choiceId,
    this.name,
    this.row,
    this.amount,
    this.text,
  );
  final String choiceId, name, amount, text;

  /// The place in the file, counted from 1.
  final int? row;
}

/// What Sandy needs to know before a piece of work goes on. The app writes the
/// sentence from [code] and [named].
class SandyQuestion {
  const SandyQuestion(
    this.questionId,
    this.workId,
    this.messageId,
    this.code,
    this.named,
    this.choices,
  );
  final String questionId, workId, messageId, code, named;
  final List<QuestionChoice> choices;
}

class WorkItem {
  const WorkItem(
    this.workId,
    this.messageId,
    this.state,
    this.revision, {
    this.scopeRef,
    this.reason,
  });
  final String workId, messageId, state, revision;
  final String? scopeRef, reason;
}

/// Answers a question with one of its ready choices.
Map<String, Object?> answerQuestion({
  required String commandId,
  required String authorityGeneration,
  required WorkItem work,
  required QuestionChoice choice,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ReviseDirection',
  'commandId': commandId,
  'authorityGeneration': authorityGeneration,
  'directionRef': work.workId,
  'expectedRevision': work.revision,
  'scopeRef':
      work.scopeRef ??
      (throw ArgumentError.value(work.workId, 'work', 'cannot be changed')),
  'change': {'kind': 'text_choice', 'text': choice.text},
};

class OverviewReply extends HostReply {
  const OverviewReply(
    this.viewRef,
    this.revision, {
    this.messages = const [],
    this.replies = const [],
    this.results = const [],
    this.questions = const [],
    this.work = const [],
  });
  final String viewRef;
  final String revision;

  /// In the order the program took them.
  final List<SentMessage> messages;
  final List<SandyReply> replies;
  final List<ResultCard> results;
  final List<SandyQuestion> questions;
  final List<WorkItem> work;
  @override
  bool get operationEnabled => true;
}

class RefusedReply extends HostReply {
  const RefusedReply(this.code);
  final String code;
}

class UpdateNeededReply extends HostReply {
  const UpdateNeededReply();
}

/// The program that does the work could not be started or reached.
class UnreachableReply extends HostReply {
  const UnreachableReply();
}

/// Decodes a protocol 1.0 reply. Unknown informational fields are ignored.
HostReply decodeReply(Object? json) {
  const update = UpdateNeededReply();
  if (json case {'protocol': {'major': protocolMajor}}) {
    if (json case {
      'status': 'ok',
      'receipt': {
        'commandId': final String commandId,
        'message': {'messageId': final String messageId},
      },
    }) {
      return SentReply(commandId, messageId);
    }
    if (json case {
      'status': 'ok',
      'receipt': {
        'commandId': final String commandId,
        'work': final List<Object?> work,
      },
    }) {
      if (work.length == 1) {
        if (work.single case {
          'workId': final String workId,
          'state': final String state,
        }) {
          if (!workStates.contains(state)) return update;
          final item = work.single as Map;
          if (!item.containsKey('result')) {
            return ControlReply(commandId, workId, state, null, null);
          }
          if (item['result'] case {
            'resultId': final String id,
            'version': final String version,
          }) {
            return ControlReply(commandId, workId, state, id, version);
          }
          return update;
        }
      }
    }
    if (json
        case {
          'status': 'ok',
          'input': {
            'itemId': final String itemId,
            'version': final String version,
            'received': final int received,
            'state': final String state,
          },
        }
        when received >= 0 && (state == 'pending' || state == 'available')) {
      return InputReply(itemId, version, received, state == 'available');
    }
    if (json case {'status': 'ok', 'result': final Object? result}) {
      return _readable(() => ResultReply(_card(result)));
    }
    if (json case {'status': 'ok', 'data': final String data}) {
      return _readable(() => ArtifactReply(base64.decode(data)));
    }
    if (json case {
      'status': 'ok',
      'view':
          {
            'viewRef': final String viewRef,
            'revision': final String revision,
            'results': final List<Object?> results,
            'questions': final List<Object?> questions,
            'work': final List<Object?> work,
          } &&
          final Map<Object?, Object?> view,
    }) {
      final replies = _replies(view['replies']);
      if (replies == null) return update;
      return _readable(
        () => OverviewReply(
          viewRef,
          revision,
          // The program leaves the list out when it is empty.
          messages: [
            for (final message
                in _as<List<Object?>?>(view['messages']) ?? const [])
              _message(message),
          ],
          replies: replies,
          results: [for (final result in results) _card(result)],
          // A shared decision has its own shape, which this app does not show.
          questions: [
            for (final question in questions)
              if (!_as<Map<Object?, Object?>>(question)
                  .containsKey('decisionId'))
                _question(question),
          ],
          work: [for (final item in work) _workItem(item)],
        ),
      );
    }
    if (json case {'status': 'refused', 'code': final String code}
        when _refusals.contains(code)) {
      return RefusedReply(code);
    }
  }
  return update;
}

const _replyCodes = {
  'needs_file': SandyReplyCode.needsFile,
  'cannot_do_yet': SandyReplyCode.cannotDoYet,
  'one_file_only': SandyReplyCode.oneFileOnly,
  'file_unclear': SandyReplyCode.fileUnclear,
  'which_file': SandyReplyCode.whichFile,
  'list_stopped': SandyReplyCode.listStopped,
  'what_to_do': SandyReplyCode.whatToDo,
  'already': SandyReplyCode.already,
  'already_made': SandyReplyCode.alreadyMade,
  'still_asking': SandyReplyCode.stillAsking,
};

/// The host leaves the list out when it is empty. Null when one is unreadable.
List<SandyReply>? _replies(Object? json) {
  if (json == null) return const [];
  if (json is! List) return null;
  final replies = <SandyReply>[];
  for (final item in json) {
    if (item case {
      'messageId': final String messageId,
      'code': final String code,
      'scripted': final bool scripted,
    }) {
      final name = item['name'], reason = item['reason'];
      final stated = item['stated'], sum = item['sum'];
      final amount = item['amount'], unprintable = item['item'];
      final can = item['can'], choices = _fileChoices(item['choices']);
      if (choices == null) return null;
      replies.add(
        SandyReply(
          messageId,
          _replyCodes[code] ?? SandyReplyCode.other,
          scripted,
          name: name is String ? name : null,
          reason: reason is String ? reason : null,
          stated: stated is String ? stated : null,
          sum: sum is String ? sum : null,
          item: unprintable is String ? unprintable : null,
          amount: amount is String ? amount : null,
          can: can is List ? can.whereType<String>().toList() : const [],
          choices: choices,
        ),
      );
    } else {
      return null;
    }
  }
  return replies;
}

/// Null when one is unreadable.
List<FileChoice>? _fileChoices(Object? json) {
  if (json == null) return const [];
  if (json is! List) return null;
  final choices = <FileChoice>[];
  for (final item in json) {
    if (item case {
      'resultId': final String resultId,
      'version': final String version,
      'title': final String title,
      'name': final String name,
    }) {
      choices.add(FileChoice(resultId, version, title, name));
    } else {
      return null;
    }
  }
  return choices;
}

SentMessage _message(Object? json) {
  final message = _as<Map<Object?, Object?>>(json);
  return SentMessage(
    _as<String>(message['messageId']),
    _as<List<Object?>>(message['parts']),
  );
}

SandyQuestion _question(Object? json) {
  final question = _as<Map<Object?, Object?>>(json);
  // A question from an older host has no detail, only its code as the body.
  final detail = _as<Map<Object?, Object?>?>(question['detail']);
  return SandyQuestion(
    _as<String>(question['questionId']),
    _as<String>(question['workId']),
    _as<String>(question['messageId']),
    _as<String>(detail?['code'] ?? question['body']),
    _as<String?>(detail?['named']) ?? '',
    [
      for (final choice in _as<List<Object?>?>(detail?['choices']) ?? const [])
        _questionChoice(choice),
    ],
  );
}

QuestionChoice _questionChoice(Object? json) {
  final choice = _as<Map<Object?, Object?>>(json);
  final change = _as<Map<Object?, Object?>>(choice['change']);
  if (change['kind'] != 'text_choice') {
    throw const FormatException('not a sentence');
  }
  return QuestionChoice(
    _as<String>(choice['choiceId']),
    _as<String>(choice['name']),
    _as<int?>(choice['row']),
    _as<String>(choice['amount']),
    _as<String>(change['text']),
  );
}

WorkItem _workItem(Object? json) {
  final item = _as<Map<Object?, Object?>>(json);
  final state = _as<String>(item['state']);
  if (!workStates.contains(state)) {
    throw const FormatException('unknown state');
  }
  return WorkItem(
    _as<String>(item['workId']),
    _as<String>(item['messageId']),
    state,
    _as<String>(item['revision']),
    scopeRef: _as<String?>(item['scopeRef']),
    reason: _as<String?>(item['reason']),
  );
}

const _cardStates = {
  'checked': CardState.checked,
  'incomplete': CardState.incomplete,
  'outdated': CardState.outdated,
  'changed_outside': CardState.changedOutside,
};

HostReply _readable(HostReply Function() decode) {
  try {
    return decode();
  } on FormatException {
    return const UpdateNeededReply();
  }
}

T _as<T>(Object? value) =>
    value is T ? value : throw const FormatException('unreadable field');

ResultCard _card(Object? json) {
  final card = _as<Map<Object?, Object?>>(json);
  final id = _as<String>(card['resultId']);
  final version = _as<String>(card['version']);
  final state = _as<CardState>(_cardStates[card['state']]);
  if (card['status'] == 'unavailable' && !card.containsKey('outcomeId')) {
    return ResultCard(id: id, version: version, state: state);
  }
  final source = _as<Map<Object?, Object?>>(card['source']);
  final page = _as<Map<Object?, Object?>?>(card['page']);
  final cut = _as<Map<Object?, Object?>?>(card['cut']);
  return ResultCard(
    id: id,
    version: version,
    state: state,
    workId: _as<String>(card['outcomeId']),
    messageId: _as<String>(card['messageId']),
    current: _as<bool>(card['current']),
    language: _as<String>(card['language']),
    title: _as<String?>(card['title']) ?? '',
    items: _as<int?>(card['items']) ?? 0,
    total: _as<String?>(card['total']),
    sourceName: _as<String?>(source['name']) ?? '',
    othersMatch: _as<bool?>(source['othersMatch']) ?? false,
    changes: [
      for (final change in _as<List<Object?>?>(card['changes']) ?? const [])
        _change(change),
    ],
    checks: [
      for (final check in _as<List<Object?>>(card['checks'])) _check(check),
    ],
    olderVersions: [
      for (final older in _as<List<Object?>>(card['olderVersions']))
        _as<String>(older),
    ],
    pageWidth: _as<num?>(page?['width'])?.toDouble(),
    pageHeight: _as<num?>(page?['height'])?.toDouble(),
    pages: _as<int?>(card['pages']) ?? 1,
    cut: cut == null
        ? null
        : (
            top: _as<num>(cut['top']).toDouble(),
            bottom: _as<num>(cut['bottom']).toDouble(),
            more: _as<int>(cut['more']),
          ),
    size: _as<int>(_as<Map<Object?, Object?>>(card['artifact'])['size']),
    scripted: _as<bool?>(card['scripted']) ?? false,
  );
}

ResultChange _change(Object? json) {
  final change = _as<Map<Object?, Object?>>(json);
  final at = _as<List<Object?>?>(change['at'])?.map((value) {
    final share = _as<num>(value).toDouble();
    return share >= 0 && share <= 1
        ? share
        : throw const FormatException('outside the page');
  }).toList();
  if (at != null && at.length != 4) {
    throw const FormatException('not a rectangle');
  }
  return ResultChange(
    _as<String>(change['name']),
    _as<String>(change['before']),
    _as<String>(change['after']),
    at,
    _as<int?>(change['page']) ?? 1,
  );
}

ResultCheck _check(Object? json) {
  final check = _as<Map<Object?, Object?>>(json);
  final evidence = _as<Map<Object?, Object?>>(check['evidence']);
  return ResultCheck(
    _as<String>(check['name']),
    _as<CheckOutcome>(CheckOutcome.values.asNameMap()[check['outcome']]),
    item: _as<String?>(evidence['item']) ?? '',
    expected: _as<String?>(evidence['expected']) ?? '',
    found: _as<String>(evidence['found']),
  );
}

/// Asks for everything General shows.
const getGeneral = {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'GetOverview',
  'viewRef': 'general',
};

/// The host as the client sees it.
abstract interface class HostClient {
  Future<HostReply> exchange(Map<String, Object?> request);
  Stream<HostReply> get updates;
}

/// Answers from recorded exchanges, for tests.
class FixtureHostClient implements HostClient {
  FixtureHostClient(this.exchanges);
  final List<Object?> exchanges;
  final _updates = StreamController<HostReply>.broadcast();

  @override
  Stream<HostReply> get updates => _updates.stream;

  void push(Object? reply) => _updates.add(decodeReply(reply));

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    for (final exchange in exchanges) {
      if (exchange
          case {'request': final Object? recorded, 'reply': final Object? reply}
          when _same(recorded, request)) {
        return decodeReply(reply);
      }
    }
    throw StateError('No recorded exchange for this request');
  }

  static bool _same(Object? a, Object? b) => switch ((a, b)) {
    (final Map<Object?, Object?> a, final Map<Object?, Object?> b) =>
      a.length == b.length &&
          a.keys.every((k) => b.containsKey(k) && _same(a[k], b[k])),
    (final List<Object?> a, final List<Object?> b) =>
      a.length == b.length &&
          List.generate(a.length, (i) => _same(a[i], b[i])).every((x) => x),
    _ => a == b,
  };
}
