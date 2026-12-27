import 'dart:async';

import 'package:flutter/foundation.dart';

import 'client.dart';
import 'draft.dart';
import 'guest.dart' show guestRoute;
import 'ports.dart';
import 'transcript.dart';

typedef SendHandler = Future<HostReply?> Function(Map<String, Object?> frozen);

enum CopyState { ready, copying, stopped, failed, unavailable }

enum RequestStatus {
  changing,
  needsYou,
  refused,
  updateNeeded,
  stopped,
  copying,
  sending,
  unknown,
  behind,
  saved,
  sent,
}

extension on Ref {
  /// The same item, now on [computer].
  Ref onComputer(
    String computer,
    String state,
    String digest,
    String? detail,
  ) => Ref(
    kind: kind,
    id: id,
    version: version,
    label: label,
    target: target,
    digest: digest,
    state: state,
    size: size,
    detail: detail,
    handle: handle,
    fold: fold,
    // Words belong to the bytes they were confirmed for.
    transcript: transcript?.digest == digest ? transcript : null,
    extra: {...extra, 'computer': computer},
  );
}

class FileCopy {
  const FileCopy(this.state, {this.progress = 0, this.reason});
  final CopyState state;
  final double progress;
  final String? reason;
}

class SavedRequest {
  SavedRequest(this.json) : key = newId(), content = parse(json);
  final String key;
  Map<String, Object?> json;
  Content? content;
  bool wanted = false;
  bool sending = false;
  HostReply? answer;
  static Content? parse(Map<String, Object?> json) {
    try {
      final local = json['local'];
      return local is Map
          ? Content.fromParts(local['parts'] as List, local['files'] as List?)
          : Content.fromParts(json['parts'] as List);
    } catch (_) {
      return null;
    }
  }

  String? get id => json['clientMessageId'] as String?;
  String get channel => json['channelId'] as String? ?? 'general';
  Object? get replyTo => json['replyTo'];
  List<Ref> get files => [
    if (content != null) ...content!.refs.where((r) => r.kind == 'attachment'),
    if (content != null) ...content!.files.where((r) => r.kind == 'attachment'),
  ];

  /// What goes to the host. A transcript saved here goes only if it still
  /// belongs to its file, whatever the saved list says.
  Map<String, Object?> get frozen {
    final sent = {...json}..remove('local');
    final parts = sent['parts'];
    if (parts is List) sent['parts'] = confirmedParts(parts);
    return sent;
  }

  Map<Object?, Object?> get _local => json['local'] as Map? ?? const {};

  /// The person pressed Send or Continue on it, so it goes by itself as soon
  /// as it can, also after the app was closed.
  bool get asked => _local['asked'] == true;

  /// It left for the host, which may or may not have it.
  bool get handed => _local['handed'] == true;

  /// The host answered and did not turn it down.
  bool get delivered => _local['delivered'] == true;

  /// What the host calls it, once the host said that it holds it.
  String? get messageId => _local['messageId'] as String?;
}

class RemovedRequest {
  RemovedRequest(this.request, this.index);
  final SavedRequest request;
  final int index;
}

class _Copy {
  _Copy(this.attempt, this.computer, this.value);
  final String attempt;

  /// Where the bytes go, even when another computer is chosen meanwhile.
  final String computer;
  FileCopy value;
}

class Outbox extends ChangeNotifier {
  Outbox(
    this.store, {
    this.transfer,
    this.onSend,
    this.onReply,
    this.onGone,
    this.generation,
    this.freeRoute,
    this.freeOffer,
  }) {
    requests.addAll(store.outbox().map(SavedRequest.new));
    _subscription = transfer?.updates.listen(_news);
  }
  final DraftStore store;
  final Transfer? transfer;

  /// The one that the chat named last. See [ChatReply.authorityGeneration].
  final String Function()? generation;

