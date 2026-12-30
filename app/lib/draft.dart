/// The private draft on this device: its model and where it is kept.
library;

import 'dart:convert';
import 'dart:io';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show StringCharacters;

import 'transcript.dart';

/// Stands in the draft text for one attachment or reference, so the caret can
/// never be inside it.
const placeholder = '\uFFFC';

/// Version of the stored draft, independent of the editor widget.
const draftFormatVersion = 1;

/// What one request can hold: `valid_parts` in crates/core/src/protocol.rs and
/// the 65536 byte line in crates/host/src/frames.rs, of which 1 KiB is kept for
/// the other fields of a request.
const maxParts = 200;
const maxTextBytes = 48 * 1024;
const maxPartsBytes = 63 * 1024;

final _random = Random.secure();

String newId() => List.generate(
  16,
  (_) => _random.nextInt(256).toRadixString(16).padLeft(2, '0'),
).join();

/// An attached file, a deliberately picked skill, result or other source, or a
/// long paste folded into one label. Identity is [kind], [id] and [version],
/// never the visible label.
class Ref {
  const Ref({
    required this.kind,
    required this.id,
    required this.version,
    this.label = '',
    this.target,
    this.digest,
    this.state = 'attached',
    this.size,
    this.detail,
    this.handle,
    this.fold,
    this.transcript,
    this.extra = const {},
  });
  const Ref.attachment(
    String itemId,
    String name,
    String version,
    String digest,
  ) : this(
        kind: 'attachment',
        id: itemId,
        label: name,
        version: version,
        digest: digest,
      );
  const Ref.reference(String target, String id, String version, String label)
    : this(
        kind: 'reference',
        target: target,
        id: id,
        version: version,
        label: label,
      );

  /// `attachment`, `reference` or `paste`.
  final String kind;

  /// For a reference: skill, result, source, project, conversation, app or tool.
  final String? target;
  final String id;
  final String version;
  final String label;
  final String? digest;

  /// attached, available, readable or unavailable. A copy under way or failed
  /// is known only to the outbox.
  final String state;

  /// Size in bytes, of a file or a folded paste.
  final int? size;

  /// What could be read, as a code from the transfer.
  final String? detail;

  /// Where this device finds the bytes of a file.
  final String? handle;

  /// The exact text and formatting of a folded paste.
  final Content? fold;

  /// Words of a voice note that the person confirmed, for this copy only. Kept
  /// as written; [sendableTranscript] says whether the host would take them.
  final Transcript? transcript;

  /// Fields from a newer client, kept aside.
  final Map<String, Object?> extra;

  bool get unavailable => state == 'unavailable';

  /// [transcript] when it belongs to this file as it is now: same ID, version
  /// and digest, a voice note's name, and not taken back.
  Transcript? get sendableTranscript {
    final note = transcript;
    return note != null &&
            kind == 'attachment' &&
            !unavailable &&
            note.matches(
              itemId: id,
              version: version,
              digest: digest ?? '',
              name: label,
            )
        ? note
        : null;
  }

  /// A file that is on the computer, so that its digest is the one of its bytes.
  bool get uploaded =>
      kind == 'attachment' &&
      digest != null &&
      (state == 'available' || state == 'readable');

  /// Before Send only the local draft has these bytes. Keep the digest in
  /// the confirmed words until the transfer independently verifies it.
  bool get localRecording =>
      needsCopy && handle != null && size != null && isVoiceNote(label);

  Transcript? get reviewedWords =>
      transcript != null && _matches(transcript!) ? transcript : null;

  /// Words for a local draft copy or a completed transfer.
  bool _matches(Transcript note) =>
      (uploaded || localRecording) &&
      note.matches(
        itemId: id,
        version: version,
        digest: digest ?? note.digest,
        name: label,
      );

  Ref? withTranscript(Transcript note) =>
      _matches(note) ? _transcribed(note) : null;

  /// This file without any words, also those of a newer client.
  Ref withoutTranscript() => _transcribed(null);

