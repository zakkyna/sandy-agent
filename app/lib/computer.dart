/// What this computer does for the screen: files are picked here, copied to the
/// work program and opened here.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:file_selector/file_selector.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'client.dart';
import 'ports.dart';

/// The most one message to the program carries.
const _pieceBytes = 32768;

/// The largest file the program takes.
const _largestFile = 20 * 1024 * 1024;

/// The file window of this computer.
class LocalFiles implements FileSource {
  const LocalFiles({this.pick = openFiles});

  /// The system's window for choosing files.
  final Future<List<XFile>> Function({
    List<XTypeGroup> acceptedTypeGroups,
    String? initialDirectory,
  })
  pick;

  @override
  Future<List<IncomingFile>> browse({bool pictures = false}) async {
    final home = Platform.environment['HOME'];
    final chosen = await pick(
      acceptedTypeGroups: [
        if (pictures)
          const XTypeGroup(uniformTypeIdentifiers: ['public.image']),
      ],
      initialDirectory: pictures && home != null ? '$home/Pictures' : null,
    );
    return [
      for (final file in chosen)
        IncomingFile(file.name, await file.length(), file.path),
    ];
  }

  @override
  Stream<List<IncomingFile>> get drops => const Stream.empty();

  @override
  Stream<int> get over => const Stream.empty();

  @override
  Stream<int> get leftOut => const Stream.empty();
}

/// Local review of a picked recording, without staging it on the host.
Future<Uint8List?> readRecording(String path, int length) async {
  if (length <= 0 || length > _largestFile) return null;
  try {
    if (await FileSystemEntity.type(path, followLinks: false) !=
        FileSystemEntityType.file) {
      return null;
    }
    final bytes = BytesBuilder(copy: false);
    await for (final chunk in File(path).openRead(0, length + 1)) {
      bytes.add(chunk);
    }
    return bytes.length == length ? bytes.takeBytes() : null;
  } on FileSystemException {
    return null;
  }
}

/// Copies attached files to the work program.
class HostTransfer implements Transfer {
  HostTransfer(this.host, {this.authority = _first});
  final HostClient host;

  /// The one that the chat named last. See [ChatReply.authorityGeneration].
  final String Function() authority;
  static String _first() => '1';
  final _updates = StreamController<TransferUpdate>.broadcast();
  final _wanted = <String>{};

  /// Another one after a restore, because the files it had are not there now.
  @override
  String get computer =>
      authority() == '1' ? thisComputer : '$thisComputer:${authority()}';

  @override
  Stream<TransferUpdate> get updates => _updates.stream;

  @override
  void start(String attempt, IncomingFile file) {
    _wanted.add(attempt);
    _copy(attempt, file);
  }

  @override
  void cancel(String attempt) => _wanted.remove(attempt);

  Future<void> _copy(String attempt, IncomingFile file) async {
    void tell(
      String state, {
      double progress = 0,
      String? digest,
      String? detail,
    }) {
      if (!_wanted.contains(attempt)) return;
      _updates.add(
        TransferUpdate(
          attempt,
          state,
          progress: progress,
          digest: digest,
          detail: detail,
        ),
      );
    }

    final generation = authority();
    final source = File(file.handle);
    final Uint8List bytes;
    try {
      if (await source.length() > _largestFile) {
        return tell('failed', detail: 'tooLarge');
      }
      bytes = await source.readAsBytes();
    } on FileSystemException {
      return tell('failed', detail: 'missing');
    }
    if (bytes.length != file.size) return tell('failed', detail: 'changed');
    if (bytes.isEmpty) return tell('failed', detail: 'empty');
    final digest = 'sha256:${sha256.convert(bytes)}';
    if (file.expectedDigest != null && file.expectedDigest != digest) {
      return tell('failed', detail: 'changed');
    }
    // The program only shows the name, and refuses these characters in it.
    final name = file.name.replaceAll(RegExp(r'[\x00-\x1f\x7f-\x9f/\\]'), '_');
    var offset = 0;
    while (_wanted.contains(attempt)) {
      final HostReply reply;
      try {
        reply = await host.exchange(
          putInput(
            authorityGeneration: generation,
            itemId: file.id,
            version: file.version,
            name: name,
            size: bytes.length,
            digest: digest,
            offset: offset,
            data: base64Encode(
              Uint8List.sublistView(
                bytes,
                offset,
                math.min(offset + _pieceBytes, bytes.length),
              ),
            ),
          ),
        );
      } on Exception {
        // The program is away. The copy waits and goes on by itself.
        await Future<void>.delayed(const Duration(seconds: 1));
        continue;
      }
      if (reply is! InputReply || reply.received > bytes.length) {
        return tell('failed', detail: 'interrupted');
      }
      if (reply.available) return tell('available', digest: digest);
      offset = reply.received;
      tell('transferring', progress: offset / bytes.length);
    }
  }
}

