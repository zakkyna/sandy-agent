import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'client.dart';

/// Tests and a run outside the app bundle name the program themselves.
String hostProgram([String? from]) =>
    from ??
    Platform.environment['SANDY_HOST'] ??
    '${File(Platform.resolvedExecutable).parent.path}/sandy-host';

/// Starts the work program, which lies beside the app, or finds the one that
/// already runs on this workspace, and gives the place it listens on. It is
/// detached, so it goes on working after the app is closed.
Future<String> launchHost(
  Directory workspace,
  Directory runtime, [
  String? from,
]) async {
  final program = hostProgram(from);
  // Sandy was moved or removed while it is open. Only opening it anew helps.
  if (!File(program).existsSync()) throw NoHelper.moved;
  final process = await Process.start(program, [
    'serve',
    '--workspace',
    workspace.path,
    '--runtime-dir',
    runtime.path,
  ], mode: ProcessStartMode.detachedWithStdio);
  // Read, so that nothing the program says can ever fill the pipe.
  process.stderr.listen(null);
  final line = await process.stdout
      .transform(utf8.decoder)
      .transform(const LineSplitter())
      // A program that stops before its first line leaves no line to read.
      .firstWhere((_) => true, orElse: () => '')
      .timeout(const Duration(seconds: 30));
  final said = jsonDecode(line);
  if (said case {'endpoint': final String endpoint}) return endpoint;
  if (said case {'status': 'newer_workspace'}) throw NoHelper.newerChats;
  throw const FormatException('The program did not say where it listens');
}
