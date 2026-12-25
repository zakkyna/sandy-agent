import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'client.dart';

/// Well above the largest reply, an overview of everything in General.
const _replyLimit = 32 * 1024 * 1024;

/// The states in which work goes on without the person.
const _moving = {'pending', 'pending_inputs', 'running', 'changed'};

/// The work program on this computer: one JSON line each way over its private
/// socket, one request at a time.
class SocketHost implements HostClient {
  SocketHost(this.launch);

  /// Starts or finds the program and gives the place it listens on.
  final Future<String> Function() launch;

  late final _updates = StreamController<HostReply>.broadcast(
    onListen: _poll,
    onCancel: () => _timer?.cancel(),
  );
  Timer? _timer;
  String? _revision;
  Socket? _socket;
  final _line = BytesBuilder();
  Completer<Uint8List>? _reply;
  Future<void> _turn = Future.value();

  /// Lost connections so far. A request that waited through one fails too.
  int _lost = 0;

  @override
  Stream<HostReply> get updates => _updates.stream;

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    final reply = decodeReply(await _send(request));
    // A command that was taken changes what General shows.
    if (request.containsKey('commandId') && reply is! RefusedReply) _poll();
    return reply;
  }

  Future<Object?> _send(Map<String, Object?> request) {
    final lost = _lost;
    final answer = _turn.then((_) {
      if (lost != _lost) throw const SocketException('The connection was lost');
      return _roundTrip(request);
    });
    _turn = answer.then((_) {}, onError: (_) {});
    return answer;
  }

  Future<Object?> _roundTrip(Map<String, Object?> request) async {
    final socket = _socket ?? await _connect();
    final reply = _reply = Completer<Uint8List>();
    socket.add(utf8.encode('${jsonEncode(request)}\n'));
    try {
      final line = await reply.future.timeout(const Duration(seconds: 10));
      return jsonDecode(utf8.decode(line));
    } catch (_) {
      _drop(socket);
      rethrow;
    }
  }

  Future<Socket> _connect() async {
    final Socket socket;
    try {
      socket = await _reach(await launch());
    } catch (_) {
      // So that the next news is told, even if nothing changed.
      _revision = null;
      if (_updates.hasListener) _updates.add(const UnreachableReply());
      rethrow;
    }
    _socket = socket;
    _line.clear();
    // A failed write is reported here and by the stream, which drops it.
    socket.done.ignore();
    socket.listen(
      (chunk) => _read(socket, chunk),
      onError: (_) => _drop(socket),
      onDone: () => _drop(socket),
    );
    return socket;
  }

  /// A program that was just found may still be opening its socket.
  Future<Socket> _reach(String path) async {
    final address = InternetAddress(path, type: InternetAddressType.unix);
    final until = DateTime.now().add(const Duration(seconds: 5));
    while (true) {
      try {
        return await Socket.connect(address, 0);
      } on SocketException {
        if (DateTime.now().isAfter(until)) rethrow;
        await Future<void>.delayed(const Duration(milliseconds: 100));
      }
    }
  }

  /// Only a whole line is a reply. What the program left unfinished is not.
  void _read(Socket socket, Uint8List chunk) {
    final end = chunk.indexOf(10);
    _line.add(end < 0 ? chunk : Uint8List.sublistView(chunk, 0, end));
    if (_line.length > _replyLimit) return _drop(socket);
    if (end >= 0 && _reply?.isCompleted == false) {
      _reply!.complete(_line.takeBytes());
    }
  }

  void _drop(Socket socket) {
    if (socket != _socket) return;
    _socket = null;
    _lost++;
    socket.destroy();
    if (_reply?.isCompleted == false) {
      _reply!.completeError(const SocketException('The connection was lost'));
    }
  }

  /// Asks for General again, soon while something is still to come.
  Future<void> _poll() async {
    _timer?.cancel();
    if (!_updates.hasListener) return;
    var soon = false;
    try {
      final json = await _send(getGeneral);
      final reply = decodeReply(json);
      if (reply is OverviewReply && reply.revision != _revision) {
        _revision = reply.revision;
        _updates.add(reply);
      }
      soon = _unfinished(json);
    } catch (_) {
      // The next turn connects again.
    }
    _timer?.cancel();
    if (_updates.hasListener) {
      _timer = Timer(Duration(milliseconds: soon ? 400 : 2000), _poll);
    }
  }

  /// Work that goes on by itself, or a new message nothing answers yet.
  static bool _unfinished(Object? json) {
    if (json case {'view': final Map<Object?, Object?> view}) {
      Iterable<Map<Object?, Object?>> items(String key) =>
          (view[key] as List<Object?>? ?? const []).whereType();
      if (items('work').any((work) => _moving.contains(work['state']))) {
        return true;
      }
      // While a question is open the next step is the person's.
      final latest = items('messages').lastOrNull;
      return latest != null &&
          items('questions').isEmpty &&
          !['replies', 'results', 'work'].any(
            (key) =>
                items(key)
                    .any((item) => item['messageId'] == latest['messageId']),
          );
    }
    return false;
  }
}