  /// The free route with the person's yes, and the offer of this run.
  final String? Function()? freeRoute, freeOffer;
  final SendHandler? onSend;
  final void Function(HostReply)? onReply;

  /// The files of requests that left this list for the chat.
  final void Function(List<Ref>)? onGone;
  final requests = <SavedRequest>[];
  final _copies = <(String, String), _Copy>{};
  StreamSubscription<TransferUpdate>? _subscription;
  RemovedRequest? removed;
  bool _disposed = false;
  bool _starting = false;
  String? _editing;

  /// The message ID of the request being changed. It holds those below it.
  String? get editing => _editing;
  Map<String, Object?> _content(Map<String, Object?> json, Content c) => {
    ...json,
    'parts': c.parts(forHost: true),
    'local': {
      ...?(json['local'] as Map?)?.cast<String, Object?>(),
      'parts': c.parts(),
      'files': [for (final f in c.files) f.toPart()],
    },
  };

  /// [r] with or without the note that it left for the host.
  Map<String, Object?> _marked(SavedRequest r, bool handed) {
    final json = _content(r.json, r.content!);
    final local = json['local']! as Map<String, Object?>;
    handed ? local['handed'] = true : local.remove('handed');
    return json;
  }

  /// [r] with or without the note that the person wants it sent.
  Map<String, Object?> _noted(SavedRequest r, bool asked) {
    final local = {...r._local.cast<String, Object?>()};
    asked ? local['asked'] = true : local.remove('asked');
    return {...r.json, 'local': local};
  }

  /// [json] as a new request. It keeps the IDs that [old] may already have
  /// reached the host under.
  Map<String, Object?> _successor(
    SavedRequest? old,
    Map<String, Object?> json,
  ) {
    final replaces = [
      ...?(old?._local['replaces'] as List?),
      if (old != null && old.handed) old.id,
    ];
    if (replaces.isNotEmpty) (json['local']! as Map)['replaces'] = replaces;
    return json;
  }

  bool _write(
    List<SavedRequest> list, {
    SavedRequest? changed,
    Map<String, Object?>? json,
  }) => store.saveOutbox([
    for (final r in list) identical(r, changed) ? json! : r.json,
  ]);
  SavedRequest? _find(String key) {
    for (final r in requests) {
      if (r.key == key) return r;
    }
    return null;
  }

  /// Its bytes are not on the computer that would do the work.
  bool _missing(Ref f) =>
      f.needsCopy || (!f.unavailable && f.elsewhere(transfer?.computer ?? ''));
  FileCopy copyOf(SavedRequest r, Ref f) => f.unavailable
      ? const FileCopy(CopyState.unavailable)
      : !_missing(f)
      ? const FileCopy(CopyState.ready)
      : _copies[(r.key, f.id)]?.value ?? const FileCopy(CopyState.stopped);
  bool add(Map<String, Object?> frozen, Content content, {bool send = true}) {
    final r = SavedRequest(_content(frozen, content));
    if (send) r.json = _noted(r, true);
    if (!_write([...requests, r])) return false;
    requests.add(r);
    r.wanted = send;
    _starting = true;
    if (send) {
      for (final f in r.files) {
        if (_missing(f)) _start(r, f);
      }
    }
    _starting = false;
    _changed();
    return true;
  }

  void _start(SavedRequest r, Ref f) {
    final key = (r.key, f.id);
    if (_copies[key]?.value.state == CopyState.copying) return;
    final copy = _Copy(
      newId(),
      transfer?.computer ?? '',
      const FileCopy(CopyState.copying),
    );
    _copies[key] = copy;
    if (transfer == null || f.handle == null) {
      copy.value = FileCopy(
        CopyState.failed,
        reason: transfer == null ? 'interrupted' : 'missing',
      );
    } else {
      transfer!.start(
        copy.attempt,
        IncomingFile(
          f.label,
          f.size ?? 0,
          f.handle!,
          id: f.id,
          version: f.version,
          expectedDigest: f.transcript?.digest,
        ),
      );
    }
  }