  Ref _transcribed(Transcript? note) => Ref(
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
    transcript: note,
    extra: {...extra}..remove('transcript'),
  );

  /// A finished copy that lies on another computer than [computer].
  bool elsewhere(String computer) =>
      digest != null &&
      extra['computer'] != null &&
      computer.isNotEmpty &&
      extra['computer'] != computer;
  bool get needsCopy => kind == 'attachment' && !unavailable && digest == null;

  /// The words that stand for it in plain text.
  String plain(String unavailableName) =>
      unavailable ? unavailableName : fold?.text ?? label;

  Ref renamed(String label) => Ref(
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
    transcript: transcript,
    extra: extra,
  );

  /// The same file or folded text, added a second time as an item of its own.
  /// Words confirmed for the first one stay with it.
  Ref again() => Ref(
    kind: kind,
    id: newId(),
    version: version,
    label: label,
    size: size,
    handle: handle,
    fold: fold,
    extra: {...extra}..remove('transcript'),
  );

  /// Keeps identity only. A revoked source's name and digest are forgotten.
  Ref revoked() => Ref(
    kind: kind,
    id: id,
    version: version,
    target: target,
    state: 'unavailable',
  );

  factory Ref.fromPart(Map<String, Object?> part) {
    final rest = {...part};
    final kind = rest.remove('kind')! as String;
    final attachment = kind == 'attachment';
    final stored = rest.remove('state') as String?;
    final detail = rest.remove('detail') as String?;
    final fold = rest.remove('parts') as List?;
    // Drafts saved before the host named this field.
    final older = rest.remove('refKind');
    final digest = rest.remove('digest') as String?;
    // Words in another shape stay in [extra], unread and never sent.
    final note = attachment ? Transcript.tryParse(rest['transcript']) : null;
    if (note != null) rest.remove('transcript');
    final onComputer =
        digest != null && (stored == 'available' || stored == 'readable');
    return Ref(
      kind: kind,
      id: rest.remove(attachment ? 'itemId' : 'id')! as String,
      version: rest.remove('version')! as String,
      label: rest.remove(attachment ? 'name' : 'label') as String? ?? '',
      target: kind == 'reference'
          ? (rest.remove('target') ?? older)! as String
          : null,
      digest: digest,
      // A copy under way or failed does not survive the app closing.
      state: onComputer || stored == 'unavailable' ? stored! : 'attached',
      size: rest.remove('size') as int?,
      detail: onComputer ? detail : null,
      handle: rest.remove('handle') as String?,
      fold: fold == null ? null : Content.fromParts(fold),
      transcript: note,
      extra: rest,
    );
  }

  Map<String, Object?> toPart({bool forHost = false}) {
    final attachment = kind == 'attachment';
    return {
      if (!forHost) ...extra,
      'kind': kind,
      'target': ?target,
      attachment ? 'itemId' : 'id': id,
      // A reference's label is private to this device.
      if (!unavailable && !(forHost && kind == 'reference'))
        attachment ? 'name' : 'label': label,
      'version': version,
      'digest': ?digest,
      'transcript': ?(forHost ? sendableTranscript : transcript)?.toJson(),
      if (!forHost) ...{
        if (state != 'attached') 'state': state,
        'size': ?size,
        'detail': ?detail,
        'handle': ?handle,
        'parts': ?fold?.parts(),
      },
    };
  }
}

/// A formatted range. [extra] carries mark fields such as a link's `url`; an
/// empty [name] holds run fields from a newer client.
class Mark {
  const Mark(this.name, this.start, this.end, [this.extra = const {}]);
  final String name;
  final int start;
  final int end;
  final Map<String, Object?> extra;

  Mark at(int start, int end) => Mark(name, start, end, extra);

  @override
  bool operator ==(Object other) =>
      other is Mark &&
      other.name == name &&
      other.start == start &&
      other.end == end;
  @override
  int get hashCode => Object.hash(name, start, end);
  @override
  String toString() => '$name[$start,$end)';
}

