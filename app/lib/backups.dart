/// The button in the header that saves and restores, and the card that says what
/// came of it.
library;

import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

import 'computer.dart';
import 'l10n/app_localizations.dart';
import 'menus.dart';
import 'ports.dart';
import 'theme.dart';

/// Two choices: save a backup, or restore from one.
class BackupMenu extends StatefulWidget {
  const BackupMenu({
    super.key,
    required this.ports,
    required this.hasChat,
    required this.style,
  });
  final Ports ports;

  /// Something is here that a restore would replace.
  final bool Function() hasChat;
  final ButtonStyle style;

  @override
  State<BackupMenu> createState() => _BackupMenuState();
}

class _BackupMenuState extends State<BackupMenu> {
  final menu = MenuController();
  final focus = FocusNode();

  @override
  void dispose() {
    focus.dispose();
    super.dispose();
  }

  /// [another] is wanted, because the first name could not be used.
  Future<void> open(bool restore, {bool another = false}) async {
    menu.close();
    final t = AppLocalizations.of(context);
    final locale = Localizations.localeOf(context).toString();
    final port = widget.ports.backups!;
    final path = restore
        ? await port.pick()
        : await port.place(
            t.backupName(
              DateFormat(
                another ? 'd MMMM y HH.mm' : 'd MMMM y',
                locale,
              ).format(DateTime.now()),
            ),
          );
    if (!mounted || path == null) return;
    final again = await showDialog<bool>(
      context: context,
      builder: (_) => _BackupDialog(
        ports: widget.ports,
        path: path,
        restore: restore,
        hasChat: widget.hasChat(),
      ),
    );
    if (!mounted) return;
    if (again ?? false) return open(restore, another: true);
    focus.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final narrow = MediaQuery.sizeOf(context).width <= 480;
    Widget item(String key, String title, String hint, bool restore) =>
        MenuItemButton(
          key: Key(key),
          requestFocusOnHover: false,
          onPressed: () => open(restore),
          child: SizedBox(
            width: 272,
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 8),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(title),
                  Text(hint, style: Theme.of(context).textTheme.bodySmall),
                ],
              ),
            ),
          ),
        );
    final button = TextButton(
      key: const Key('backup'),
      focusNode: focus,
      style: narrow
          ? widget.style.copyWith(
              minimumSize: const WidgetStatePropertyAll(Size(44, 40)),
            )
          : widget.style,
      onPressed: () => menu.isOpen ? menu.close() : menu.open(),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(
            Icons.inventory_2_outlined,
            size: 20,
            semanticLabel: narrow ? t.backup : null,
          ),
          if (!narrow) ...[const SizedBox(width: 8), Text(t.backup)],
        ],
      ),
    );
    return RawMenuAnchor(
      controller: menu,
      overlayBuilder: (context, info) => MenuPanel(
        info,
        child: SingleChildScrollView(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              item('backup-save', t.backupSave, t.backupSaveHint, false),
              item(
                'backup-restore',
                t.backupRestore,
                t.backupRestoreHint,
                true,
              ),
            ],
          ),
        ),
      ),
      child: TextFieldTapRegion(
        child: narrow ? Tooltip(message: t.backup, child: button) : button,
      ),
    );
  }
}

class _BackupDialog extends StatefulWidget {
  const _BackupDialog({
    required this.ports,
    required this.path,
    required this.restore,
    required this.hasChat,
  });
  final Ports ports;
  final String path;
  final bool restore, hasChat;

  @override
  State<_BackupDialog> createState() => _BackupDialogState();
}

class _BackupDialogState extends State<_BackupDialog> {
  /// What the program said last. Null while it works.
  BackupAnswer? answer;

  /// The person said yes.
  bool restoring = false;

  /// What the person calls the folder of the backup.
  String folder = '';

  /// The name of the file for the chat that is here now.
  String kept = '';

  String get beside => widget.path.substring(0, widget.path.lastIndexOf('/'));

  @override
  void initState() {
    super.initState();
    _start();
  }

  Future<void> _start() async {
    folder = await LocalKeeper.folderName(beside);
    final port = widget.ports.backups!;
    final said = widget.restore
        ? await port.check(widget.path)
        : await port.save(widget.path);
    if (mounted) setState(() => answer = said);
  }

  Future<void> _restore() async {
    final t = AppLocalizations.of(context);
    final now = DateFormat(
      'd MMMM y HH.mm',
      Localizations.localeOf(context).toString(),
    ).format(DateTime.now());
    setState(() {
      restoring = true;
      answer = null;
    });
    BackupAnswer said;
    var n = 1;
    do {
      kept = t.backupKeepName(n == 1 ? now : '$now $n');
      said = await widget.ports.backups!.restore(widget.path, '$beside/$kept');
      n++;
    } while (said is BackupRefused && said.why == 'keep_exists');
    if (mounted) setState(() => answer = said);
  }

