/// Words a person confirmed for one copy of a voice note. They are file
/// contents for the host to read, never permission to use a recognizer.
///
/// The checks mirror `Transcript::matches` in crates/core/src/protocol_input.rs
/// and `valid_parts` in crates/core/src/protocol.rs. Where Dart and Rust differ
/// on what blank text is, this side refuses more, never less.
library;

import 'dart:convert';

/// Bytes of text in one transcript.
const maxTranscriptBytes = 16 * 1024;

const _languages = {'en', 'id'};
const _voiceExtensions = {'wav', 'm4a', 'mp3', 'aac', 'caf', 'aif', 'aiff'};
final _digest = RegExp(r'^sha256:[0-9a-f]{64}$');

/// `voice_note` in Rust: the extension decides, case aside.
bool isVoiceNote(String name) {
  final dot = name.lastIndexOf('.');
  return dot >= 0 &&
      _voiceExtensions.contains(name.substring(dot + 1).toLowerCase());
}

/// `valid_id` in Rust: 1 to 128 printable ASCII characters.
bool _validId(String id) =>
    id.isNotEmpty &&
    id.length <= 128 &&
    id.codeUnits.every((c) => c >= 0x21 && c <= 0x7e);

class Transcript {
  const Transcript({
    required this.itemId,
    required this.version,
    required this.digest,
    required this.language,
    required this.text,
  });

  /// Null unless [json] has exactly these five text fields, as the host
  /// refuses any other field. A transcript from a newer client stays aside.
  static Transcript? tryParse(Object? json) {
    if (json is! Map || json.length != 5) return null;
    final [id, version, digest, language, text] = [
      for (final key in const [
        'itemId',
        'version',
        'digest',
        'language',
        'text',
      ])
        json[key],
    ];
    return id is String &&
            version is String &&
            digest is String &&
            language is String &&
            text is String
        ? Transcript(
            itemId: id,
            version: version,
            digest: digest,
            language: language,
            text: text,
          )
        : null;
  }

  final String itemId;
  final String version;
  final String digest;

  /// `en` or `id`.
  final String language;
  final String text;

  Map<String, Object?> toJson() => {
    'itemId': itemId,
    'version': version,
    'digest': digest,
    'language': language,
    'text': text,
  };

  /// Whether the host takes these words for the attachment with these fields.
  bool matches({
    required String itemId,
    required String version,
    required String digest,
    required String name,
  }) =>
      this.itemId == itemId &&
      this.version == version &&
      this.digest == digest &&
      [itemId, version, digest].every(_validId) &&
      _digest.hasMatch(digest) &&
      isVoiceNote(name) &&
      _languages.contains(language) &&
      text.trim().isNotEmpty &&
      !text.contains('\u0000') &&
      // A lone surrogate cannot be sent as text.
      !text.runes.any((r) => r >= 0xD800 && r <= 0xDFFF) &&
      utf8.encode(text).length <= maxTranscriptBytes;

  @override
  bool operator ==(Object other) =>
      other is Transcript &&
      other.itemId == itemId &&
      other.version == version &&
      other.digest == digest &&
      other.language == language &&
      other.text == text;
  @override
  int get hashCode => Object.hash(itemId, version, digest, language, text);
}

/// [parts] as they would go to the host, keeping a `transcript` only on an
/// attachment that it belongs to, whatever was written there. A shared name and
/// digest has no transcript, as the host refuses two copies of it.
List<Object?> confirmedParts(List<Object?> parts) {
  bool belongs(Map part) {
    final note = Transcript.tryParse(part['transcript']);
    final item = part['itemId'];
    final version = part['version'];
    final digest = part['digest'];
    final name = part['name'];
    return part['kind'] == 'attachment' &&
        note != null &&
        item is String &&
        version is String &&
        digest is String &&
        name is String &&
        note.matches(
          itemId: item,
          version: version,
          digest: digest,
          name: name,
        ) &&
        parts
                .where(
                  (o) =>
                      o is Map &&
                      o['kind'] == 'attachment' &&
                      o['name'] == name &&
                      o['digest'] == digest,
                )
                .length ==
            1;
  }

  return [
    for (final part in parts)
      if (part is Map && part.containsKey('transcript') && !belongs(part))
        <String, Object?>{...part.cast<String, Object?>()}..remove('transcript')
      else
        part,
  ];
}
