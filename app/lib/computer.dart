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

import 'client.dart';
import 'ports.dart';

/// The most one message to the program carries.
const _pieceBytes = 32768;

/// The largest file the program takes.
const _largestFile = 20 * 1024 * 1024;

/// The file window of this computer.
class LocalFiles implements FileSource {
  const LocalFiles();

  @override
  Future<List<IncomingFile>> browse() async => [
    for (final file in await openFiles())
      IncomingFile(file.name, await file.length(), file.path),
  ];

  @override
  Stream<List<IncomingFile>> get drops => const Stream.empty();
}

/// Copies attached files to the work program.
class HostTransfer implements Transfer {
  HostTransfer(this.host);
  final HostClient host;
  final _updates = StreamController<TransferUpdate>.broadcast();
  final _wanted = <String>{};

  @override
  String get computer => thisComputer;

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
    // The program only shows the name, and refuses these characters in it.
    final name = file.name.replaceAll(RegExp(r'[\x00-\x1f\x7f-\x9f/\\]'), '_');
    var offset = 0;
    while (_wanted.contains(attempt)) {
      final HostReply reply;
      try {
        reply = await host.exchange(
          putInput(
            authorityGeneration: localAuthority,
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
/// receipt, and sends the same request again only when there is none.
Future<HostReply> submit(HostClient host, Map<String, Object?> frozen) async {
  try {
    return await host.exchange(frozen);
  } on Exception {
    final receipt = await host.exchange(
      getReceipt(frozen['commandId']! as String),
    );
    return receipt is SentReply ? receipt : await host.exchange(frozen);
  }
}

/// The whole of a finished file, or with [page] the picture of that page. Null
/// when the program does not serve it.
Future<Uint8List?> readWhole(
  HostClient host,
  String resultId,
  String version, {
  int? page,
}) async {
  final bytes = BytesBuilder();
  while (true) {
    final reply = await host.exchange(
      readArtifact(
        resultId: resultId,
        version: version,
        offset: bytes.length,
        length: _pieceBytes,
        page: page,
      ),
    );
    if (reply is! ArtifactReply) return null;
    bytes.add(reply.bytes);
    if (reply.bytes.length < _pieceBytes) return bytes.takeBytes();
  }
}

/// Writes a finished file into [folder], which only this user may enter, and
/// shows it with the Mac's own viewer. It never writes over another file.
Opener opensIn(Directory folder, {Future<void> Function(String path)? show}) =>
    (title, version, bytes) async {
      folder.createSync(recursive: true);
      Process.runSync('/bin/chmod', ['700', folder.path]);
      var name = title.replaceAll(RegExp(r'[/:\\]'), ' ').trim();
      if (name.isEmpty || name.startsWith('.')) name = 'Sandy';
      var file = File('${folder.path}/$name.pdf');
      for (
        var n = 1;
        file.existsSync() && !listEquals(file.readAsBytesSync(), bytes);
        n++
      ) {
        final again = n > 1 ? ' ($n)' : '';
        file = File('${folder.path}/$name $version$again.pdf');
      }
      file.writeAsBytesSync(bytes, flush: true);
      await (show ?? (path) => Process.run('/usr/bin/open', [path]))(file.path);
    };