/// Joins touching or overlapping ranges of the same format and drops empty ones.
List<Mark> mergeMarks(Iterable<Mark> marks) {
  final merged = <Mark>[];
  final sorted = marks.where((m) => m.end > m.start).toList()
    ..sort((a, b) => a.start - b.start);
  for (final mark in sorted) {
    final i = merged.indexWhere(
      (m) =>
          m.name == mark.name &&
          jsonEncode(m.extra) == jsonEncode(mark.extra) &&
          mark.start <= m.end,
    );
    if (i < 0) {
      merged.add(mark);
    } else if (mark.end > merged[i].end) {
      merged[i] = merged[i].at(merged[i].start, mark.end);
    }
  }
  return merged;
}

/// Plain UTF-16 text with marks beside it. The nth [placeholder] in [text] is
/// `refs[n]`. [files] are attached beside the text, in the order they are sent.
class Content {
  const Content([
    this.text = '',
    this.marks = const [],
    this.refs = const [],
    this.files = const [],
  ]);

  factory Content.fromParts(List<Object?> parts, [List<Object?>? files]) {
    final text = StringBuffer();
    final marks = <Mark>[];
    final refs = <Ref>[];
    for (final part in parts) {
      final map = (part! as Map).cast<String, Object?>();
      switch (map['kind']) {
        case 'text':
          final run = (map['text']! as String).replaceAll(placeholder, '');
          final start = text.length;
          final end = start + run.length;
          final extra = {...map}
            ..remove('kind')
            ..remove('text')
            ..remove('marks');
          for (final mark in map['marks']! as List) {
            if (mark is Map) {
              final fields = {...mark.cast<String, Object?>()};
              final name = fields.remove('kind')! as String;
              marks.add(Mark(name, start, end, fields));
            } else {
              marks.add(Mark(mark as String, start, end));
            }
          }
          if (extra.isNotEmpty) marks.add(Mark('', start, end, extra));
          text.write(run);
        case 'attachment' || 'reference' || 'paste':
          refs.add(Ref.fromPart(map));
          text.write(placeholder);
        default:
          throw FormatException('Unknown part ${map['kind']}');
      }
    }
    return Content(text.toString(), mergeMarks(marks), refs, [
      for (final file in files ?? const []) Ref.fromPart((file! as Map).cast()),
    ]);
  }

  final String text;
  final List<Mark> marks;
  final List<Ref> refs;
  final List<Ref> files;

  bool get isEmpty => text.trim().isEmpty && files.isEmpty;

  /// The text with every item written out as [label], under a mark 'item'.
  /// Nothing stays attached.
  Content spelled(String Function(Ref) label) {
    final out = StringBuffer();
    final moved = <int>[];
    final items = <Mark>[];
    var ref = 0;
    for (var i = 0; i < text.length; i++) {
      moved.add(out.length);
      if (text[i] != placeholder || ref >= refs.length) {
        out.write(text[i]);
        continue;
      }
      final item = refs[ref++];
      final name = label(item);
      items.add(
        Mark('item', out.length, out.length + name.length, {
          if (item.unavailable) 'unavailable': true,
        }),
      );
      out.write(name);
    }
    moved.add(out.length);
    return Content(
      out.toString(),
      mergeMarks([
        for (final m in marks) m.at(moved[m.start], moved[m.end]),
        ...items,
      ]),
    );
  }

  /// Count the confirmed text before Send, including the digest that the
  /// transfer still needs to check. Never send this estimate as a request.
  List<Map<String, Object?>> _expectedParts() {
    final sent = parts(forHost: true);
    final pending = {
      for (final file in [...refs, ...files])
        if (file.localRecording && file.reviewedWords != null)
          file.id: file.transcript!,
    };
    if (pending.isEmpty) return sent;
    for (final part in sent) {
      final note = pending[part['itemId']];
      if (note == null) continue;
      part['digest'] = note.digest;
      part['transcript'] = note.toJson();
    }
    return confirmedParts(sent).cast<Map<String, Object?>>();
  }

