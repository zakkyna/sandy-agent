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
  'interrupted',
  'paused',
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
  const ControlReply(this.commandId, this.workId, this.state);
  final String commandId, workId, state;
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

/// A part of a file or of the picture of its first page.
class ArtifactReply extends HostReply {
  const ArtifactReply(this.bytes);
  final Uint8List bytes;
  @override
  bool get operationEnabled => true;
}

/// Asks for part of a file Sandy made, or with [page] for part of that page's
/// picture.
Map<String, Object?> readFile({
  required String fileId,
  required int offset,
  required int length,
  int? page,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ReadFile',
  'fileId': fileId,
  'page': ?page,
  'offset': offset,
  'length': length,
};

/// The connection to the brain.
enum BrainStatus { missing, signingIn, ready, signedOut }

/// Why the last sign-in came to nothing.
enum SignInProblem {
  declined,
  notAllowed,
  timedOut,
  offline,
  failed,
  signOutUnconfirmed,
  keyRemains,
  charged,
}

/// Whose brain it is. `test` is a program on this computer that stands in.
enum BrainMaker { chatgpt, openrouter, test }

/// What the program says of one way to connect, before anything is sent. What
/// it does not say is not promised.
class WayFacts {
  const WayFacts({
    this.readers = const [],
    this.notKept = false,
    this.notLearned = false,
    this.jobsADay,
    this.keptDays,
    this.seesNoPictures = false,
  });

  /// The companies that read what is sent.
  final List<String> readers;
  final bool notKept, notLearned;

  /// About how many small jobs fit in a day.
  final int? jobsADay;

  /// The most days what is sent is kept, when that is known.
  final int? keptDays;

  /// None of them sees pictures themselves.
  final bool seesNoPictures;
}

class Brain {
  const Brain(
    this.status, {
    this.address,
    this.maker = BrainMaker.chatgpt,
    this.freeLeft,
    this.problem,
    this.ways = const {},
  });
  final Map<BrainMaker, WayFacts> ways;
  final BrainStatus status;

  /// Where the person signs in, while they do.
  final String? address;

  /// Connected, or to be signed in again.
  final BrainMaker maker;

  /// The free requests left today, when the maker counts them.
  final int? freeLeft;
  final SignInProblem? problem;

  bool get test => maker == BrainMaker.test;
  bool get free => maker == BrainMaker.openrouter;
}

enum BrainControl { signIn, cancel, signOut }

Map<String, Object?> controlBrain(
  BrainControl control, {
  required String authorityGeneration,

  /// Which way to sign in. Named with [BrainControl.signIn] and nothing else.
  BrainMaker with_ = BrainMaker.chatgpt,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'ControlBrain',
  if (control == BrainControl.signIn) 'with': with_.name,
  'authorityGeneration': authorityGeneration,
  'control': switch (control) {
    BrainControl.signIn => 'sign_in',
    BrainControl.cancel => 'cancel',
    BrainControl.signOut => 'sign_out',
  },
};

class BrainReply extends HostReply {
  const BrainReply(this.brain);
  final Brain brain;
  @override
  bool get operationEnabled => true;
}

/// What Sandy does now, or did. The kinds that have a tool.
enum ToolKind { read, write, run }

class Doing {
  const Doing(this.kind, [this.file, this.count]);
  final ToolKind kind;
  final String? file;

  /// How many files it is about, when more than one.
  final int? count;
}

/// Why a job stands still.
enum Trouble {
  needsBrain,
  signedOut,
  limit,
  minuteLimit,
  busy,
  noModel,
  noCredit,
  blocked,
  charged,
  offline,
  tooLong,
  broken,
}

class WorkItem {
  const WorkItem(
    this.workId,
    this.state,
    this.revision, {
    this.doing,
    this.trouble,
    this.until,
  });
  final String workId, state, revision;
  final Doing? doing;
  final Trouble? trouble;

  /// When a limit ends, if the maker says.
  final DateTime? until;
}

/// A file Sandy made. Every version has its own id.
class MadeFile {
  const MadeFile(
    this.fileId,
    this.name,
    this.mediaType, {
    this.version = 1,
    this.size = 0,
    this.pages,
    this.folder = '',
    this.changed,
  });
  final String fileId, name, mediaType;

  /// The folder the brain sorted it into, with "/" between levels. Empty when
  /// it lies in none.
  final String folder;
  final int version, size;

  /// There only when the program can picture the first page.
  final int? pages;

  /// What the program found changed against the file it was made from. Null
  /// when nothing was compared or nothing differs.
  final Changed? changed;
}

/// Counts are of all lines. [lines] holds the first of them: a line that is
/// only new has no line before, one that is only gone no line after.
class Changed {
  const Changed(
    this.against,
    this.changed,
    this.added,
    this.gone,
    this.lines, {
    this.given = false,
  });

  /// [against] is a file the person gave, not one Sandy made before.
  final bool given;

  /// The name the person knows the other file by.
  final String against;
  final int changed, added, gone;
  final List<(String?, String?)> lines;
}

/// How often a kind of tool ran and the files it read or made.
class Did {
  const Did(this.kind, this.times, this.files, {this.unread = const []});
  final ToolKind kind;
  final int times;
  final List<String> files;

  /// Of the files it was to read, those it could not open.
  final List<String> unread;
}

class Answer {
  const Answer(
    this.text,
    this.files,
    this.did, {
    this.leftOut = const [],
    this.wordsMissing = false,
  });
  final String text;
  final List<MadeFile> files;
  final List<Did> did;

  /// The made files that could not be handed over.
  final List<String> leftOut;

  /// The files are here and the closing words never came.
  final bool wordsMissing;
}

/// One message and what came of it.
class ChatEntry {
  const ChatEntry(this.messageId, this.parts, {this.work, this.reply});
  final String messageId;
  final List<Object?> parts;
  final WorkItem? work;

  final Answer? reply;
}

/// The chat as the program holds it, oldest message first.
class ChatReply extends HostReply {
  const ChatReply(
    this.revision, {
    this.brain = const Brain(BrainStatus.ready),
    this.turns = const [],
  });
  final String revision;
  final Brain brain;
  final List<ChatEntry> turns;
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
          return ControlReply(commandId, workId, state);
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
    if (json case {'status': 'ok', 'data': final String data}) {
      return _readable(() => ArtifactReply(base64.decode(data)));
    }
    if (json case {'status': 'ok', 'brain': final Object? brain}) {
      return _readable(() => BrainReply(_brain(brain)));
    }
    if (json case {
      'status': 'ok',
      'chat': {
        'revision': final String revision,
        'brain': final Object? brain,
        'turns': final List<Object?> turns,
      },
    }) {
      return _readable(
        () => ChatReply(
          revision,
          brain: _brain(brain),
          turns: [for (final turn in turns) _entry(turn)],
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

HostReply _readable(HostReply Function() decode) {
  try {
    return decode();
  } on FormatException {
    return const UpdateNeededReply();
  }
}

T _as<T>(Object? value) =>
    value is T ? value : throw const FormatException('unreadable field');

const _trouble = {
  'needs_brain': Trouble.needsBrain,
  'signed_out': Trouble.signedOut,
  'limit': Trouble.limit,
  'minute_limit': Trouble.minuteLimit,
  'busy': Trouble.busy,
  'no_model': Trouble.noModel,
  'no_credit': Trouble.noCredit,
  'blocked': Trouble.blocked,
  'charged': Trouble.charged,
  'offline': Trouble.offline,
  'too_long': Trouble.tooLong,
  'broken': Trouble.broken,
};

const _problems = {
  'declined': SignInProblem.declined,
  'not_allowed': SignInProblem.notAllowed,
  'timed_out': SignInProblem.timedOut,
  'offline': SignInProblem.offline,
  'failed': SignInProblem.failed,
  'sign_out_unconfirmed': SignInProblem.signOutUnconfirmed,
  'key_remains': SignInProblem.keyRemains,
  'charged': SignInProblem.charged,
};

Brain _brain(Object? json) {
  final brain = _as<Map<Object?, Object?>>(json);
  final status = switch (brain['state']) {
    'missing' => BrainStatus.missing,
    'signing_in' => BrainStatus.signingIn,
    'ready' => BrainStatus.ready,
    'signed_out' => BrainStatus.signedOut,
    _ => throw const FormatException('unknown state'),
  };
  final free = _as<Map<Object?, Object?>?>(brain['free']);
  return Brain(
    status,
    address: status == BrainStatus.signingIn
        ? _as<String>(brain['address'])
        : null,
    // A maker this app does not know is worded as ChatGPT was before.
    maker: BrainMaker.values.asNameMap()[brain['with']] ?? BrainMaker.chatgpt,
    freeLeft: free == null ? null : _as<int>(free['left']),
    // A reason this app does not know is still a sign-in that failed.
    problem: brain['problem'] == null
        ? null
        : _problems[brain['problem']] ?? SignInProblem.failed,
    ways: {
      for (final MapEntry(:key, :value)
          in (_as<Map<Object?, Object?>?>(brain['ways']) ?? const {}).entries)
        ?BrainMaker.values.asNameMap()[key]: _way(
          _as<Map<Object?, Object?>>(value),
        ),
    },
  );
}

WayFacts _way(Map<Object?, Object?> way) => WayFacts(
  readers: [
    for (final name in _as<List<Object?>?>(way['readers']) ?? const [])
      _as<String>(name),
  ],
  // Only a plain no is a promise.
  notKept: way['kept'] == 'no',
  notLearned: way['learned'] == 'no',
  jobsADay: _as<int?>(way['jobsADay']),
  keptDays: _as<int?>(way['keptDays']),
  // Said only where the program says it.
  seesNoPictures: way['seesPictures'] == false,
);

ToolKind _kind(Object? name) =>
    _as<ToolKind>(ToolKind.values.asNameMap()[name]);

ChatEntry _entry(Object? json) {
  final turn = _as<Map<Object?, Object?>>(json);
  final work = _as<Map<Object?, Object?>?>(turn['work']);
  final reply = _as<Map<Object?, Object?>?>(turn['reply']);
  return ChatEntry(
    _as<String>(turn['messageId']),
    _as<List<Object?>>(turn['parts']),
    work: work == null ? null : _workItem(work),
    reply: reply == null ? null : _answer(reply),
  );
}

WorkItem _workItem(Map<Object?, Object?> item) {
  final state = _as<String>(item['state']);
  if (!workStates.contains(state)) {
    throw const FormatException('unknown state');
  }
  final doing = _as<Map<Object?, Object?>?>(item['doing']);
  final trouble = _as<Map<Object?, Object?>?>(item['trouble']);
  final until = _as<int?>(trouble?['until']);
  return WorkItem(
    _as<String>(item['workId']),
    state,
    _as<String>(item['revision']),
    doing: doing == null
        ? null
        : Doing(
            _kind(doing['kind']),
            _as<String?>(doing['file']),
            _as<int?>(doing['count']),
          ),
    trouble: trouble == null ? null : _as<Trouble>(_trouble[trouble['code']]),
    until: until == null ? null : DateTime.fromMillisecondsSinceEpoch(until),
  );
}

Answer _answer(Map<Object?, Object?> reply) => Answer(
  _as<String>(reply['text']),
  [
    for (final file in _as<List<Object?>>(reply['files']))
      _file(_as<Map<Object?, Object?>>(file)),
  ],
  [
    for (final entry in _as<List<Object?>>(reply['did']))
      _did(_as<Map<Object?, Object?>>(entry)),
  ],
  leftOut: [
    for (final name in _as<List<Object?>?>(reply['leftOut']) ?? const [])
      _as<String>(name),
  ],
  wordsMissing: _as<bool?>(reply['wordsMissing']) ?? false,
);

MadeFile _file(Map<Object?, Object?> file) => MadeFile(
  _as<String>(file['fileId']),
  _as<String>(file['name']),
  _as<String>(file['mediaType']),
  version: _as<int>(file['version']),
  size: _as<int>(file['size']),
  pages: _as<int?>(file['pages']),
  folder: _as<String?>(file['folder']) ?? '',
  changed: _changed(_as<Map<Object?, Object?>?>(file['changed'])),
);

Changed? _changed(Map<Object?, Object?>? changed) => changed == null
    ? null
    : Changed(
        _as<String>(changed['against']),
        _as<int>(changed['changed']),
        _as<int>(changed['added']),
        _as<int>(changed['gone']),
        [
          for (final line in _as<List<Object?>>(changed['lines']))
            (
              _as<String?>(_as<Map<Object?, Object?>>(line)['before']),
              _as<String?>(_as<Map<Object?, Object?>>(line)['after']),
            ),
        ],
        given: _as<bool?>(changed['given']) ?? false,
      );

Did _did(Map<Object?, Object?> did) => Did(
  _kind(did['kind']),
  _as<int>(did['times']),
  [for (final name in _as<List<Object?>>(did['files'])) _as<String>(name)],
  unread: [
    for (final name in _as<List<Object?>?>(did['unread']) ?? const [])
      _as<String>(name),
  ],
);

/// Asks for the whole chat of General.
const getChat = {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'GetChat',
  'channelId': 'general',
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
