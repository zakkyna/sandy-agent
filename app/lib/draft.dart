/// The private draft on this device: its model and where it is kept.
library;

import 'dart:convert';
import 'dart:io';
import 'dart:math';

/// Stands in the draft text for one attachment or reference, so the caret can
/// never be inside it.
const placeholder = '\uFFFC';

/// Version of the stored draft, independent of the editor widget.
const draftFormatVersion = 1;

final _random = Random.secure();

String newId() => List.generate(
  16,
  (_) => _random.nextInt(256).toRadixString(16).padLeft(2, '0'),
).join();

/// An attached item or a deliberately picked skill, result or other source.
/// Identity is [kind], [id] and [version], never the visible label.
class Ref {
  const Ref({
    required this.kind,
    required this.id,
    required this.version,
    this.label = '',
    this.refKind,
    this.digest,
    this.state = 'attached',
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
  const Ref.reference(String refKind, String id, String version, String label)
    : this(
        kind: 'reference',
        refKind: refKind,
        id: id,
        version: version,
        label: label,
      );

  /// `attachment` or `reference`.
  final String kind;

  /// For a reference: skill, result and so on.
  final String? refKind;
  final String id;
  final String version;
  final String label;
  final String? digest;
  final String state;

  /// Fields from a newer client, kept aside.
  final Map<String, Object?> extra;

  bool get unavailable => state == 'unavailable';

  Ref renamed(String label) => Ref(
    kind: kind,
    id: id,
    version: version,
    label: label,
    refKind: refKind,
    digest: digest,
    state: state,
    extra: extra,
  );

  /// Keeps identity only. A revoked source's name and digest are forgotten.
  Ref revoked() => Ref(
    kind: kind,
    id: id,
    version: version,
    refKind: refKind,
    state: 'unavailable',
  );

  factory Ref.fromPart(Map<String, Object?> part) {
    final rest = {...part};
    final kind = rest.remove('kind')! as String;
    final attachment = kind == 'attachment';
    return Ref(
      kind: kind,
      id: rest.remove(attachment ? 'itemId' : 'id')! as String,
      version: rest.remove('version')! as String,
      label: rest.remove(attachment ? 'name' : 'label') as String? ?? '',
      refKind: attachment ? null : rest.remove('refKind')! as String,
      digest: rest.remove('digest') as String?,
      state: rest.remove('state') as String? ?? 'attached',
      extra: rest,
    );
  }

  Map<String, Object?> toPart({bool forHost = false}) {
    final attachment = kind == 'attachment';
    return {
      if (!forHost) ...extra,
      'kind': kind,
      'refKind': ?refKind,
      attachment ? 'itemId' : 'id': id,
      if (!unavailable) attachment ? 'name' : 'label': label,
      'version': version,
      'digest': ?digest,
      if (!forHost && state != 'attached') 'state': state,
    };
  }
}

/// A formatted range. [extra] carries run fields such as a link's `href`; an
/// empty [name] holds fields from a newer client on unmarked text.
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
/// `refs[n]`.
class Content {
  const Content([this.text = '', this.marks = const [], this.refs = const []]);

  factory Content.fromParts(List<Object?> parts) {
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
          final names = (map['marks']! as List).cast<String>();
          for (final name in names) {
            marks.add(
              Mark(name, start, end, name == 'link' ? extra : const {}),
            );
          }
          if (extra.isNotEmpty && !names.contains('link')) {
            marks.add(Mark('', start, end, extra));
          }
          text.write(run);
        case 'attachment' || 'reference':
          refs.add(Ref.fromPart(map));
          text.write(placeholder);
        default:
          throw FormatException('Unknown part ${map['kind']}');
      }
    }
    return Content(text.toString(), mergeMarks(marks), refs);
  }

  final String text;
  final List<Mark> marks;
  final List<Ref> refs;

  bool get isEmpty => text.trim().isEmpty;