  /// What the host would have to take: parts, bytes of text, and bytes of the
  /// parts as one line, with room for the digest a copy adds to a file.
  ({int parts, int text, int line}) measure() {
    final sent = _expectedParts();
    final uncopied = sent
        .where((p) => p['kind'] == 'attachment' && p['digest'] == null)
        .length;
    return (
      parts: sent.length,
      // A transcript counts with the text, as in `valid_parts`.
      text: sent.fold(0, (sum, part) {
        final run = part['text'];
        final note = part['transcript'];
        return sum +
            (run is String ? utf8.encode(run).length : 0) +
            (note is Map ? utf8.encode(note['text']! as String).length : 0);
      }),
      line: utf8.encode(jsonEncode(sent)).length + 85 * uncopied,
    );
  }

  Content mapped(Ref Function(Ref) f) =>
      Content(text, marks, refs.map(f).toList(), files.map(f).toList());

  Content swapped(String id, Ref next) => mapped((r) => r.id == id ? next : r);

  /// Null when [id] is not a file that [note] belongs to.
  Content? withTranscript(String id, Transcript note) {
    final next = [
      ...refs,
      ...files,
    ].where((r) => r.id == id).firstOrNull?.withTranscript(note);
    return next == null ? null : swapped(id, next);
  }

  Content withoutTranscript(String id) =>
      mapped((r) => r.id == id ? r.withoutTranscript() : r);

  /// Files whose confirmed words would not go with the request: the file
  /// changed, was taken back or renamed, or the same copy is attached twice.
  List<Ref> get unsentTranscripts {
    if (![...refs, ...files].any((r) => r.transcript != null)) return const [];
    final sent = {
      for (final part in _expectedParts())
        if (part['transcript'] != null) part['itemId'],
    };
    return [
      for (final r in [...refs, ...files])
        if (r.transcript != null && !sent.contains(r.id)) r,
    ];
  }

  Content without(String id) {
    var index = 0;
    final removed = <int>[];
    for (var i = 0; i < text.length; i++) {
      if (text[i] == placeholder && index < refs.length) {
        if (refs[index].id == id) removed.add(i);
        index++;
      }
    }
    int shift(int position) =>
        position - removed.where((i) => i < position).length;
    return Content(
      String.fromCharCodes([
        for (var i = 0; i < text.length; i++)
          if (!removed.contains(i)) text.codeUnitAt(i),
      ]),
      mergeMarks([for (final m in marks) m.at(shift(m.start), shift(m.end))]),
      [
        for (final r in refs)
          if (r.id != id) r,
      ],
      [
        for (final r in files)
          if (r.id != id) r,
      ],
    );
  }

  /// Ordered text runs and items, in the protocol's shape. [forHost] leaves out
  /// everything the host does not accept, opens folded pastes and adds [files].
  List<Map<String, Object?>> parts({bool forHost = false}) {
    final cuts = <int>{
      0,
      text.length,
      for (final m in marks) ...[m.start, m.end],
      for (var i = 0; i < text.length; i++)
        if (text[i] == placeholder) ...[i, i + 1],
    }.where((c) => c >= 0 && c <= text.length).toList()..sort();

    final parts = <Map<String, Object?>>[];
    var ref = 0;
    String? previous;
    // Neighbouring runs that look the same are one run.
    void add(Map<String, Object?> part) {
      if (part['kind'] != 'text') {
        parts.add(part);
        previous = null;
        return;
      }
      final style = jsonEncode({...part}..remove('text'));
      if (style == previous) {
        parts.last['text'] = '${parts.last['text']}${part['text']}';
      } else {
        parts.add({...part});
      }
      previous = style;
    }

    for (var i = 0; i + 1 < cuts.length; i++) {
      final start = cuts[i];
      final run = text.substring(start, cuts[i + 1]);
      if (run == placeholder) {
        if (ref < refs.length) {
          final item = refs[ref++];
          final fold = item.fold;
          if (forHost && fold != null) {
            fold.parts(forHost: true).forEach(add);
          } else {
            add(item.toPart(forHost: forHost));
          }
        }
        continue;
      }
      final names = <String>[];
      final detailed = <Map<String, Object?>>[];
      final extra = <String, Object?>{};
      for (final m in marks) {
        if (m.start > start || start >= m.end) continue;
        if (m.name.isEmpty) {
          if (!forHost) extra.addAll(m.extra);
        } else if (m.extra.isEmpty) {
          names.add(m.name);
        } else {
          detailed.add(
            forHost
                ? {'kind': m.name, 'url': ?m.extra['url']}
                : {...m.extra, 'kind': m.name},
          );
        }
      }
      add({
        ...extra,
        'kind': 'text',
        'text': run,
        'marks': [...names..sort(), ...detailed],
      });
    }
    if (forHost) {
      for (final file in files) {
        add(file.toPart(forHost: true));
      }
    }
    return forHost
        ? confirmedParts(parts).cast<Map<String, Object?>>().toList()
        : parts;
  }
}

