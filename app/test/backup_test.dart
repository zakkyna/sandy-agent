import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sandy/client.dart';
import 'package:sandy/draft.dart';
import 'package:sandy/ports.dart';

import 'chat_test.dart' hide main;
import 'support.dart';

/// The Mac's windows and the program, answering what a test says.
class FixtureBackups implements Backups {
  BackupAnswer saved = const BackupInfo(128, 14, 0);
  BackupAnswer checked = BackupInfo(128, 14, 0, DateTime(2026, 12, 26, 14, 30));
  BackupAnswer restored = const BackupRestored(
    BackupInfo(128, 14, 0),
    kept: true,
    keptLeftOut: 0,
  );

  /// While it is there, the program is not done.
  Completer<void>? busy;

  /// The first names for the chat of now that are taken already.
  int taken = 0;
  final keptAs = <String>[];

  /// The name that was proposed last.
  String named = '';

  Future<BackupAnswer> _after(BackupAnswer answer) async {
    await busy?.future;
    return answer;
  }

  @override
  Future<String?> place(String name) async {
    named = name;
    return '/Users/rani/Documents/$name';
  }

  @override
  Future<String?> pick() async => '/Users/rani/Documents/Old.sandybackup';
  @override
  Future<BackupAnswer> save(String path) => _after(saved);
  @override
  Future<BackupAnswer> check(String path) => _after(checked);
  @override
  Future<BackupAnswer> restore(String path, String keepAs) {
    keptAs.add(keepAs);
    return _after(
      keptAs.length > taken ? restored : const BackupRefused('keep_exists'),
    );
  }
}

class FixtureKeeper implements Keeper {
  final shown = <String>[];

  @override
  Future<SavedPlace?> save(
    List<String> names,
    Future<List<MadeCopy>> Function() copies,
  ) async => null;
  @override
  Future<bool> show(String place) async {
    shown.add(place);
    return true;
  }
}

/// What the Mac calls every folder.
void folderCalled(WidgetTester tester, String name) =>
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      const MethodChannel('sandy/files'),
      (_) async => name,
    );

/// Chooses [entry] in the backup menu.
Future<void> chooseBackup(WidgetTester tester, String entry) async {
  await tester.tap(find.byKey(const Key('backup')));
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(Key(entry)));
}