  String _reason(AppLocalizations t, String why) => switch (why) {
    'no_workspace' => t.backupNoWorkspace,
    'not_a_backup' => t.backupNotBackup,
    'damaged' when !widget.restore => t.backupDamagedSave,
    'damaged' => t.backupDamaged,
    'would_lose' => t.backupWouldLose,
    'newer_chat' => t.backupNewerChat,
    'no_answer' => t.backupNoAnswer,
    'moved' => t.helperMoved,
    'newer' => t.backupNewer,
    'cannot_read' => t.backupCannotRead,
    'cannot_write' when widget.restore => t.backupCannotWriteRestore,
    'cannot_write' => t.backupCannotWrite,
    'no_room' => t.backupNoRoom,
    'busy' => t.backupBusy,
    _ => t.backupUnknown,
  };

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final locale = Localizations.localeOf(context).toString();
    String counts(BackupInfo info) => t.backupCounts(info.messages, info.files);
    final said = answer;
    final asks = widget.restore && said is BackupInfo;
    final (
      String title,
      List<String> lines,
      List<String> points,
    ) = switch (said) {
      null => (
        restoring
            ? t.backupRestoring
            : widget.restore
            ? t.backupReading
            : t.backupSaving,
        [],
        [],
      ),
      BackupInfo() when asks => (
        t.backupAsk,
        [
          t.backupMade(
            DateFormat.yMMMMd(locale).format(said.time!),
            DateFormat.jm(locale).format(said.time!),
          ),
          t.backupHolds(counts(said)),
        ],
        [if (widget.hasChat) t.backupReplace, t.backupWaiting, t.backupSearch],
      ),
      BackupInfo(:final leftOut) => (
        t.backupSaved,
        [
          t.backupInFolder(widget.path.substring(beside.length + 1), folder),
          t.backupHolds(counts(said)),
        ],
        [
          if (leftOut > 0) t.backupLeftOut(leftOut),
          t.backupAnyone,
          t.backupExcluded,
        ],
      ),
      BackupRestored(:final info, :final keptLeftOut, :final keptGone) => (
        t.backupRestored,
        [t.backupReturned(counts(info))],
        [
          if (info.leftOut > 0) t.backupMissing(info.leftOut),
          if (said.kept) t.backupKept(kept, folder),
          if (keptLeftOut > 0 && said.setAside != null)
            t.backupKeptLeftOut(keptLeftOut),
          if (keptGone > 0) t.backupKeptGone(keptGone),
          if (!said.kept && said.setAside != null) t.backupSetAside,
          t.backupReconnect,
        ],
      ),
      BackupRefused(:final why) => (
        why == 'no_answer'
            ? t.backupUncertain
            : widget.restore
            ? t.backupRestoreRefused
            : t.backupSaveRefused,
        [
          _reason(t, why),
          // It may have ended just before it could say so.
          if (why != 'no_answer') t.backupUnchanged,
          if (said.kept)
            why == 'no_answer'
                ? t.backupKept(kept, folder)
                : t.backupKeptRefused(kept),
        ],
        [],
      ),
    };
    final show = switch (said) {
      BackupInfo() when !asks => widget.path,
      BackupRestored(:final setAside?) => setAside,
      BackupRestored(kept: true) => '$beside/$kept',
      _ => null,
    };
    // Another place would do.
    final another =
        !widget.restore &&
        said is BackupRefused &&
        const {'would_lose', 'cannot_write'}.contains(said.why);
    final quiet = Theme.of(context).textTheme.bodyMedium!
        .copyWith(color: c.ink2);
    return PopScope(
      // Its end would be missed.
      canPop: said != null,
      child: AlertDialog(
        constraints: const BoxConstraints.tightFor(width: 440),
        title: Semantics(liveRegion: true, child: Text(title)),
        content: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: 8,
            children: [
              if (said == null)
                LinearProgressIndicator(
                  minHeight: 2,
                  value: MediaQuery.disableAnimationsOf(context) ? 1 : null,
                ),
              for (final line in lines) Text(line),
              for (final point in points)
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  spacing: 8,
                  children: [
                    ExcludeSemantics(child: Text('•', style: quiet)),
                    Expanded(child: Text(point, style: quiet)),
                  ],
                ),
            ],
          ),
        ),
        actions: [
          if (show != null && widget.ports.keep != null)
            TextButton(
              key: const Key('backup-show'),
              onPressed: () => widget.ports.keep!.show(show),
              child: Text(t.backupShow),
            ),
          if (asks || another)
            TextButton(
              onPressed: () => Navigator.pop(context),
              child: Text(asks ? t.cancel : t.dismiss),
            ),
          if (said != null)
            FilledButton(
              key: const Key('backup-go'),
              autofocus: !asks,
              onPressed: asks
                  ? _restore
                  : () => Navigator.pop(context, another),
              child: Text(switch (said) {
                _ when asks => t.backupRestoreButton,
                _ when another => t.backupElsewhere,
                BackupRefused() => t.dismiss,
                _ => t.backupDone,
              }),
            ),
        ],
      ),
    );
  }
}
