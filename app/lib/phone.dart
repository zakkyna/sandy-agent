/// Test-only client for the paired channel. No native bridge or listener is
/// installed by the app. The computer remains the only owner of the work.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter/foundation.dart';

import 'client.dart';
import 'computer.dart' show readWhole;
import 'draft.dart';

/// A single authenticated connection. The test peer supplies the decoded lines
/// of the first stream and a separate stream per command. A future native
/// bridge must verify [host] before accepting any bytes or close codes.
abstract interface class PhoneLink {
  String get host;
  int get port;
  Stream<Object?> hello(Map<String, Object?> request);
  Future<Object?> request(Uint8List bytes);
  Future<int> get closed;
  void close();
}

enum PhoneState {
  unpaired,
  connecting,
  compare,
  ready,
  offline,
  declined,
  expired,
  removed,
  cleanupFailed,
}

/// A late save from a closing editor cannot recreate a removed profile.
class _Drafts extends DraftStore {
  _Drafts(super.directory);
  bool revokedPhone = false;

  @override
  bool write(File file, String text) =>
      !revokedPhone && super.write(file, text);
}

/// Enough to check an answer. No approval or request body can be replayed.
class _Unconfirmed {
  _Unconfirmed(this.digest, this.workId, this.stop);
  final Digest digest;
  final String? workId;
  final bool stop;
  HostReply? found;
  bool checkAgain = false;

  bool matches(String id, HostReply reply) => switch (reply) {
    SentReply() =>
      workId == null && reply.commandId == id && reply.messageId.isNotEmpty,
    ControlReply() => reply.commandId == id && reply.workId == workId,
    _ => false,
  };
}

/// The connection works but the host has not confirmed this exact command.
class ReceiptPending implements Exception {
  const ReceiptPending();
}

bool _id(Object? value) =>
    value is String && RegExp(r'^[!-~]{1,128}$').hasMatch(value);

/// One trial, one computer, one grant. Grant IDs and outstanding receipt
/// checks live only for this instance. A fresh trial gets a fresh directory.
class PhoneClient extends ChangeNotifier implements HostClient {
  PhoneClient(Directory temporary, {DateTime Function()? now})
    : _now = now ?? DateTime.now {
    if (!kDebugMode) throw UnsupportedError('Local phone trial only');
    _root = temporary.createTempSync('sandy-phone-');
    _drafts = _Drafts(Directory('${_root.path}/drafts'));
  }

  final DateTime Function() _now;
  late final Directory _root;
  late final _Drafts _drafts;
  DraftStore get drafts => _drafts;
  PhoneState _state = PhoneState.unpaired;
  PhoneState get state => _state;
  String? _number;
  String? get number => _number;
  DateTime? _last;
  DateTime? get lastContact => _last;
  ChatReply? _chat;
  ChatReply? get chat => _chat;
  PhoneLink? _link;
  final _attempts = <Digest>{};
  ({String host, int port, String id})? _grant;
  final _pending = <String, _Unconfirmed>{};
  bool get waitingForStop =>
      _pending.values.any((item) => item.stop && item.found == null);
  bool get unconfirmed => _pending.values.any((item) => item.found == null);
  bool _disposed = false;
  Timer? _timer;

  late final _updates = StreamController<HostReply>.broadcast(
    sync: true,
    onListen: () => scheduleMicrotask(_publish),
    onCancel: () => _timer?.cancel(),
  );
  @override
  Stream<HostReply> get updates => _updates.stream;

  void _show(PhoneState next) {
    _state = next;
    if (next != PhoneState.compare) _number = null;
    if (!_disposed) notifyListeners();
  }

  bool get _removed => _drafts.revokedPhone;
  bool _current(PhoneLink link) =>
      !_disposed && !_removed && identical(link, _link);