  /// Ordered text runs and items, in the protocol's shape. [forHost] leaves out
  /// everything the host does not accept.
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
    for (var i = 0; i + 1 < cuts.length; i++) {
      final start = cuts[i];
      final run = text.substring(start, cuts[i + 1]);
      if (run == placeholder) {
        if (ref < refs.length) {
          parts.add(refs[ref++].toPart(forHost: forHost));
        }
        previous = null;
        continue;
      }
      final covering = marks.where((m) => m.start <= start && start < m.end);
      final names = [
        for (final m in covering)
          if (m.name.isNotEmpty) m.name,
      ]..sort();
      final extra = <String, Object?>{for (final m in covering) ...m.extra};
      if (forHost) extra.removeWhere((key, _) => key != 'href');
      final style = jsonEncode([names, extra]);
      if (style == previous) {
        parts.last['text'] = '${parts.last['text']}$run';
      } else {
        parts.add({...extra, 'kind': 'text', 'text': run, 'marks': names});
      }
      previous = style;
    }
    return parts;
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
        content: Content.fromParts(rest.remove('parts')! as List),
        tool: rest.remove('tool') as String?,
        aiChoice: rest.remove('aiChoice') as String?,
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
    'outputLanguage': outputLanguage,
    'replyLanguage': replyLanguage,
    'selection': {'base': selectionBase, 'extent': selectionExtent},
    'scrollOffset': scrollOffset,
    'saveStatus': saveStatus,
    'parts': content.parts(),
  };

  /// A copy of this revision as a request; later typing cannot change it.
  Map<String, Object?> freeze({
    required String commandId,
    required String authorityGeneration,
    required String clientMessageId,
  }) => {
    'protocol': {'major': 1, 'minor': 0},
    'operation': 'SubmitMessage',
    'commandId': commandId,
    'authorityGeneration': authorityGeneration,
    'channelId': channelId,
    'clientMessageId': clientMessageId,
    'draft': {'draftId': draftId, 'revision': revision},
    if (replyTo != null) 'replyTo': {...replyTo!},
    'outputLanguage': ?outputLanguage,
    'parts': content.parts(forHost: true),
  };
}

/// One draft exists per scope.
class DraftScope {
  const DraftScope({
    this.workspace = 'local',
    this.channel = 'general',
    this.replyId,
  });
  final String workspace;
  final String channel;
  final String? replyId;

  String get key =>
      base64Url.encode(utf8.encode(jsonEncode([workspace, channel, replyId])));
}

class LoadedDraft {
  const LoadedDraft(this.draft, {this.preserved});
  final ComposerDraft? draft;

  /// Set when a stored file could not be read and was kept aside unchanged.
  final File? preserved;
}

/// Device preferences. The interface language never travels with a draft.
class Settings {
  Settings({
    this.language,
    this.enterAddsLine = false,
    String? deviceId,
    Map<String, Object?>? replies,
  }) : deviceId = deviceId ?? newId(),
       replies = replies ?? {};

  /// Null follows the device.
  String? language;
  bool enterAddsLine;
  final String deviceId;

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

  File fileFor(DraftScope scope) =>
      File('${directory.path}/draft-${scope.key}.json');
  File get _settings => File('${directory.path}/settings.json');
  File get _outbox => File('${directory.path}/outbox.json');

  LoadedDraft load(DraftScope scope) {
    final (draft, preserved) = _read(
      fileFor(scope),
      (json) => ComposerDraft.fromJson((json! as Map).cast()),
    );
    return LoadedDraft(draft, preserved: preserved);
  }

  bool save(DraftScope scope, ComposerDraft draft) =>
      _write(fileFor(scope), draft.toJson());

  /// Requests saved here that no host has accepted.
  List<Map<String, Object?>> outbox() =>
      _read(
        _outbox,
        (json) => [
          for (final item in json! as List)
            (item as Map).cast<String, Object?>(),
        ],
      ).$1 ??
      [];

  bool addToOutbox(Map<String, Object?> frozen) =>
      _write(_outbox, [...outbox(), frozen]);

  /// Whether this stored revision was already sent. A crash can leave the draft
  /// file behind after its request reached the outbox. Later edits are new work.
  bool alreadySent(ComposerDraft draft) => outbox().any((request) {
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
          enterAddsLine: map['enterAddsLine'] as bool? ?? false,
          deviceId: map['deviceId'] as String?,
          replies: (map['replies'] as Map?)?.cast(),
        );
      }).$1 ??
      Settings();

  bool saveSettings(Settings settings) => _write(_settings, {
    'language': settings.language,
    'enterAddsLine': settings.enterAddsLine,
    'deviceId': settings.deviceId,
    'replies': settings.replies,
  });

  (T?, File?) _read<T>(File file, T Function(Object?) decode) {
    if (!file.existsSync()) return (null, null);
    try {
      return (decode(jsonDecode(utf8.decode(file.readAsBytesSync()))), null);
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
    if (_locked.contains(file.path)) return false;
    try {
      directory.createSync(recursive: true);
      final temp = File('${file.path}.tmp')
        ..writeAsStringSync(jsonEncode(json), flush: true);
      temp.renameSync(file.path);
      return true;
    } on FileSystemException {
      return false;
    }
  }
}
