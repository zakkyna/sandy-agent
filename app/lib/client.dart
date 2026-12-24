import 'dart:async';

/// The protocol major this client can read.
const protocolMajor = 1;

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
    this.can = const [],
  });
  final String messageId;
  final SandyReplyCode code;

  /// Whether fixed rules gave the answer, not a model.
  final bool scripted;
  final String? name, reason;
  final List<String> can;
}

class OverviewReply extends HostReply {
  const OverviewReply(this.viewRef, this.revision, [this.replies = const []]);
  final String viewRef;
  final String revision;
  final List<SandyReply> replies;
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

/// Decodes a protocol 1.0 reply. Unknown informational fields are ignored.
HostReply decodeReply(Object? json) {
  const update = UpdateNeededReply();
  if (json case {'protocol': {'major': protocolMajor}}) {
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
    if (json case {
      'status': 'ok',
      'view':
          {
            'viewRef': final String viewRef,
            'revision': final String revision,
            'results': List<Object?> _,
            'questions': List<Object?> _,
            'work': List<Object?> _,
          } &&
          final Map<Object?, Object?> view,
    }) {
      final replies = _replies(view['replies']);
      return replies == null
          ? update
          : OverviewReply(viewRef, revision, replies);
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
      final can = item['can'];
      replies.add(
        SandyReply(
          messageId,
          _replyCodes[code] ?? SandyReplyCode.other,
          scripted,
          name: name is String ? name : null,
          reason: reason is String ? reason : null,
          can: can is List ? can.whereType<String>().toList() : const [],
        ),
      );
    } else {
      return null;
    }
  }
  return replies;
}

/// The host as the client sees it. T02 has no transport.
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
