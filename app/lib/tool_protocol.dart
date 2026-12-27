part of 'client.dart';

/// One file the person selected for this particular request.
class ToolInput {
  const ToolInput._(this.name, this.size, this.mediaType, this.digest);
  final String name, mediaType, digest;
  final int size;
}

/// A closed form of approval. Only a free, local capability with no network
/// and access restricted to the explicitly selected files is readable.
class ToolQuestion extends PendingQuestion {
  const ToolQuestion._(
    super.questionId, {
    required this.toolId,
    required this.name,
    required this.publisher,
    required this.source,
    required this.license,
    required this.version,
    required this.digest,
    required this.size,
    required this.purpose,
    required this.accepts,
    required this.produces,
    required this.files,
    required this.output,
    required this.expiresAt,
    required this.identity,
  });
  final String toolId, name, publisher, source, license, version, digest;
  final String purpose, output;
  final List<String> accepts, produces;
  final List<ToolInput> files;
  final int size;
  final DateTime expiresAt;

  /// A changed preview cannot inherit an earlier card's pending press.
  final String identity;
  bool expired(DateTime now) => !now.isBefore(expiresAt);
}

enum ToolStatus { ready, declined, canceled, unavailable, uncertain, removed }

/// This record describes the setup, never the success of the person's job.
class ToolSetup {
  const ToolSetup._(
    this.messageId,
    this.workId,
    this.questionId,
    this.toolId,
    this.name,
    this.version,
    this.digest,
    this.status,
  );
  final String messageId, workId, questionId, toolId, name, version, digest;
  final ToolStatus status;
  bool get canRemove => switch (status) {
    ToolStatus.ready || ToolStatus.unavailable || ToolStatus.uncertain => true,
    _ => false,
  };
}

Map<String, Object?> removeTool({
  required String commandId,
  required String authorityGeneration,
  required ToolSetup setup,
}) => {
  'protocol': {'major': 1, 'minor': 0},
  'operation': 'RemoveTool',
  'commandId': commandId,
  'authorityGeneration': authorityGeneration,
  'questionId': setup.questionId,
  'toolId': setup.toolId,
  'digest': setup.digest,
};

/// Acknowledges a command about one existing job. Only a refreshed chat can
/// confirm which release is ready or removed.
class AppliedReply extends HostReply {
  const AppliedReply(this.commandId, this.workId);
  final String commandId, workId;
  @override
  bool get operationEnabled => true;
}

Never _unreadableTool() => throw const FormatException('private tool');

String _toolMatch(Object? value, String pattern) =>
    value is String && RegExp(pattern).hasMatch(value)
    ? value
    : _unreadableTool();

String _toolIdField(Object? value) => _toolMatch(value, r'^[!-~]{1,128}$');
String _toolName(Object? value) => _toolMatch(value, r'^[a-z0-9-]{1,64}$');
String _toolVersion(Object? value) =>
    _toolMatch(value, r'^\d{1,9}\.\d{1,9}\.\d{1,9}$');
String _toolDigest(Object? value) =>
    _toolMatch(value, r'^sha256:[a-f0-9]{64}$');

// Same controls, invisible characters and direction overrides as the host.
final _toolHidden = RegExp(
  r'[\x00-\x1f\x7f-\x9f\u00ad\u034f\u061c\u115f\u1160\u17b4\u17b5'
  r'\u180b-\u180f\u200b-\u200f\u2028-\u202e\u2060-\u206f\u2800\u3164'
  r'\ud800-\udfff\ufe00-\ufe0f\ufeff\uffa0\ufff0-\ufffb'
  r'\u{1bca0}-\u{1bca3}\u{1d173}-\u{1d17a}\u{e0000}-\u{e0fff}]',
  unicode: true,
);

String _toolLabel(Object? value) {
  final label = _as<String>(value);
  if (label.trim().isEmpty ||
      utf8.encode(label).length > 240 ||
      _toolHidden.hasMatch(label)) {
    _unreadableTool();
  }
  return label;
}

List<String> _toolTypes(Object? values) {
  final types = _strings(values);
  final mime = RegExp(r'^[a-z0-9.+-]{1,100}/[a-z0-9.+-]{1,100}$');
  if (types.isEmpty || types.length > 16 || !types.every(mime.hasMatch)) {
    _unreadableTool();
  }
  return List.unmodifiable(types);
}