  void _cancel(String key, String id) {
    final c = _copies.remove((key, id));
    if (c?.value.state == CopyState.copying) transfer?.cancel(c!.attempt);
  }

  void _news(TransferUpdate u) {
    if (_disposed) return;
    for (final e in _copies.entries.toList()) {
      final c = e.value;
      if (c.attempt != u.attempt || c.value.state != CopyState.copying) {
        continue;
      }
      final r = _find(e.key.$1);
      if (r == null || r.content == null) return;
      if (u.state == 'transferring') {
        c.value = FileCopy(CopyState.copying, progress: u.progress.clamp(0, 1));
      } else if ((u.state == 'available' || u.state == 'readable') &&
          u.digest != null) {
        final file = r.files.firstWhere((f) => f.id == e.key.$2);
        if (file.transcript != null && file.transcript!.digest != u.digest) {
          c.value = const FileCopy(CopyState.failed, reason: 'changed');
          _changed();
          return;
        }
        final content = r.content!.mapped(
          (f) => f.id == e.key.$2
              ? f.onComputer(c.computer, u.state, u.digest!, u.detail)
              : f,
        );
        final json = _content(r.json, content);
        if (content.unsentTranscripts.isNotEmpty) {
          c.value = const FileCopy(CopyState.failed, reason: 'changed');
        } else if (_write(requests, changed: r, json: json)) {
          r.json = json;
          r.content = content;
          _copies.remove(e.key);
        } else {
          c.value = const FileCopy(CopyState.failed, reason: 'interrupted');
        }
      } else {
        c.value = FileCopy(CopyState.failed, reason: u.detail ?? 'interrupted');
      }
      _changed();
      return;
    }
  }

  /// Taken by a handover, or by the draft that changes it.
  bool _locked(SavedRequest r) =>
      r.sending || (_editing != null && r.id == _editing);

  /// Stops the copies of the request, which then wait for Continue.
  bool beginEdit(String key) {
    final r = _find(key);
    if (_editing != null || r == null || r.sending || r.content == null) {
      return false;
    }
    _editing = r.id;
    for (final f in r.files) {
      _cancel(key, f.id);
    }
    _changed();
    return true;
  }

  /// The request stays as it was.
  void endEdit() {
    _editing = null;
    _changed();
  }

  /// Puts the changed request where [id] stood, or at the end when it is gone.
  bool replace(String id, Map<String, Object?> frozen, Content content) {
    final next = SavedRequest(_content(frozen, content))..wanted = true;
    final index = requests.indexWhere((r) => r.id == id);
    next.json = _successor(index < 0 ? null : requests[index], next.json);
    next.json = _noted(next, true);
    final all = [...requests];
    index < 0 ? all.add(next) : all[index] = next;
    if (!_write(all)) return false;
    requests
      ..clear()
      ..addAll(all);
    _editing = null;
    _starting = true;
    for (final f in next.files) {
      if (_missing(f)) _start(next, f);
    }
    _starting = false;
    _changed();
    return true;
  }

  bool stop(String key, String id) {
    final r = _find(key);
    if (r == null ||
        _locked(r) ||
        _copies[(key, id)]?.value.state != CopyState.copying) {
      return false;
    }
    _cancel(key, id);
    _changed();
    return true;
  }

  /// The person lets a request that waits go on: a copy that stopped starts
  /// again, and one that is ready leaves.
  bool resume(String key) {
    final r = _find(key);
    if (r == null || _locked(r) || held(r) && !canSignAgain(r)) return false;
    final files = r.files
        .where((f) => copyOf(r, f).state == CopyState.stopped)
        .toList();
    if (files.isEmpty && statusOf(r) != RequestStatus.saved) return false;
    final noted = _noted(r, true);
    final json = !isGuest(r)
        ? _renew(noted)
        : _spent(r)
        ? _signed(noted)
        : noted;
    if (!_write(requests, changed: r, json: json)) return false;
    r.json = json;
    r.wanted = true;
    _starting = true;
    for (final f in files) {
      _start(r, f);
    }
    _starting = false;
    _changed();
    return true;
  }

