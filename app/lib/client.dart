import 'dart:async';

/// The protocol major this client can read.
const protocolMajor = 1;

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

class OverviewReply extends HostReply {
  const OverviewReply(this.viewRef, this.revision);
  final String viewRef;
  final String revision;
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
      'view': {
        'viewRef': final String viewRef,
        'revision': final String revision,
        'results': List<Object?> _,
        'questions': List<Object?> _,
        'work': List<Object?> _,
      },
    }) {
      return OverviewReply(viewRef, revision);
    }
    if (json case {'status': 'refused', 'code': final String code}
        when _refusals.contains(code)) {
      return RefusedReply(code);
    }
  }
  return update;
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