/// Hands a frozen request to the program. After a lost reply it asks for the
/// receipt, and sends the same request again only when there is none. It throws
/// [NotSent] only when no try wrote a byte of the request.
Future<HostReply> submit(HostClient host, Map<String, Object?> frozen) async {
  var left = false;
  Future<HostReply> hand() async {
    try {
      return await host.exchange(frozen);
    } on NotSent {
      rethrow;
    } catch (_) {
      left = true;
      rethrow;
    }
  }

  try {
    return await hand();
  } on Exception {
    try {
      final receipt = await host.exchange(
        getReceipt(frozen['commandId']! as String),
      );
      return receipt is SentReply ? receipt : await hand();
    } on Exception {
      // Of the receipt and of a later try nothing says what the first did.
      if (left) throw const SocketException('No answer');
      throw const NotSent();
    }
  }
}

/// The whole of a file Sandy made, or with [page] the picture of that page.
/// Null when the program does not serve it.
Future<Uint8List?> readWhole(
  HostClient host,
  String fileId, {
  int? page,
  String? version,
}) async {
  final bytes = BytesBuilder();
  while (true) {
    final reply = await host.exchange(
      readFile(
        fileId: fileId,
        offset: bytes.length,
        length: _pieceBytes,
        page: page,
        version: version,
      ),
    );
    // The program was busy: this can be asked again.
    if (reply case RefusedReply(code: 'expired')) {
      throw TimeoutException(null);
    }
    if (reply is! ArtifactReply) return null;
    bytes.add(reply.bytes);
    if (reply.bytes.length < _pieceBytes) return bytes.takeBytes();
  }
}

/// The types of file that opening cannot run, with the endings macOS may open
/// for them. Any other file is only shown in its folder.
const _openable = {
  'application/pdf': ['pdf'],
  'video/mp4': ['mp4'],
  'text/plain': ['txt', 'text', 'log'],
  'text/csv': ['csv'],
  'text/markdown': ['md', 'markdown'],
  'image/png': ['png'],
  'image/jpeg': ['jpg', 'jpeg'],
  'image/gif': ['gif'],
  'image/heic': ['heic'],
  'image/tiff': ['tif', 'tiff'],
  'image/webp': ['webp'],
  'application/vnd.openxmlformats-officedocument.wordprocessingml.document': [
    'docx',
  ],
  'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet': ['xlsx'],
  'application/vnd.openxmlformats-officedocument.presentationml.presentation': [
    'pptx',
  ],
  'application/rtf': ['rtf'],
};

/// Of a file the person gave only the name says its kind.
bool mayOpenGiven(String name) => _openable.values.any(
  (endings) => endings.contains(name.split('.').last.toLowerCase()),
);

/// Both must agree: macOS picks what opens a file by the ending of its name.
bool mayOpen(MadeFile file) =>
    _openable[file.mediaType]?.contains(
      file.name.split('.').last.toLowerCase(),
    ) ??
    false;

/// Saves made files where the person says, in the Mac's own windows. Nothing
/// that is there is ever replaced, and no file stands half written under its
/// name.
class LocalKeeper implements Keeper {
  const LocalKeeper({
    this.askFile = _askFile,
    this.askFolder = getDirectoryPath,
    this.nameOf = nameOnMac,
  });

  /// The place for one file, offered as [name].
  final Future<String?> Function(String name) askFile;

  /// The folder for several files.
  final Future<String?> Function() askFolder;

  /// What the Mac calls the folder at a path, such as "iCloud Drive". Null when
  /// it says nothing.
  final Future<String?> Function(String path) nameOf;

  static Future<String?> _askFile(String name) async =>
      (await getSaveLocation(suggestedName: name))?.path;

  static Future<String?> nameOnMac(String path) async {
    try {
      return await const MethodChannel('sandy/files')
          .invokeMethod<String>('displayName', path);
    } on MissingPluginException {
      return null;
    } on PlatformException {
      return null;
    }
  }