  /// After a restore the program refuses what was written before it for ever, so
  /// a press of the person sends it anew. The message stays the same one: the
  /// restored chat may hold it already.
  Map<String, Object?> _renew(Map<String, Object?> json) {
    final now = generation?.call();
    if (now == null || json['authorityGeneration'] == now) return json;
    return {...json, 'commandId': newId(), 'authorityGeneration': now};
  }

  bool retry(String key, String id) {
    final r = _find(key);
    if (r == null || _locked(r)) return false;
    final files = r.files.where(
      (f) => f.id == id && copyOf(r, f).state == CopyState.failed,
    );
    final json = _renew(r.json);
    if (files.isEmpty || !_write(requests, changed: r, json: json)) {
      return false;
    }
    r.json = json;
    r.wanted = true;
    _start(r, files.first);
    _changed();
    return true;
  }

  bool replaceFile(String key, String id, Ref next) => _edit(key, id, next);

  /// Puts confirmed words on an uploaded file of a request that did not leave
  /// yet, or takes them off when [note] is null. False when they do not belong
  /// to that file.
  bool setTranscript(String key, String id, Transcript? note) {
    final file = _find(key)?.files.where((f) => f.id == id).firstOrNull;
    final next = note == null
        ? file?.withoutTranscript()
        : file?.withTranscript(note);
    return next != null && _edit(key, id, next);
  }

  bool removeFile(String key, String id) => _edit(key, id, null);
  bool _edit(String key, String id, Ref? next) {
    final r = _find(key);
    // The host may have one that left, so it stays as it went.
    if (r == null ||
        _locked(r) ||
        r.handed ||
        r.content == null ||
        ![...r.content!.refs, ...r.content!.files].any((f) => f.id == id)) {
      return false;
    }
    final c = next == null
        ? r.content!.without(id)
        : r.content!.swapped(id, next);
    if (c.isEmpty) return _editing == null && _take(r);
    final json = _content(
      _renew({...r.json, 'commandId': newId(), 'clientMessageId': newId()}),
      c,
    );
    if (!_write(requests, changed: r, json: json)) return false;
    r.json = json;
    r.content = c;
    r.answer = null;
    _cancel(key, id);
    if (next != null && next.needsCopy && r.wanted) _start(r, next);
    _changed();
    return true;
  }

  bool remove(String key) {
    final r = _find(key);
    return r != null && _editing == null && !r.sending && _take(r);
  }

  bool _take(SavedRequest r) {
    final index = requests.indexOf(r);
    final all = [...requests]..removeAt(index);
    if (!_write(all)) return false;
    requests.removeAt(index);
    for (final f in r.files) {
      _cancel(r.key, f.id);
    }
    removed = RemovedRequest(r, index);
    _changed();
    return true;
  }

  bool undoRemove() {
    final old = removed;
    if (old == null) return false;
    final all = [...requests]
      ..insert(old.index.clamp(0, requests.length), old.request);
    // Taken back, so it waits for Send.
    old.request.json = _noted(old.request, false);
    if (!_write(all)) return false;
    old.request.wanted = false;
    old.request.answer = null;
    requests
      ..clear()
      ..addAll(all);
    removed = null;
    _changed();
    return true;
  }

  /// False when the disk could not take it everywhere yet.
  bool revoke(String id, String version) {
    store.revoke(id, version);
    for (final r in [...requests, if (removed != null) removed!.request]) {
      final c = r.content;
      if (c == null ||
          ![
            ...c.refs,
            ...c.files,
          ].any((f) => f.id == id && f.version == version)) {
        continue;
      }
      r.content = c.mapped(
        (f) => f.id == id && f.version == version ? f.revoked() : f,
      );
      r.json = _content(r.json, r.content!);
      _cancel(r.key, id);
    }
    _write(requests);
    _changed();
    return !store.pending;
  }