/// Everything about one unsent request.
class ComposerDraft {
  ComposerDraft({
    required this.draftId,
    this.revision = '0',
    this.device = '',
    this.workspace = 'local',
    this.channelId = 'general',
    this.replyTo,
    this.content = const Content(),
    this.tool,
    this.aiChoice,
    this.firstReaderOnly,
    this.outputLanguage,
    this.replyLanguage,
    this.selectionBase = 0,
    this.selectionExtent = 0,
    this.scrollOffset = 0,
    this.saveStatus = 'saved',
    this.extra = const {},
  });

  factory ComposerDraft.fromJson(Map<String, Object?> json) {
    final rest = {...json};
    final version = rest.remove('formatVersion');
    if (version != draftFormatVersion) {
      throw FormatException('Draft format $version');
    }
    try {
      final selection = rest.remove('selection') as Map?;
      return ComposerDraft(
        draftId: rest.remove('draftId')! as String,
        revision: rest.remove('revision')! as String,
        device: rest.remove('device') as String? ?? '',
        workspace: rest.remove('workspace') as String? ?? 'local',
        channelId: rest.remove('channelId')! as String,
        replyTo: (rest.remove('replyTo') as Map?)?.cast(),
        content: Content.fromParts(
          rest.remove('parts')! as List,
          rest.remove('files') as List?,
        ),
        tool: rest.remove('tool') as String?,
        aiChoice: rest.remove('aiChoice') as String?,
        firstReaderOnly: rest.remove('firstReaderOnly') as bool?,
        outputLanguage: rest.remove('outputLanguage') as String?,
        replyLanguage: rest.remove('replyLanguage') as String?,
        selectionBase: selection?['base'] as int? ?? 0,
        selectionExtent: selection?['extent'] as int? ?? 0,
        scrollOffset: (rest.remove('scrollOffset') as num? ?? 0).toDouble(),
        saveStatus: rest.remove('saveStatus') as String? ?? 'saved',
        extra: rest,
      );
    } on TypeError catch (error) {
      throw FormatException('Unreadable draft: $error');
    }
  }

  final String draftId;
  String revision;
  String device;
  String workspace;
  String channelId;

  /// `{kind: reply|branch, id}`.
  Map<String, Object?>? replyTo;
  Content content;
  String? tool;
  String? aiChoice;

  /// Only a restriction survives a restart. Null lets an older edit inherit
  /// its original request's choice. False means it was explicitly cleared.
  bool? firstReaderOnly;

  /// Language of the result, separate from the interface language.
  String? outputLanguage;

  /// Language of Sandy's replies, separate from both.
  String? replyLanguage;
  int selectionBase;
  int selectionExtent;
  double scrollOffset;
  String saveStatus;
  final Map<String, Object?> extra;