  /// The folder at [path] as the person knows it.
  static Future<String> folderName(
    String path, {
    Future<String?> Function(String) nameOf = nameOnMac,
  }) async {
    final called = await nameOf(path);
    return called != null && called.isNotEmpty
        ? called
        : path
              .split('/')
              .lastWhere((part) => part.isNotEmpty, orElse: () => '/');
  }

  @override
  Future<SavedPlace?> save(
    List<String> names,
    Future<List<MadeCopy>> Function() copies,
  ) async {
    final one = names.length == 1;
    final String? chosen = one
        ? await askFile(names.single)
        : await askFolder();
    if (chosen == null) return null;
    final files = await copies();
    _checkNames(files);
    final slash = chosen.lastIndexOf('/');
    final into = one ? chosen.substring(0, slash) : chosen;
    final written = <File>[];
    final renamed = <String>[];
    final made = <Directory>[];
    try {
      for (final (:folder, :name, :bytes) in files) {
        var place = into;
        // One file goes where the person pointed, without its folder.
        for (final part in one ? const <String>[] : folder.split('/')) {
          if (part.isEmpty) continue;
          place = '$place/$part';
          if (!Directory(place).existsSync()) {
            made.add(Directory(place)..createSync());
          }
        }
        final file = await _put(
          place,
          one ? chosen.substring(slash + 1) : name,
          bytes,
        );
        written.add(file);
        final got = file.path.substring(file.parent.path.length + 1);
        if (got != name) {
          renamed.add(one || folder.isEmpty ? got : '$folder/$got');
        }
      }
    } on Object {
      // All or nothing, so that what is said is true: what this save wrote is
      // taken away again.
      for (final entry in [...written, ...made.reversed]) {
        try {
          entry.deleteSync();
        } on FileSystemException {
          // A folder that holds something else stays.
        }
      }
      rethrow;
    }
    final first = files.first.folder.split('/').first;
    return (
      folder: await folderName(into, nameOf: nameOf),
      renamed: renamed,
      // Of several, the first folder or file in the chosen one.
      show: one || first.isEmpty ? written.first.path : '$into/$first',
    );
  }

  @override
  Future<bool> show(String place) async {
    try {
      return (await Process.run('/usr/bin/open', ['-R', place])).exitCode == 0;
    } on ProcessException {
      return false;
    }
  }
}

/// Writes [bytes] whole beside their place in [into], then gives them the first
/// free name like [name], as "Report 2.pdf".
Future<File> _put(String into, String name, Uint8List bytes) async {
  final part = File(
    '$into/.sandy-$pid-${DateTime.now().microsecondsSinceEpoch}.part',
  );
  try {
    part.writeAsBytesSync(bytes, flush: true);
    await _markAsForeign(part);
    final dot = name.lastIndexOf('.');
    final stem = dot > 0 ? name.substring(0, dot) : name;
    final ending = dot > 0 ? name.substring(dot) : '';
    for (var n = 1; ; n++) {
      final file = File('$into/${n == 1 ? name : '$stem $n$ending'}');
      // A link that leads nowhere holds its name too.
      if (FileSystemEntity.typeSync(file.path, followLinks: false) !=
          FileSystemEntityType.notFound) {
        continue;
      }
      // Takes the name, which nothing else can take after this.
      try {
        file.createSync(exclusive: true);
      } on PathExistsException {
        continue;
      }
      try {
        return part.renameSync(file.path);
      } on FileSystemException {
        file.deleteSync();
        rethrow;
      }
    }
  } finally {
    if (part.existsSync()) part.deleteSync();
  }
}

/// The program checked the files under these names, so none is changed. A name
/// that leads elsewhere, or onto the list of copies, is not written, and nothing
/// is written when one name is like that.
void _checkNames(List<MadeCopy> files, [String set = '']) {
  for (final part in [
    if (set.isNotEmpty) ...set.split('/'),
    for (final file in files) ...[
      if (file.folder.isNotEmpty) ...file.folder.split('/'),
      file.name,
    ],
  ]) {
    if (!_plain(part)) {
      throw FileSystemException('Not the name of a file', part);
    }
  }
}

