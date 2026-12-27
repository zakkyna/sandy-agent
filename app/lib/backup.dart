import 'dart:convert';
import 'dart:io';

import 'package:file_selector/file_selector.dart';

import 'host.dart';
import 'launcher.dart';
import 'ports.dart';

/// Lets the program that does the work save and restore, each in a run of its
/// own.
class HostBackups implements Backups {
  const HostBackups(this.workspace, this.host);
  final Directory workspace;
  final SocketHost host;

  @override
  Future<String?> place(String name) async =>
      (await getSaveLocation(suggestedName: name))?.path;

  @override
  Future<String?> pick() async => (await openFile())?.path;

  @override
  Future<BackupAnswer> save(String path) =>
      _run('backup', ['--to', path], 'cannot_write', _info);

  @override
  Future<BackupAnswer> check(String path) =>
      _run('restore', ['--from', path, '--check'], 'cannot_read', _info);

  @override
  Future<BackupAnswer> restore(String path, String keepAs) => host.alone(
    () => _run(
      'restore',
      ['--from', path, '--keep-as', keepAs],
      'cannot_write',
      (said) => BackupRestored(
        _info(said),
        kept: said['kept'] as bool,
        keptLeftOut: said['kept_left_out'] as int,
        setAside: switch (said['set_aside']) {
          final String name => '${workspace.path}/$name',
          _ => null,
        },
      ),
    ),
  );

  static BackupInfo _info(Map said) => BackupInfo(
    said['messages'] as int,
    said['files'] as int,
    said['left_out'] as int,
    switch (said['time']) {
      final int seconds => DateTime.fromMillisecondsSinceEpoch(seconds * 1000),
      _ => null,
    },
  );

  /// [silent] is why, when the program does not say it.
  Future<BackupAnswer> _run(
    String command,
    List<String> arguments,
    String silent,
    BackupAnswer Function(Map said) read,
  ) async {
    try {
      final run = await Process.run(hostProgram(), [
        command,
        '--workspace',
        workspace.path,
        ...arguments,
      ]);
      final said = jsonDecode(run.stdout as String) as Map;
      return said['status'] == 'ok'
          ? read(said)
          : BackupRefused(said['why'] as String, kept: said['kept'] == true);
    } on Object {
      return BackupRefused(silent);
    }
  }
}