  /// A code is only for the first hello. Reconnecting just names the grant on
  /// the same computer. Never ask for a second grant on the way back.
  Future<void> connect(
    PhoneLink link, {
    PhoneCode? invitation,
    String? name,
  }) async {
    final grant = _grant;
    if (_disposed || _removed || _link != null) {
      if (!identical(link, _link)) link.close();
      return;
    }
    final Map<String, Object?> greeting;
    if (grant == null) {
      if (invitation == null ||
          invitation.expires <= _now().millisecondsSinceEpoch) {
        link.close();
        return _show(PhoneState.expired);
      }
      final code = _codeFor(invitation, link);
      if (code == null || name == null || !validPhoneName(name)) {
        link.close();
        return _show(PhoneState.declined);
      }
      if (!_attempts.add(sha256.convert(utf8.encode(code)))) {
        link.close();
        return _show(PhoneState.expired);
      }
      greeting = {'link': 1, 'code': code, 'name': name};
    } else {
      if (invitation != null ||
          link.host != grant.host ||
          link.port != grant.port) {
        link.close();
        return;
      }
      greeting = {'link': 1, 'phoneId': grant.id};
    }

    var associated = grant;
    _link = link;
    _show(PhoneState.connecting);
    link.closed.then((reason) {
      if (_disposed || _removed) return;
      // A final refusal can follow a read error on the already dropped link.
      if (reason == 1 &&
          (identical(_link, link) ||
              associated != null && _grant == associated)) {
        _erase();
      } else if (_current(link)) {
        _drop(
          link,
          _grant != null
              ? PhoneState.offline
              : reason == 2
              ? PhoneState.expired
              : reason == 3
              ? PhoneState.declined
              : PhoneState.offline,
        );
      }
    }, onError: (_) => _drop(link, PhoneState.offline));
    StreamIterator<Object?>? lines;
    try {
      final stream = lines = StreamIterator(link.hello(greeting));
      Future<Object?> next(int seconds) async {
        if (!await stream.moveNext().timeout(Duration(seconds: seconds)) ||
            !_current(link)) {
          throw const FormatException();
        }
        return stream.current;
      }

      String id;
      if (grant == null) {
        final first = await next(5);
        if (first
            case {
              'number': final String digits,
              'phoneId': final String phoneId,
            }
            when first.length == 2 &&
                RegExp(r'^[0-9]{4}$').hasMatch(digits) &&
                _id(phoneId)) {
          id = phoneId;
          _number = digits;
          _show(PhoneState.compare);
        } else {
          throw const FormatException();
        }
      } else {
        id = grant.id;
      }
      final until = _now().add(const Duration(minutes: 2));
      final accepted = await next(grant == null ? 120 : 5);
      if (!_now().isBefore(until)) throw TimeoutException(null);
      if (accepted is! Map ||
          accepted.length != 1 ||
          accepted['phoneId'] != id) {
        throw const FormatException();
      }
      _grant = (id: id, host: link.host, port: link.port);
      _attempts.clear();
      associated = _grant;
      await _refresh(link);
      for (final entry in _pending.entries.toList()) {
        if (entry.value.found == null) {
          await _check(link, entry.key, entry.value);
        }
      }
      if (!_current(link)) return;
      _show(PhoneState.ready);
      _publish();
    } on TimeoutException {
      _drop(link, _grant == null ? PhoneState.expired : PhoneState.offline);
    } on FormatException {
      _drop(link, _grant == null ? PhoneState.declined : PhoneState.offline);
    } on Exception {
      _drop(link, PhoneState.offline);
    } finally {
      await lines?.cancel();
    }
  }

  String? _codeFor(PhoneCode invitation, PhoneLink link) {
    if (invitation.ticket.length > 1024) return null;
    try {
      final value = jsonDecode(invitation.ticket);
      if (value
          case {
            'link': 1,
            'host': final String host,
            'port': final int port,
            'code': final String code,
          }
          when value.length == 4 &&
              _id(host) &&
              host == link.host &&
              port == link.port &&
              port > 0 &&
              port <= 65535 &&
              _id(code)) {
        return code;
      }
    } on FormatException {
      return null;
    }
    return null;
  }

