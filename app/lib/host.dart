import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'client.dart';

/// Well above the largest reply, the whole chat of General.
const _replyLimit = 32 * 1024 * 1024;

/// The states in which work goes on without the person.
const _moving = {'pending', 'pending_inputs', 'running', 'interrupted'};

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

  /// The chat as it was last told: its revision, and the words of the answer
  /// being written, which the program does not store.
  (String, String, String)? _told;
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
    // What was taken changes what General shows.
    if ((request.containsKey('commandId') ||
            request['operation'] == 'ControlBrain') &&
        reply is! RefusedReply) {
      _poll();
    }
    return reply;
  }

  /// Does [work] in its turn. Until it ends nothing here speaks to the program,
  /// finds one or starts one.
  Future<T> alone<T>(Future<T> Function() work) {
    final result = _turn.then((_) async {
      final socket = _socket;
      // First, so that this does not count as a lost connection.
      _socket = null;
      socket?.destroy();
      _told = null;
      try {
        return await work();
      } finally {
        _poll();
      }
    });
    _turn = result.then((_) {}, onError: (_) {});
    return result;
  }

  Future<Object?> _send(Map<String, Object?> request) {
    final lost = _lost;
    final answer = _turn.then((_) {
      // It waited behind one that lost the connection, and was never written.
      if (lost != _lost) throw const NotSent();
      return _roundTrip(request);
    });
    _turn = answer.then((_) {}, onError: (_) {});
    return answer;
  }

  Future<Object?> _roundTrip(Map<String, Object?> request) async {
    final Socket socket;
    try {
      socket = _socket ?? await _connect();
    } catch (_) {
      throw const NotSent();
    }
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
      socket = await _reach();
    } catch (error) {
      // So that the next news is told, even if nothing changed.
      _told = null;
      if (_updates.hasListener) {
        _updates.add(
          UnreachableReply(error is NoHelper ? error : NoHelper.failed),
        );
      }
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

  /// A program that was just found may still be opening its socket, or end a
  /// moment later, so it is asked for again on each try.
  Future<Socket> _reach() async {
    DateTime? until;
    while (true) {
      final address = InternetAddress(
        await launch(),
        type: InternetAddressType.unix,
      );
      try {
        return await Socket.connect(address, 0);
      } on SocketException {
        until ??= DateTime.now().add(const Duration(seconds: 5));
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
    _told = null;
    socket.destroy();
    if (_reply?.isCompleted == false) {
      _reply!.completeError(const SocketException('The connection was lost'));
    }
  }

  /// Asks for General again, soon while something is still to come.
  Future<void> _poll() async {
    _timer?.cancel();
    if (!_updates.hasListener) return;
    var wait = 2000;
    try {
      final reply = decodeReply(await _send(getChat));
      if (reply is ChatReply) {
        final words = reply.turns
            .map(
              (turn) =>
                  turn.work?.state == 'running' ? turn.work!.writing ?? '' : '',
            )
            .join();
        if ((reply.revision, words, reply.authorityGeneration) != _told) {
          _told = (reply.revision, words, reply.authorityGeneration);
          _updates.add(reply);
        }
        // Words that arrive are read along.
        wait = words.isNotEmpty
            ? 200
            : _unfinished(reply)
            ? 400
            : 2000;
      } else if (reply is UpdateNeededReply) {
        _updates.add(reply);
      }
    } catch (_) {
      // The next turn connects again.
    }
    _timer?.cancel();
    if (_updates.hasListener) {
      _timer = Timer(Duration(milliseconds: wait), _poll);
    }
  }

  /// Something goes on without the person: a job, or a sign-in in the browser.
  static bool _unfinished(ChatReply chat) =>
      chat.brain.status == BrainStatus.signingIn ||
      chat.turns.any((turn) => _moving.contains(turn.work?.state));
}