  int needsYouCount(SavedRequest r) =>
      [
            if (r.content != null) ...r.content!.refs,
            if (r.content != null) ...r.content!.files,
          ]
          .where(
            (f) =>
                f.unavailable ||
                (f.kind == 'attachment' &&
                    copyOf(r, f).state == CopyState.failed),
          )
          .map((f) => f.id)
          .toSet()
          .length;

  static bool isGuest(SavedRequest r) => r.json['guest'] != null;

  static String _route(Object? offer) => guestRoute(offer! as String);

  static String _offerOf(SavedRequest r) =>
      (r.json['guest']! as Map)['offer']! as String;

  /// The program turned the grant down, or it was made for another run or
  /// before a restore. It never goes again as it is.
  bool _spent(SavedRequest r) {
    if (!isGuest(r)) return false;
    final now = generation?.call(), offer = freeOffer?.call();
    return r._local['expired'] == true ||
        now != null && r.json['authorityGeneration'] != now ||
        // One that may have arrived is asked about under its old grant.
        !r.handed && offer != null && offer != _offerOf(r);
  }

  /// The person's yes does not cover it now.
  bool _off(SavedRequest r) =>
      isGuest(r) && freeRoute != null && freeRoute!() != _route(_offerOf(r));

  /// A guest message that does not go by itself.
  bool held(SavedRequest r) => _off(r) || _spent(r);

  /// Whether Send may sign it with this run's offer and let it go.
  bool canSignAgain(SavedRequest r) {
    final offer = freeOffer?.call();
    return !_off(r) && offer != null && _route(offer) == _route(_offerOf(r));
  }

  /// The same words and message, as a new command under the offer of now.
  Map<String, Object?> _signed(Map<String, Object?> json) {
    final local = {...(json['local']! as Map).cast<String, Object?>()}
      ..remove('expired')
      ..remove('handed');
    return {
      ...json,
      'commandId': newId(),
      'authorityGeneration': generation?.call() ?? json['authorityGeneration'],
      'guest': {...(json['guest']! as Map), 'offer': freeOffer!()},
      'local': local,
    };
  }

  RequestStatus statusOf(SavedRequest r) {
    if (_editing != null && r.id == _editing) return RequestStatus.changing;
    if (r.sending) return RequestStatus.sending;
    // What may have arrived is never said to be unsent.
    if (r.delivered) return RequestStatus.sent;
    if (r.handed) return RequestStatus.unknown;
    // A newer version wrote what this one cannot read.
    if (r.content == null) return RequestStatus.updateNeeded;
    if (needsYouCount(r) > 0) return RequestStatus.needsYou;
    switch (r.answer) {
      case UpdateNeededReply() || RefusedReply(code: 'upgrade_required'):
        return RequestStatus.updateNeeded;
      case RefusedReply():
        return RequestStatus.refused;
      case _:
    }
    if (r.files.any((f) => copyOf(r, f).state == CopyState.stopped)) {
      return RequestStatus.stopped;
    }
    if (r.files.any((f) => copyOf(r, f).state == CopyState.copying)) {
      return RequestStatus.copying;
    }
    return r.wanted ? RequestStatus.behind : RequestStatus.saved;
  }

  /// The messages the screen shows now.
  Set<String> _shown = const {};

  /// Their requests are in the chat, so they leave this list.
  void shown(Iterable<String> messageIds) {
    _shown = messageIds.toSet();
    if (_leave()) _changed();
  }

  bool _leave() {
    final left = [
      for (final r in requests)
        if (!_shown.contains(r.messageId)) r,
    ];
    if (left.length == requests.length || !_write(left)) return false;
    final gone = [
      for (final r in requests)
        if (_shown.contains(r.messageId)) ...r.files,
    ];
    requests
      ..clear()
      ..addAll(left);
    onGone?.call(gone);
    return true;
  }