  void _drop(PhoneLink link, PhoneState reason) {
    if (!_current(link)) return;
    _timer?.cancel();
    _link = null;
    link.close();
    _show(reason);
  }

  void _erase() {
    _drafts.revokedPhone = true;
    _timer?.cancel();
    final link = _link;
    _link = null;
    _grant = null;
    _attempts.clear();
    _chat = null;
    _pending.clear();
    _last = null;
    link?.close();
    try {
      if (_root.existsSync()) _root.deleteSync(recursive: true);
      _show(PhoneState.removed);
    } on FileSystemException {
      _show(PhoneState.cleanupFailed);
    }
  }

  void retryCleanup() {
    if (_state == PhoneState.cleanupFailed) _erase();
  }

  /// A managed copy has a private, local name. No source or user export
  /// belongs to this directory. A late read never writes after removal.
  Future<File?> copy(String fileId, {String? version}) async {
    final link = _link;
    if (_state != PhoneState.ready || link == null) return null;
    final bytes = await readWhole(this, fileId, version: version);
    if (bytes == null || !_current(link)) return null;
    return File('${_root.path}/${newId()}')..writeAsBytesSync(bytes);
  }

  Future<HostReply> _read(PhoneLink link, Uint8List bytes) async {
    if (!_current(link)) throw const NotSent();
    final value = await link
        .request(bytes)
        .timeout(const Duration(seconds: 15));
    if (!_current(link)) throw const SocketException('Connection closed');
    final answer = decodeReply(value);
    if (answer is ChatReply) {
      if (value
          case {
            'chat': {
              'channelId': 'general',
              'authorityGeneration': final String generation,
            },
          }
          when _id(generation) &&
              answer.brain.status != BrainStatus.signingIn) {
        if (_chat != null && generation != _chat!.authorityGeneration) {
          _erase();
          throw const SocketException('Grant changed');
        }
      } else {
        throw const FormatException();
      }
    }
    _last = _now();
    return answer;
  }

  int _refreshing = 0;
  Future<ChatReply> _refresh(PhoneLink link) async {
    final number = ++_refreshing;
    final reply = await _read(link, utf8.encode(jsonEncode(getChat)));
    if (!_current(link)) throw const SocketException('Connection closed');
    if (reply is! ChatReply) throw const FormatException();
    if (number == _refreshing) _chat = reply;
    return _chat!;
  }

  void _publish() {
    _timer?.cancel();
    if (_disposed || !_updates.hasListener || _state != PhoneState.ready) {
      return;
    }
    _updates.add(_chat!);
    _timer = Timer(const Duration(seconds: 2), _poll);
  }

  Future<void> _poll() async {
    final link = _link;
    if (link == null || _state != PhoneState.ready || !_updates.hasListener) {
      return;
    }
    try {
      await _refresh(link);
      // General's outbox rechecks messages on a chat update. Answers and
      // Stop have no outbox. A late receipt must still clear their warning.
      for (final entry in _pending.entries.toList()) {
        if (entry.value.workId != null && entry.value.checkAgain) {
          await _check(link, entry.key, entry.value);
          if (!_current(link)) return;
          if (entry.value.found != null) notifyListeners();
        }
      }
      if (_current(link)) _publish();
    } on Exception {
      _drop(link, PhoneState.offline);
    }
  }

  Future<void> _check(PhoneLink link, String id, _Unconfirmed pending) async {
    final reply = await _read(link, utf8.encode(jsonEncode(getReceipt(id))));
    if (!_current(link)) throw const SocketException('Connection closed');
    if (pending.matches(id, reply)) pending.found = reply;
    pending.checkAgain = pending.found == null;
  }