/// Writes copies of made files below [folder], which only this user may enter,
/// in the folders they were sorted into, and opens one of them, shows it in the
/// Finder or shares it. It never writes over another file. Copies an earlier run left,
/// and nobody changed, are removed.
Opener opensIn(
  Directory folder, {
  Future<void> Function(List<String> arguments)? run,
  Sharer? sharer,
}) {
  _removeUnchanged(folder);
  return (set, files, {pick, reveal = false, share}) async {
    // An empty set is no name either.
    if (set.isEmpty) throw const FileSystemException('Not the name of a file');
    _checkNames(files, set);
    folder.createSync(recursive: true);
    Process.runSync('/bin/chmod', ['700', folder.path]);
    final places = <String>[], copies = _copies(folder);
    for (final (folder: into, :name, :bytes) in files) {
      final within = into.isEmpty ? set : '$set/$into';
      Directory('${folder.path}/$within').createSync(recursive: true);
      final dot = name.lastIndexOf('.');
      final stem = dot > 0 ? name.substring(0, dot) : name;
      final ending = dot > 0 ? name.substring(dot) : '';
      var place = '$within/$name';
      var file = File('${folder.path}/$place');
      for (
        var n = 2;
        file.existsSync() && !listEquals(file.readAsBytesSync(), bytes);
        n++
      ) {
        place = '$within/$stem ($n)$ending';
        file = File('${folder.path}/$place');
      }
      file.writeAsBytesSync(bytes, flush: true);
      await _markAsForeign(file);
      copies[place] = '${sha256.convert(bytes)}';
      places.add(file.path);
    }
    _written(folder).writeAsStringSync(jsonEncode(copies), flush: true);
    if (share != null) return sharer!(share, path: places[pick!]);
    await (run ?? (args) => Process.run('/usr/bin/open', args))([
      if (pick == null)
        '${folder.path}/$set'
      else ...[
        if (reveal) '-R',
        places[pick],
      ],
    ]);
  };
}

/// Whether this is the name of one thing that stays where it is put.
bool _plain(String part) =>
    part.isNotEmpty && !part.startsWith('.') && !part.contains('/');

/// Marks a file as one from elsewhere, so that macOS warns before it runs
/// anything, as it does for a download. A copy without the mark is not kept.
Future<void> _markAsForeign(File file) async {
  if (!Platform.isMacOS) return;
  final time = (DateTime.now().millisecondsSinceEpoch ~/ 1000).toRadixString(
    16,
  );
  final marked = await Process.run('/usr/bin/xattr', [
    '-w',
    'com.apple.quarantine',
    '0083;$time;Sandy;',
    file.path,
  ]);
  if (marked.exitCode != 0) {
    file.deleteSync();
    throw FileSystemException('The copy could not be marked', file.path);
  }
}

void _removeUnchanged(Directory folder, [String within = '']) {
  try {
    final copies = _copies(folder);
    for (final MapEntry(key: place, value: digest) in {...copies}.entries) {
      if (!place.startsWith(within) || !place.split('/').every(_plain)) {
        continue;
      }
      final copy = File('${folder.path}/$place');
      if (copy.existsSync() &&
          '${sha256.convert(copy.readAsBytesSync())}' == digest) {
        copy.deleteSync();
        _removeEmptied(copy.parent, folder);
      }
      copies.remove(place);
    }
    if (copies.isNotEmpty) {
      _written(folder).writeAsStringSync(jsonEncode(copies), flush: true);
    } else if (_written(folder).existsSync()) {
      _written(folder).deleteSync();
    }
  } on Exception {
    // What cannot be read or removed now is left as it is.
  }
}

/// Where it is noted what each copy held when it was written. No copy starts with
/// a dot.
File _written(Directory folder) => File('${folder.path}/.sandy.json');

/// What is noted there, by the place of the copy. Nothing when it was cut off.
Map<String, String> _copies(Directory folder) {
  try {
    return (jsonDecode(_written(folder).readAsStringSync()) as Map).cast();
  } on Exception {
    return {};
  }
}

/// Removes the copies of the files of one answer, whose request was deleted. Those
/// the person changed stay.
void removeCopies(Directory folder, String set) =>
    _removeUnchanged(folder, '$set/');

/// Removes the folders up to [root] that hold nothing any more, but for the note
/// the Finder leaves in one it has shown.
void _removeEmptied(Directory from, Directory root) {
  var folder = from;
  while (folder.path != root.path &&
      folder.listSync().every((e) => e.path.endsWith('/.DS_Store'))) {
    folder.deleteSync(recursive: true);
    folder = folder.parent;
  }
}
