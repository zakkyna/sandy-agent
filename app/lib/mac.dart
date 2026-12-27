/// The ports only a Mac fills. The Swift side is macos/Runner/SandyMac.swift.
library;

import 'dart:io';

import 'package:flutter/services.dart';

import 'computer.dart';
import 'ports.dart';
import 'transcript.dart';

const _mac = MethodChannel('sandy/mac');

IncomingFile _file(Object? map) {
  final file = map! as Map;
  return IncomingFile(
    file['name'] as String,
    file['size'] as int,
    file['path'] as String,
  );
}

List<IncomingFile> _files(Object? list) => [
  for (final map in list as List? ?? const []) _file(map),
];

/// Makes [inbox] the private folder for files that have no place of their own,
/// and removes those no file in [drafts] speaks of: no draft or waiting request
/// can ask for them again.
Future<void> openInbox(Directory inbox, Directory drafts) async {
  inbox.createSync(recursive: true);
  Process.runSync('/bin/chmod', ['700', inbox.path]);
  tidyInbox(inbox, drafts);
  await _mac.invokeMethod<void>('inbox', inbox.path);
}

/// Removes the copies in [inbox] that no file in [drafts] speaks of. With
/// [handles] only theirs: a copy just being made is named nowhere yet.
void tidyInbox(Directory inbox, Directory drafts, [List<String>? handles]) {
  try {
    final kept = [
      if (drafts.existsSync())
        for (final file in drafts.listSync(recursive: true).whereType<File>())
          String.fromCharCodes(file.readAsBytesSync()),
    ];
    for (final entry in inbox.listSync()) {
      // The name of each folder in the inbox is used once.
      final name = entry.uri.pathSegments.lastWhere((part) => part.isNotEmpty);
      if (handles != null && !handles.any((h) => h.contains('/$name/'))) {
        continue;
      }
      if (!kept.any((text) => text.contains(name))) {
        entry.deleteSync(recursive: true);
      }
    }
  } on FileSystemException {
    // What cannot be checked stays.
  }
}

/// The file window, and files dropped on the app's window.
class MacFiles extends LocalFiles {
  MacFiles();
  late final Stream<Map<Object?, Object?>> _news = const EventChannel(
    'sandy/drops',
  ).receiveBroadcastStream().cast<Map<Object?, Object?>>();

  @override
  Stream<List<IncomingFile>> get drops => _news
      .where((news) => news.containsKey('files'))
      .map((news) => _files(news['files']));

  @override
  Stream<int> get over => _news
      .where((news) => news.containsKey('over'))
      .map((news) => news['over']! as int);

  @override
  Stream<int> get leftOut => _news
      .where((news) => news.containsKey('left'))
      .map((news) => news['left']! as int);
}

/// Quick Look's picture of the first page.
class MacPreviewer implements Previewer {
  const MacPreviewer();

  @override
  Future<Preview?> preview(IncomingFile file) async {
    final made = await _mac.invokeMapMethod<String, Object?>(
      'preview',
      file.handle,
    );
    if (made == null) return null;
    return Preview(made['picture']! as Uint8List, pages: made['pages'] as int?);
  }
}

/// Files, words and pictures on the Mac's clipboard.
class MacClipboard implements ClipboardPort {
  const MacClipboard();

  @override
  Future<PasteData?> read() async {
    final held = await _mac.invokeMapMethod<String, Object?>('clipboard');
    if (held == null) return null;
    return PasteData(
      text: held['text'] as String?,
      html: held['html'] as String?,
      files: _files(held['files']),
    );
  }
}

/// Dictation and a picture of the screen.
class MacCapture implements Capture {
  MacCapture();
  late final Stream<Map<Object?, Object?>> _news = const EventChannel(
    'sandy/capture',
  ).receiveBroadcastStream().cast<Map<Object?, Object?>>();

  @override
  Set<CaptureKind> get kinds => const {
    CaptureKind.dictation,
    CaptureKind.screen,
  };

  @override
  Stream<CaptureState> get states => _news
      .where((news) => news.containsKey('phase'))
      .map(
        (news) => CaptureState(
          CaptureKind.values.byName(news['kind']! as String),
          CapturePhase.values.byName(news['phase']! as String),
          transcript: news['transcript'] as String? ?? '',
          settled: news['settled'] as int?,
          files: _files(news['files']),
          failed: news['failed'] == true,
        ),
      );

  @override
  Stream<double> get levels => _news
      .where((news) => news.containsKey('level'))
      .map((news) => (news['level']! as num).toDouble());

  @override
  Future<String?> listener(String language) =>
      _mac.invokeMethod<String>('listener', language);

  /// The language the next dictation may be sent away in.
  String? _allowed;

  @override
  void allowListener(String language) => _allowed = language;

  @override
  void start(CaptureKind kind, {String language = 'en'}) {
    final allowed = _allowed;
    _allowed = null;
    if (kind == CaptureKind.dictation) {
      _mac.invokeMethod<void>(
        'dictate',
        allowed == language
            ? {'language': language, 'allowApple': true}
            : language,
      );
    } else if (kind == CaptureKind.screen) {
      _mac.invokeMethod<void>('screen');
    }
  }

  @override
  void pause() => _mac.invokeMethod<void>('pause');

  @override
  void resume() => _mac.invokeMethod<void>('resume');

  @override
  void finish() => _mac.invokeMethod<void>('finish');

  @override
  void cancel() => _mac.invokeMethod<void>('cancel');
}

/// Speech recognition on this Mac only. It asks the system for permission
/// itself, when a person starts a transcription, never earlier.
class MacTranscriber implements Transcriber {
  const MacTranscriber();

  @override
  Future<Transcribed> transcribe({
    required Uint8List bytes,
    required String name,
    required String itemId,
    required String version,
    required String digest,
    required String language,
  }) async {
    try {
      final answer = await _mac.invokeMapMethod<String, Object?>('transcribe', {
        'bytes': bytes,
        'name': name,
        'itemId': itemId,
        'version': version,
        'digest': digest,
        'language': language,
      });
      final status = answer?['status'];
      if (status == 'ok') {
        final words = Transcript.tryParse(answer!['transcript']);
        if (words != null) return Transcribed.words(words);
      }
      return Transcribed.failed(
        TranscribeProblem.values.asNameMap()[status] ??
            TranscribeProblem.unavailable,
      );
    } on PlatformException {
      return const Transcribed.failed(TranscribeProblem.unavailable);
    }
  }

  @override
  void cancel() => _mac.invokeMethod<void>('cancelTranscription');
}

class MacClock implements ClockPort {
  const MacClock();
  @override
  Future<void> stay(bool on) => _mac.invokeMethod<void>('stay', on);

  @override
  Future<void> askNews() => _mac.invokeMethod<void>('askNews');

  @override
  Future<void> news(String title, String text) =>
      _mac.invokeMethod<void>('news', {'title': title, 'text': text});

  @override
  Future<bool> opensAtStart() async =>
      await _mac.invokeMethod<bool>('opensAtStart') ?? false;

  @override
  Future<bool> openAtStart(bool on) async =>
      await _mac.invokeMethod<bool>('openAtStart', on) ?? false;
}

/// A [Sharer].
Future<void> shareOnMac(Rect at, {String? text, String? path}) =>
    _mac.invokeMethod<void>('share', {
      'text': text,
      'path': path,
      'at': [at.left, at.top, at.width, at.height],
    });