  @override
  Future<HostReply> exchange(Map<String, Object?> request) async {
    final link = _link;
    if (_removed) return const RefusedReply('expired');
    if (link == null || _state != PhoneState.ready) throw const NotSent();
    final operation = request['operation'];
    const allowed = {
      'GetChat',
      'Find',
      'ReadFile',
      'GetReceipt',
      'PutInput',
      'SubmitMessage',
      'ControlWork',
      'AnswerQuestion',
    };
    if (!allowed.contains(operation) ||
        {'GetChat', 'Find', 'SubmitMessage'}.contains(operation) &&
            request['channelId'] != 'general') {
      return const RefusedReply('unavailable');
    }
    const commands = {'SubmitMessage', 'ControlWork', 'AnswerQuestion'};
    final command = commands.contains(operation);
    if ((command || operation == 'PutInput') &&
        request['authorityGeneration'] != _chat!.authorityGeneration) {
      return const RefusedReply('expired');
    }
    final bytes = utf8.encode(jsonEncode(request));
    if (bytes.length > 65536) return const RefusedReply('invalid_request');
    final id = request['commandId'];
    if ((command || operation == 'GetReceipt') && !_id(id)) {
      return const RefusedReply('invalid_request');
    }

    try {
      if (operation == 'GetChat') return await _refresh(link);
      if (command) {
        final previous = _pending[id];
        if (previous != null) {
          if (previous.digest != sha256.convert(bytes)) {
            return const RefusedReply('conflict');
          }
          if (previous.found == null) {
            await _check(link, id as String, previous);
          }
          if (!_current(link)) throw const SocketException('Connection closed');
          if (previous.found case final receipt?) {
            // A question button can still carry its old command ID until the
            // chat catches up. An approval must never be submitted again.
            if (receipt is SentReply) _pending.remove(id);
            notifyListeners();
            return receipt;
          }
          // No valid receipt yet. Never hand the original command over again.
          throw const ReceiptPending();
        }
        String? workId;
        if (operation != 'SubmitMessage') {
          final work = _chat!.turns
              .map((t) => t.work)
              .nonNulls
              .where(
                (w) => operation == 'ControlWork'
                    ? w.workId == request['workId']
                    : w.questions.any(
                        (q) => q.questionId == request['questionId'],
                      ),
              )
              .firstOrNull;
          if (work == null || work.revision != request['expectedRevision']) {
            return const RefusedReply('conflict');
          }
          workId = work.workId;
          if (_pending.values.any(
            (p) =>
                p.workId == workId &&
                p.found == null &&
                (p.stop || request['control'] != 'stop'),
          )) {
            return const RefusedReply('conflict');
          }
        }
        _pending[id as String] = _Unconfirmed(
          sha256.convert(bytes),
          workId,
          request['control'] == 'stop',
        );
      }
      final reply = await _read(link, bytes);
      if (!_current(link)) throw const SocketException('Connection closed');
      if (reply is RefusedReply) {
        if (command) _pending.remove(id);
        return reply;
      }
      if (command) {
        if (_pending[id]?.matches(id as String, reply) != true) {
          throw const FormatException();
        }
        _pending.remove(id);
        unawaited(_poll());
      } else {
        final matched = switch (reply) {
          ArtifactReply() => operation == 'ReadFile',
          FoundReply() => operation == 'Find',
          InputReply() =>
            operation == 'PutInput' &&
                reply.itemId == request['itemId'] &&
                reply.version == request['version'] &&
                request['size'] is int &&
                reply.received <= (request['size'] as int) &&
                (!reply.available || reply.received == request['size']),
          SentReply() => operation == 'GetReceipt' && reply.commandId == id,
          ControlReply() => operation == 'GetReceipt' && reply.commandId == id,
          _ => false,
        };
        if (!matched) throw const FormatException();
      }
      return reply;
    } on ReceiptPending {
      rethrow;
    } on Exception {
      _drop(link, PhoneState.offline);
      rethrow;
    }
  }

  @override
  void dispose() {
    _disposed = true;
    _erase();
    _updates.close();
    super.dispose();
  }
}