void main() {
  late FixtureBackups backups;
  late FixtureKeeper keeper;
  late FakeHost host;

  Future<void> open(WidgetTester tester) async {
    backups = FixtureBackups();
    keeper = FixtureKeeper();
    host = FakeHost();
    folderCalled(tester, 'Documents');
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      host: host,
      ports: Ports(backups: backups, keep: keeper),
    );
  }

  Future<void> go(WidgetTester tester) async {
    await tester.tap(find.byKey(const Key('backup-go')));
    await tester.pumpAndSettle();
  }

  // Use U18: a backup is saved and found again in the Finder.
  testWidgets('a saved backup says where it is', (tester) async {
    await open(tester);
    await chooseBackup(tester, 'backup-save');
    await tester.pumpAndSettle();
    expect(find.textContaining('.sandybackup”, in the Documents'), findsOne);
    expect(find.text('It holds 128 messages and 14 files.'), findsOne);
    expect(find.text('Anyone with this file can read it.'), findsOneWidget);
    await tester.tap(find.byKey(const Key('backup-show')));
    expect(keeper.shown.single, startsWith('/Users/rani/Documents/Sandy'));
    await go(tester);
    expect(find.byType(AlertDialog), findsNothing);
  });

  // Use U18: a person looks at what a backup holds and leaves their chat as it
  // is.
  testWidgets('nothing is restored without a yes', (tester) async {
    await open(tester);
    host.show(turns: [turn('m1', 'Here now')]);
    await tester.pumpAndSettle();
    await chooseBackup(tester, 'backup-restore');
    await tester.pumpAndSettle();
    expect(find.textContaining('December 26, 2026 at 2:30'), findsOneWidget);
    expect(find.textContaining('will be replaced'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(backups.keptAs, isEmpty);
  });

  // Use U18: a new computer has no chat that could be replaced.
  testWidgets('an empty chat is not said to be replaced', (tester) async {
    await open(tester);
    host.show();
    await tester.pumpAndSettle();
    await chooseBackup(tester, 'backup-restore');
    await tester.pumpAndSettle();
    expect(find.textContaining('will be replaced'), findsNothing);
  });

  // Fault: two restores in one minute offer the same name for what was here.
  testWidgets('what was here takes the next free name', (tester) async {
    await open(tester);
    backups.taken = 1;
    await chooseBackup(tester, 'backup-restore');
    await tester.pumpAndSettle();
    await go(tester);
    expect(backups.keptAs.last, endsWith(' 2.sandybackup'));
    final name = backups.keptAs.last.split('/').last;
    expect(find.textContaining('saved as “$name”'), findsOneWidget);
    await tester.tap(find.byKey(const Key('backup-show')));
    expect(keeper.shown, [backups.keptAs.last]);
  });

  // Fault: files of the chat that was here are damaged. A backup cannot hold
  // them, so the program keeps their folder.
  testWidgets('damaged files are shown where they lie', (tester) async {
    await open(tester);
    backups.restored = const BackupRestored(
      BackupInfo(2, 1, 1),
      kept: true,
      keptLeftOut: 2,
      setAside: '/Library/damaged-1',
    );
    await chooseBackup(tester, 'backup-restore');
    await tester.pumpAndSettle();
    await go(tester);
    expect(
      find.textContaining('1 other file was already damaged'),
      findsOneWidget,
    );
    expect(find.textContaining('2 old files were damaged'), findsOneWidget);
    await tester.tap(find.byKey(const Key('backup-show')));
    expect(keeper.shown, ['/Library/damaged-1']);
  });

  // Fault: the chat that was here cannot be read at all.
  testWidgets('a damaged chat is shown where it lies', (tester) async {
    await open(tester);
    backups.restored = const BackupRestored(
      BackupInfo(2, 1, 0),
      kept: false,
      keptLeftOut: 0,
      setAside: '/Library/damaged-1',
    );
    await chooseBackup(tester, 'backup-restore');
    await tester.pumpAndSettle();
    await go(tester);
    expect(find.textContaining('could not be made into a'), findsOneWidget);
    await tester.tap(find.byKey(const Key('backup-show')));
    expect(keeper.shown, ['/Library/damaged-1']);
  });

  // Fault: everything the program refuses for has words of its own.
  testWidgets('a refusal says why and that nothing changed', (tester) async {
    await open(tester);
    for (final (why, words) in [
      ('no_workspace', 'no chat to save'),
      ('not_a_backup', 'not a Sandy backup'),
      ('damaged', 'is damaged'),
      ('newer', 'by a newer Sandy'),
      ('cannot_read', 'cannot read that file'),
      ('cannot_write', 'Move the backup to another folder'),
      ('no_room', 'not enough space'),
      ('busy', 'still finishing something'),
      ('newer_chat', 'on this computer was made by a newer Sandy'),
      ('moved', 'moved or removed while it was open'),
      ('no_answer', 'stopped before it could say how it went'),
      ('new to this app', 'could not complete this'),
    ]) {
      backups.restored = BackupRefused(why, kept: true);
      await chooseBackup(tester, 'backup-restore');
      await tester.pumpAndSettle();
      await go(tester);
      expect(find.textContaining(words), findsOneWidget, reason: why);
      expect(
        find.text('What is in Sandy has not changed.'),
        why == 'no_answer' ? findsNothing : findsOneWidget,
      );
      // It may have worked.
      expect(
        find.text('Backup not restored'),
        why == 'no_answer' ? findsNothing : findsOneWidget,
      );
      expect(find.textContaining('saved as “'), findsOneWidget);
      await go(tester);
    }
  });

  // Fault: a damaged chat and an incomplete replacement need different words.
  testWidgets('saving says why a backup was refused', (tester) async {
    await open(tester);
    for (final (why, words) in [
      ('damaged', 'on this computer is damaged'),
      ('would_lose', 'old backup with that name was not replaced'),
    ]) {
      backups.saved = BackupRefused(why);
      await chooseBackup(tester, 'backup-save');
      await tester.pumpAndSettle();
      expect(find.textContaining(words), findsOneWidget);
      if (why != 'would_lose') await go(tester);
    }
    // From there it is saved under another name.
    final first = backups.named;
    backups.saved = const BackupInfo(2, 1, 1);
    await tester.tap(find.text('Save as…'));
    await tester.pumpAndSettle();
    expect(backups.named, isNot(first));
    expect(find.text('Backup saved'), findsOneWidget);
  });

  // Fault: missing old files have no damaged folder to show.
  testWidgets('missing files do not promise a damaged folder', (tester) async {
    await open(tester);
    backups.restored = const BackupRestored(
      BackupInfo(2, 1, 0),
      kept: true,
      keptLeftOut: 1,
      keptGone: 2,
    );
    await chooseBackup(tester, 'backup-restore');
    await tester.pumpAndSettle();
    await go(tester);
    expect(
      find.textContaining('2 old files were already gone'),
      findsOneWidget,
    );
    expect(find.textContaining('Press Show in Finder to see'), findsNothing);
  });

  // Fault: an extra Enter must not confirm a restore.
  testWidgets('one Enter too many restores nothing', (tester) async {
    await open(tester);
    await chooseBackup(tester, 'backup-restore');
    await tester.pumpAndSettle();
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(backups.keptAs, isEmpty);
    // The keyboard still gets there.
    for (var i = 0; i < 2; i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pump();
    }
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(backups.keptAs, hasLength(1));
  });

  // Fault: no chat answer has arrived when restore is opened.
  testWidgets('unknown chat is treated as present', (tester) async {
    backups = FixtureBackups();
    folderCalled(tester, 'Documents');
    await pumpApp(
      tester,
      DraftStore(tempDir()),
      ports: Ports(backups: backups),
    );
    await chooseBackup(tester, 'backup-restore');
    await tester.pumpAndSettle();
    expect(find.textContaining('will be replaced'), findsOneWidget);
  });

  // Fault: a damaged chat keeps the helper from starting. That is when a backup
  // is needed.
  testWidgets('a backup is restored without the helper', (tester) async {
    await open(tester);
    host.news.add(const UnreachableReply());
    await tester.pumpAndSettle();
    await chooseBackup(tester, 'backup-restore');
    await tester.pumpAndSettle();
    expect(find.textContaining('will be replaced'), findsOneWidget);
    await go(tester);
    expect(find.text('Backup restored'), findsOneWidget);
  });

  // Fault: a job goes on after the backup was made. Restored, it has none of what
  // was done since.
  testWidgets('a restored job does not show what was done later', (
    tester,
  ) async {
    await open(tester);
    final read = {
      ...work('running'),
      'steps': [
        {'kind': 'write', 'file': 'Rota.pdf', 'millis': 9100},
      ],
    };
    host.show(turns: [turn('m1', 'Plan the rota', work: read)]);
    await tester.pump(const Duration(seconds: 1));
    expect(find.textContaining('Rota.pdf'), findsOneWidget);
    host
      ..authority = '2'
      ..show(turns: [turn('m1', 'Plan the rota', work: work('paused'))]);
    await tester.pumpAndSettle();
    expect(find.textContaining('Press Resume'), findsOneWidget);
    expect(find.textContaining('Rota.pdf'), findsNothing);
  });

  // Fault: Escape while a large backup is being saved would hide how it ended.
  testWidgets('the card stays until the work is done', (tester) async {
    await open(tester);
    final busy = backups.busy = Completer();
    await chooseBackup(tester, 'backup-save');
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.text('Saving backup…'), findsOneWidget);
    busy.complete();
    await tester.pumpAndSettle();
    expect(find.text('Backup saved'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(find.byType(AlertDialog), findsNothing);
  });
}