ToolQuestion _toolQuestion(Map<Object?, Object?> item) {
  final id = _toolName(item['toolId']);
  final version = _toolVersion(item['version']);
  final source = _toolLabel(item['source']);
  final registry = _toolName(source.split(':').first);
  final size = _as<int>(item['size']);
  final deadline = _as<int>(item['expiresAt']);
  final output = _toolLabel(item['output']);
  final accepts = _toolTypes(item['accepts']);
  // Require every field and reject unknown effects this client cannot show.
  if (item.length != 20 ||
      item['computer'] != 'local' ||
      item['network'] != false ||
      item['access'] != 'selected_files' ||
      _as<int>(item['cost']) != 0 ||
      source != '$registry:$id@$version' ||
      size <= 0 ||
      size > 4 * 1024 * 1024 ||
      deadline <= 0 ||
      deadline > 8640000000000000 ||
      utf8.encode(output).length > 200 ||
      output != output.trim() ||
      output.startsWith('.') ||
      output.contains(RegExp(r'[/\\:]')) ||
      !output.contains('.')) {
    _unreadableTool();
  }
  final inputs = _as<List<Object?>>(item['files']);
  if (inputs.isEmpty || inputs.length > 10) _unreadableTool();
  final files = <ToolInput>[];
  final seen = <String>{};
  var remaining = 8 * 1024 * 1024;
  for (final value in inputs) {
    final file = _as<Map<Object?, Object?>>(value);
    final name = _toolLabel(file['name']);
    final media = _as<String>(file['mediaType']);
    final bytes = _as<int>(file['size']);
    if (file.length != 4 ||
        name == '.' ||
        name == '..' ||
        name.contains(RegExp(r'[/\\]')) ||
        !seen.add(name.toLowerCase()) ||
        !accepts.contains(media) ||
        bytes < 0 ||
        bytes > remaining) {
      _unreadableTool();
    }
    remaining -= bytes;
    files.add(ToolInput._(name, bytes, media, _toolDigest(file['digest'])));
  }
  return ToolQuestion._(
    _toolIdField(item['questionId']),
    toolId: id,
    name: _toolLabel(item['name']),
    publisher: _toolLabel(item['publisher']),
    license: _toolLabel(item['license']),
    source: source,
    version: version,
    digest: _toolDigest(item['digest']),
    size: size,
    purpose: _toolLabel(item['purpose']),
    accepts: accepts,
    produces: _toolTypes(item['produces']),
    files: List.unmodifiable(files),
    output: output,
    expiresAt: DateTime.fromMillisecondsSinceEpoch(deadline),
    identity: jsonEncode(item),
  );
}

List<ToolSetup> _toolSetups(Map<Object?, Object?> chat, List<ChatEntry> turns) {
  final records = chat.containsKey('toolSetups')
      ? _as<List<Object?>>(chat['toolSetups'])
      : const [];
  if (records.isEmpty &&
      !turns.any(
        (turn) => turn.work?.questions.any((q) => q is ToolQuestion) ?? false,
      )) {
    return const [];
  }
  _toolIdField(chat['authorityGeneration']);
  if (chat['channelId'] != 'general') _unreadableTool();
  final messages = <String, WorkItem?>{};
  final questions = <String>{};
  for (final turn in turns) {
    if (messages.containsKey(turn.messageId)) _unreadableTool();
    messages[turn.messageId] = turn.work;
    if (turn.work case final work?) {
      for (final asked in work.questions) {
        if (!questions.add(asked.questionId)) _unreadableTool();
        if (asked is ToolQuestion) {
          _toolIdField(work.revision);
          _toolIdField(work.workId);
          if (work.state != 'needs_permission' || work.questions.length != 1) {
            _unreadableTool();
          }
        }
      }
    }
  }
  final setups = <ToolSetup>[];
  final recorded = <String>{};
  for (final value in records) {
    final record = _as<Map<Object?, Object?>>(value);
    final message = _toolIdField(record['messageId']);
    final question = _toolIdField(record['questionId']);
    final status = ToolStatus.values.asNameMap()[record['status']];
    final work = messages[message];
    if (record.length != 7 ||
        work == null ||
        !recorded.add(message) ||
        work.questions.any((question) => question is ToolQuestion) ||
        status == null ||
        !questions.add(question)) {
      _unreadableTool();
    }
    setups.add(
      ToolSetup._(
        message,
        _toolIdField(work.workId),
        question,
        _toolName(record['toolId']),
        _toolLabel(record['name']),
        _toolVersion(record['version']),
        _toolDigest(record['digest']),
        status,
      ),
    );
  }
  return List.unmodifiable(setups);
}