  Map<String, Object?> toJson() => {
    ...extra,
    'formatVersion': draftFormatVersion,
    'draftId': draftId,
    'revision': revision,
    'device': device,
    'workspace': workspace,
    'channelId': channelId,
    'replyTo': replyTo,
    'tool': tool,
    'aiChoice': aiChoice,
    'firstReaderOnly': ?firstReaderOnly,
    'outputLanguage': outputLanguage,
    'replyLanguage': replyLanguage,
    'selection': {'base': selectionBase, 'extent': selectionExtent},
    'scrollOffset': scrollOffset,
    'saveStatus': saveStatus,
    'parts': content.parts(),
    if (content.files.isNotEmpty)
      'files': [for (final file in content.files) file.toPart()],
  };

  /// A copy of this revision as a request; later typing cannot change it.
  Map<String, Object?> freeze({
    required String commandId,
    required String authorityGeneration,
    required String clientMessageId,
    String? pace,
    bool research = false,
  }) => {
    'protocol': {'major': 1, 'minor': 0},
    'operation': 'SubmitMessage',
    'commandId': commandId,
    'authorityGeneration': authorityGeneration,
    'channelId': channelId,
    'clientMessageId': clientMessageId,
    'draft': {'draftId': draftId, 'revision': revision},
    'replyTo': ?replyTo?['id'],
    'outputLanguage': ?outputLanguage,
    'pace': ?pace,
    if (research) 'research': true,
    // Recovery can freeze an orphaned edit before any reader is connected.
    if (firstReaderOnly == true) 'review': {'mode': 'single'},
    'parts': content.parts(forHost: true),
  };
}

/// One draft exists per scope.
class DraftScope {
  const DraftScope({
    this.workspace = 'local',
    this.channel = 'general',
    this.replyId,
    this.editId,
  }) : assert(replyId == null || editId == null);
  final String workspace;
  final String channel;
  final String? replyId;

  /// The message ID of the saved request this draft changes.
  final String? editId;

  String get key => base64Url.encode(
    utf8.encode(
      jsonEncode([workspace, channel, replyId, if (editId != null) editId]),
    ),
  );
}

class LoadedDraft {
  const LoadedDraft(this.draft, {this.preserved});
  final ComposerDraft? draft;

  /// Set when a stored file could not be read and was kept aside unchanged.
  final File? preserved;
}

/// Saved only on this device. The message is never part of a request.
class LogoSettings {
  const LogoSettings({this.motion = true, this.speed = 1, this.message = ''});

  static const maxLetters = 32;
  final bool motion;
  final double speed;
  final String message;

  // A missing or invalid display preference must not reset other settings.
  factory LogoSettings.read(Object? value) {
    if (value is! Map) return const LogoSettings();
    final speed = value['speed'];
    final message = value['message'];
    return LogoSettings(
      motion: value['motion'] != false,
      speed: speed is num && speed >= .5 && speed <= 1.5 ? speed.toDouble() : 1,
      message: message is String && message.characters.length <= maxLetters
          ? message.trim()
          : '',
    );
  }

  Map<String, Object> toJson() => {
    'motion': motion,
    'speed': speed,
    'message': message,
  };
}

/// Device preferences. The interface language never travels with a draft.
class Settings {
  Settings({
    this.language,
    this.authorityGeneration = '1',
    this.enterAddsLine = false,
    this.suggestions = true,
    this.careful = false,
    this.freeAi,
    this.logo = const LogoSettings(),
    String? deviceId,
    Map<String, Object?>? replies,
    Map<String, Object?>? editing,
    Set<String>? voiceTo,
  }) : deviceId = deviceId ?? newId(),
       replies = replies ?? {},
       editing = editing ?? {},
       voiceTo = voiceTo ?? {};

  /// Channel to the message ID of the request being changed.
  final Map<String, Object?> editing;

  /// Null follows the device.
  String? language;

  /// The one that the chat named last, for what is sent before it answers.
  String authorityGeneration;
  bool enterAddsLine;
  bool suggestions;

  /// Sandy takes its time for the next request.
  bool careful;

  /// The free route the person said yes to. Empty after "not now" or "turn
  /// off", null before they were asked.
  String? freeAi;
  LogoSettings logo;
  final String deviceId;