  /// The program answers, so what was on its way to it goes again, under the
  /// same IDs, and what was to go after that follows.
  void reached() {
    var any = false;
    for (final r in requests) {
      if (r.delivered || r.sending || r.answer != null) continue;
      if (r.handed || r.asked && !r.wanted) any = r.wanted = true;
    }
    if (any) _changed();
  }

  void _changed() {
    if (!_disposed) {
      notifyListeners();
      _dispatch();
    }
  }

  /// Whether this request goes without the person once a helper is there: it and
  /// every one before it, as [_dispatch] sends them.
  bool goesWhenBack(SavedRequest request) {
    for (final r in requests) {
      if (r.channel != request.channel ||
          r.delivered ||
          r.content == null ||
          held(r)) {
        continue;
      }
      if ((!r.asked && !r.handed) ||
          r.answer != null ||
          _editing != null && r.id == _editing ||
          needsYouCount(r) > 0 ||
          r.files.any((f) => copyOf(r, f).state != CopyState.ready)) {
        return false;
      }
      if (identical(r, request)) return true;
    }
    return false;
  }

  void _dispatch() {
    if (_starting) return;
    final channels = <String>{};
    for (final r in requests.toList()) {
      if (r.delivered || r.content == null || held(r)) continue;
      // Only the first one of a channel that nobody has received may go.
      final first = channels.add(r.channel);
      if (_editing != null && r.id == _editing) continue;
      // One that may have arrived goes again only when [reached] asked for it.
      final again = r.handed && r.wanted;
      if (!again && statusOf(r) != RequestStatus.behind) continue;
      if (onSend == null) {
        r.wanted = false;
      } else if (first) {
        _handOver(r);
      }
    }
  }

  void _handOver(SavedRequest r) {
    r.wanted = false;
    // One that left once may have arrived, whatever becomes of this try.
    final before = r.handed;
    // On disk before it leaves, so a lost answer is never read as not sent.
    final json = _marked(r, true);
    if (!_write(requests, changed: r, json: json)) return;
    r.json = json;
    r.sending = true;
    _send(r, before);
  }

  Future<void> _send(SavedRequest r, bool before) async {
    HostReply? reply;
    var unsent = false;
    try {
      reply = await onSend!(r.frozen);
    } on NotSent {
      unsent = !before;
    } catch (_) {
      reply = null;
    }
    if (_disposed) return;
    r.sending = false;
    if (unsent) {
      // Not one byte left, so it waits like one that was never handed over.
      r.json = _marked(r, false);
      _write(requests);
    } else if (reply is RefusedReply || reply is UpdateNeededReply) {
      // Written before a restore: nothing is wrong with it, and Send renews it.
      // A guest grant is noted as spent, see [_spent].
      final expired = reply is RefusedReply && reply.code == 'expired';
      if (expired) reply = null;
      r.answer = reply;
      r.json = _marked(r, false);
      // Turned down, it does not go again by itself.
      r.json = _noted(r, false);
      if (expired && isGuest(r)) (r.json['local']! as Map)['expired'] = true;
      _write(requests);
    } else if (reply != null && reply is! UnreachableReply) {
      final json = _marked(r, true);
      (json['local']! as Map)['delivered'] = true;
      if (reply is SentReply) {
        (json['local']! as Map)['messageId'] = reply.messageId;
      }
      r.json = json;
      _write(requests);
      _leave();
    }
    if (reply != null) onReply?.call(reply);
    _changed();
  }

  @override
  void dispose() {
    store.retry();
    _disposed = true;
    _subscription?.cancel();
    for (final c in _copies.values) {
      if (c.value.state == CopyState.copying) transfer?.cancel(c.attempt);
    }
    _copies.clear();
    super.dispose();
  }
}