  /// The companies the person lets have their voice, to turn it into text.
  final Set<String> voiceTo;

  /// Channel to the reply target being written: `{id, excerpt}`.
  final Map<String, Object?> replies;
}

/// Private files in one directory, each replaced atomically.
// Writes are synchronous: drafts are small and this rules out two writes of one
// file racing each other.
class DraftStore {
  DraftStore(this.directory);
  final Directory directory;

  /// Files that could be neither read nor moved aside are never overwritten.
  final _locked = <String>{};

  /// Revoked items. No file read or written here keeps their details.
  late final _revoked = <(Object?, Object?)>{
    ...?_read(
      _revocations,
      (json) => [for (final [id, version] in json! as List) (id, version)],
    ).$1,
  };
  bool _pending = false;

  File fileFor(DraftScope scope) =>
      File('${directory.path}/draft-${scope.key}.json');
  File get _settings => File('${directory.path}/settings.json');
  File get _outbox => File('${directory.path}/outbox.json');
  File get _revocations => File('${directory.path}/revoked.json');

  LoadedDraft load(DraftScope scope) {
    final (draft, preserved) = _read(
      fileFor(scope),
      (json) => ComposerDraft.fromJson((json! as Map).cast()),
    );
    return LoadedDraft(draft, preserved: preserved);
  }

  bool save(DraftScope scope, ComposerDraft draft) =>
      _write(fileFor(scope), draft.toJson());

  /// True when the file of [scope] is gone.
  bool delete(DraftScope scope) {
    try {
      final file = fileFor(scope);
      if (file.existsSync()) file.deleteSync();
      return true;
    } on FileSystemException {
      return false;
    }
  }

  /// Requests saved here that no host has accepted. Beside the frozen request,
  /// `local` keeps what stays on the device: its parts with labels.
  List<Map<String, Object?>> outbox() {
    final all = _requests();
    _seen = (text: _listed);
    return all;
  }

  /// The list as this store last knew it. Null before it was ever read.
  ({String? text})? _seen;

  String? get _listed =>
      _outbox.existsSync() ? _outbox.readAsStringSync() : null;

  List<Map<String, Object?>> _requests() =>
      _read(
        _outbox,
        (json) => [
          for (final item in json! as List)
            (item as Map).cast<String, Object?>(),
        ],
      ).$1 ??
      [];

  /// False also when another copy of the app changed the list since it was
  /// read, so that neither erases what the other saved.
  bool saveOutbox(List<Map<String, Object?>> all) {
    try {
      final seen = _seen;
      if (seen != null && seen.text != _listed) return false;
      if (!_write(_outbox, all)) return false;
      _seen = (text: _listed);
      return true;
    } on FileSystemException {
      return false;
    }
  }

  /// Whether this stored revision was already sent. A crash can leave the draft
  /// file behind after its request reached the outbox. Later edits are new work.
  bool alreadySent(ComposerDraft draft) => _requests().any((request) {
    final sent = request['draft'];
    if (sent is! Map || sent['draftId'] != draft.draftId) return false;
    final revision = int.tryParse('${sent['revision']}');
    final stored = int.tryParse(draft.revision);
    return revision != null && stored != null && stored <= revision;
  });

  Settings settings() =>
      _read(_settings, (json) {
        final map = json! as Map;
        return Settings(
          language: map['language'] as String?,
          authorityGeneration: map['authorityGeneration'] as String? ?? '1',
          enterAddsLine: map['enterAddsLine'] as bool? ?? false,
          suggestions: map['suggestions'] as bool? ?? true,
          careful: map['careful'] as bool? ?? false,
          freeAi: map['freeAi'] as String?,
          logo: LogoSettings.read(map['logo']),
          deviceId: map['deviceId'] as String?,
          replies: (map['replies'] as Map?)?.cast(),
          editing: (map['editing'] as Map?)?.cast(),
          voiceTo: (map['voiceTo'] as List?)?.cast<String>().toSet(),
        );
      }).$1 ??
      Settings();

  bool saveSettings(Settings settings) => _write(_settings, {
    'language': settings.language,
    'authorityGeneration': settings.authorityGeneration,
    'enterAddsLine': settings.enterAddsLine,
    'suggestions': settings.suggestions,
    'careful': settings.careful,
    'freeAi': settings.freeAi,
    'logo': settings.logo.toJson(),
    'deviceId': settings.deviceId,
    'replies': settings.replies,
    'editing': settings.editing,
    'voiceTo': [...settings.voiceTo],
  });

  /// A revocation is not on disk everywhere yet.
  bool get pending => _pending;

  /// Taken back and not given again.
  bool revoked(String id, String version) => _revoked.contains((id, version));

  /// The item may be used again. What was taken out of the files stays out.
  bool grant(String id, String version) {
    if (!_revoked.remove((id, version))) return true;
    _pending = true;
    return retry();
  }

  /// Takes the details of an item out of every stored file, drafts that are
  /// not open included. False when a file could not be written; [retry]
  /// finishes it.
  bool revoke(String id, String version) {
    _revoked.add((id, version));
    _pending = true;
    return retry();
  }

  bool retry() {
    if (!_pending) return true;
    var done = write(
      _revocations,
      jsonEncode([
        for (final (id, version) in _revoked) [id, version],
      ]),
    );
    final stored = [
      _outbox,
      if (directory.existsSync())
        for (final file in directory.listSync().whereType<File>())
          if (file.uri.pathSegments.last.startsWith('draft-') &&
              file.path.endsWith('.json'))
            file,
    ];
    for (final file in stored) {
      try {
        if (!file.existsSync()) continue;
        final text = file.readAsStringSync();
        final next = jsonEncode(_forget(jsonDecode(text)));
        if (next == text) continue;
        final known = file.path == _outbox.path && _seen?.text == text;
        if (!write(file, next)) {
          done = false;
        } else if (known) {
          _seen = (text: next);
        }
      } on FormatException {
        // Set aside unchanged when it is next opened.
      } on FileSystemException {
        done = false;
      }
    }
    _pending = !done;
    return done;
  }

  Object? _forget(Object? json) {
    if (_revoked.isEmpty) return json;
    return switch (json) {
      List() => [for (final item in json) _forget(item)],
      {'kind': 'attachment' || 'reference' || 'paste'}
          when _revoked.contains((
            json['itemId'] ?? json['id'],
            json['version'],
          )) =>
        Ref.fromPart(json.cast()).revoked().toPart(),
      Map() => {
        for (final MapEntry(:key, :value) in json.entries)
          key as String: _forget(value),
      },
      _ => json,
    };
  }

  (T?, File?) _read<T>(File file, T Function(Object?) decode) {
    if (!file.existsSync()) return (null, null);
    try {
      var json = jsonDecode(utf8.decode(file.readAsBytesSync()));
      // The list of revocations is read while it is being built.
      if (file.path != _revocations.path) json = _forget(json);
      return (decode(json), null);
    } catch (_) {
      // Any failure to convert keeps the original bytes under a new name.
      return (null, _preserve(file));
    }
  }

  File? _preserve(File file) {
    var n = 1;
    while (File('${file.path}.preserved-$n').existsSync()) {
      n++;
    }
    try {
      return file.renameSync('${file.path}.preserved-$n');
    } on FileSystemException {
      _locked.add(file.path);
      return file;
    }
  }

  bool _write(File file, Object? json) {
    final written = write(file, jsonEncode(_forget(json)));
    // The disk takes writes again.
    if (written) retry();
    return written;
  }

  @protected
  bool write(File file, String text) {
    if (_locked.contains(file.path)) return false;
    try {
      directory.createSync(recursive: true);
      final temp = File('${file.path}.tmp')
        ..writeAsStringSync(text, flush: true);
      temp.renameSync(file.path);
      return true;
    } on FileSystemException {
      return false;
    }
  }
}
