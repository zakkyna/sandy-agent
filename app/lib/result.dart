/// A file Sandy made, as the person gets it: its whole first page and,
/// torn off below, a slip with its name and what to do with it.
library;

import 'dart:io' show FileSystemException;

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'computer.dart' show mayOpen;
import 'files.dart' show fileIcon, formatSize;
import 'l10n/app_localizations.dart';
import 'ports.dart';
import 'theme.dart';

class FileCard extends StatelessWidget {
  const FileCard({
    super.key,
    required this.file,
    required this.onOpen,
    required this.onReveal,
    this.hasPicture = false,
    this.picture,
    this.changesOpen = false,
    this.onChanges,
    this.pageHeight = 360,
    this.onSave,
    this.onShow,
    this.kept,
    this.saving = false,
    this.saysOpenOnlyLooks = true,
  });

  /// Saves the file where the person says. Null where nothing can be saved, and
  /// then the folder of its copy can be opened instead.
  final VoidCallback? onSave;
  final ValueChanged<String>? onShow;
  final Kept? kept;

  /// Whether the file is being saved just now.
  final bool saving;

  /// Whether this card is the one to say that Open does not keep the file.
  final bool saysOpenOnlyLooks;
  final MadeFile file;

  /// How high the picture and its mat are.
  final double pageHeight;

  /// Whether the changed lines are shown, and how that is asked for.
  final bool changesOpen;
  final VoidCallback? onChanges;

  /// Room is kept for the picture, so nothing moves when it arrives.
  final bool hasPicture;

  /// The first page, or the picture itself. Null until it is there.
  final ImageProvider? picture;
  final VoidCallback onOpen;
  final VoidCallback onReveal;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final openable = mayOpen(file);
    final facts = [
      ?_kindWord(t, file.name),
      formatSize(file.size, Localizations.localeOf(context).languageCode),
      if ((file.pages ?? 1) > 1) t.pageCount(file.pages!),
    ];
    // Saving comes first. Without it, the copy can be shown in its folder.
    Widget button(String what, String word, VoidCallback? run, bool first) {
      final key = Key('$what-${file.fileId}');
      return first
          ? FilledButton(key: key, onPressed: run, child: Text(word))
          : TextButton(key: key, onPressed: run, child: Text(word));
    }

    final save = onSave;
    final actions = [
      if (save != null)
        button('save', saving ? t.saving : t.save, saving ? null : save, true),
      if (openable) button('open', t.openFile, onOpen, save == null),
      if (save == null) button('reveal', t.showInFinder, onReveal, !openable),
    ];
    // In a low window the page lies beside the name, as tall as that and the
    // buttons, and no mat takes room from them.
    final beside = hasPicture && pageHeight < 200;
    final about = <Widget>[
      Text(file.name, style: text.titleMedium),
      if (file.version > 1)
        Text(
          t.versionNumber(file.version),
          style: text.bodyMedium!.copyWith(
            color: c.accent,
            fontWeight: FontWeight.w600,
          ),
        ),
      Text(
        facts.join(', '),
        style: text.bodySmall!.copyWith(color: c.muted, fontFamily: monoFamily),
      ),
    ];
    // The buttons stand above the changes, which can be a long list.
    final below = <Widget>[
      const SizedBox(height: 12),
      Wrap(spacing: 8, runSpacing: 4, children: actions),
      if (save != null)
        _AfterSave(
          id: file.fileId,
          kept: kept,
          count: 1,
          note: saysOpenOnlyLooks && openable ? t.openOnlyLooks : null,
          savedNote: openable ? t.openOnlyLooksSaved : null,
          onShow: onShow,
        ),
    ];
    final slip = Material(
      color: c.raised,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (hasPicture && !beside)
            CustomPaint(
              size: const Size.fromHeight(1),
              painter: TearLine(c.muted),
            ),
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                if (beside)
                  Stack(
                    children: [
                      Padding(
                        padding: const EdgeInsetsDirectional.only(start: 136),
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [...about, ...below],
                        ),
                      ),
                      PositionedDirectional(
                        start: 0,
                        top: 0,
                        bottom: 0,
                        width: 120,
                        child: _Page(
                          picture: picture,
                          label: t.pagePicture(file.name),
                          onOpen: openable ? onOpen : null,
                        ),
                      ),
                    ],
                  )
                else ...[
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Icon(fileIcon(file.name), size: 24, color: c.accent),
                      const SizedBox(width: 12),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: about,
                        ),
                      ),
                    ],
                  ),
                  ...below,
                ],
                if (file.changed case final changed?)
                  Padding(
                    padding: const EdgeInsets.only(top: 8),
                    child: _Changes(
                      changed,
                      file: file,
                      open: changesOpen,
                      onToggle: onChanges,
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
    return Paper([
      if (hasPicture && !beside)
        _Page(
          picture: picture,
          label: t.pagePicture(file.name),
          onOpen: openable ? onOpen : null,
          height: pageHeight,
        ),
      slip,
    ]);
  }
}

/// The kind of a file in a word a person knows, by the ending of its name. Null
/// for a kind that has none, where the size says enough.
String? _kindWord(AppLocalizations t, String name) =>
    switch (name.substring(name.lastIndexOf('.') + 1).toLowerCase()) {
      'pdf' => 'PDF',
      'doc' || 'docx' => 'Word',
      'xls' || 'xlsx' => 'Excel',
      'ppt' || 'pptx' => 'PowerPoint',
      'csv' => t.kindTable,
      'png' || 'jpg' || 'jpeg' || 'gif' || 'webp' => t.kindPicture,
      'heic' || 'tif' || 'tiff' || 'svg' => t.kindPicture,
      'txt' => t.kindText,
      'html' || 'htm' => t.kindWebPage,
      'zip' => 'zip',
      'mp4' || 'mov' => t.kindVideo,
      'mp3' || 'm4a' || 'wav' => t.kindSound,
      _ => null,
    };

/// A sheet that lies on the chat.
class Paper extends StatelessWidget {
  const Paper(this.children, {super.key});
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => DecoratedBox(
    decoration: BoxDecoration(
      color: SandyColors.of(context).raised,
      borderRadius: BorderRadius.circular(12),
      boxShadow: const [
        BoxShadow(
          color: Color(0x26000000),
          blurRadius: 18,
          offset: Offset(0, 6),
        ),
        BoxShadow(
          color: Color(0x1F000000),
          blurRadius: 2,
          offset: Offset(0, 1),
        ),
      ],
    ),
    child: ClipRRect(
      borderRadius: BorderRadius.circular(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: children,
      ),
    ),
  );
}

/// The files of one answer as they were sorted: each folder with its name and
/// number of files, which opens up, and one button for all of them.
class FolderSet extends StatelessWidget {
  const FolderSet({
    super.key,
    required this.files,
    required this.isOpen,
    required this.onFolder,
    required this.onOpen,
    required this.onReveal,
    required this.onAll,
    required this.changesOpen,
    required this.onChanges,
    this.onSave,
    required this.onShow,
    required this.kept,
    required this.saving,
    required this.room,
    required this.listOpen,
    required this.onList,
  });

  /// The height the chat shows. A set that would take more than half of it
  /// starts with its list closed, so that what Sandy says below is seen.
  final double room;
  final bool listOpen;
  final VoidCallback onList;

  /// Saves one file, or with null all of them. Null where nothing can be saved.
  final ValueChanged<MadeFile?>? onSave;
  final ValueChanged<String> onShow;

  /// What came of saving one file, or with null all of them.
  final Kept? Function(MadeFile? file) kept;

  /// Whether that is being saved just now.
  final bool Function(MadeFile? file) saving;
  final List<MadeFile> files;
  final bool Function(String folder) isOpen;
  final bool Function(MadeFile file) changesOpen;
  final ValueChanged<MadeFile> onChanges;
  final ValueChanged<String> onFolder;
  final ValueChanged<MadeFile> onOpen;
  final ValueChanged<MadeFile> onReveal;
  final VoidCallback onAll;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final folders = <String, List<MadeFile>>{};
    for (final file in files) {
      (folders[file.folder] ??= []).add(file);
    }
    // A few files in no folder are in sight. Many are folded like a folder.
    final loose = folders[''] ?? const [];
    final shown = loose.length > 3 ? const <MadeFile>[] : loose;
    if (shown.isNotEmpty) folders.remove('');
    final count = folders.keys.where((name) => name.isNotEmpty).length;
    // Up to three rows never close. The head is about 140 high, a row 64.
    final rows = folders.length + shown.length;
    final tall = files.length > 1 && rows > 3 && 140 + rows * 64 > room / 2;
    final listed = !tall || listOpen;

    Widget folder(String name, List<MadeFile> inside) {
      final open = isOpen(name);
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Semantics(
            button: true,
            expanded: open,
            child: InkWell(
              key: Key('folder-$name'),
              onTap: () => onFolder(name),
              child: Padding(
                padding: const EdgeInsets.fromLTRB(20, 12, 16, 12),
                child: Row(
                  children: [
                    Icon(
                      open ? Icons.folder_open : Icons.folder_outlined,
                      size: 24,
                      color: c.accent,
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            name.isEmpty ? t.noFolder : name,
                            style: text.titleMedium,
                          ),
                          Text(
                            t.fileCount(inside.length),
                            style: text.bodySmall!.copyWith(color: c.muted),
                          ),
                        ],
                      ),
                    ),
                    Icon(
                      open ? Icons.expand_less : Icons.expand_more,
                      color: c.ink2,
                    ),
                  ],
                ),
              ),
            ),
          ),
          if (open)
            for (final file in inside) _row(context, file, 36),
        ],
      );
    }

    return Paper([
      Material(
        color: c.raised,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (files.length > 1) ...[
              Padding(
                padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      loose.isEmpty
                          ? t.filesInFolders(files.length, count)
                          : t.filesSomeOutside(
                              files.length,
                              files.length - loose.length,
                              count,
                              loose.length,
                            ),
                      style: text.titleMedium,
                    ),
                    const SizedBox(height: 12),
                    AllFiles(
                      count: files.length,
                      onOpen: onAll,
                      onSave: onSave == null ? null : () => onSave!(null),
                      onShow: onShow,
                      kept: kept(null),
                      saving: saving(null),
                    ),
                  ],
                ),
              ),
              CustomPaint(
                size: const Size.fromHeight(1),
                painter: TearLine(c.muted),
              ),
            ],
            if (tall)
              Semantics(
                button: true,
                expanded: listOpen,
                child: InkWell(
                  key: const Key('file-list'),
                  onTap: onList,
                  child: Padding(
                    padding: const EdgeInsets.fromLTRB(20, 12, 16, 12),
                    child: Row(
                      children: [
                        Expanded(
                          child: Text(
                            listOpen ? t.hideFiles : t.showFiles,
                            style: text.labelLarge,
                          ),
                        ),
                        Icon(
                          listOpen ? Icons.expand_less : Icons.expand_more,
                          color: c.ink2,
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            if (listed) ...[
              for (final (i, MapEntry(:key, :value))
                  in folders.entries.indexed) ...[
                if (i > 0 || tall) const Divider(),
                folder(key, value),
              ],
              if (shown.isNotEmpty) ...[
                const Divider(),
                for (final file in shown) _row(context, file, 0),
              ],
            ],
          ],
        ),
      ),
    ]);
  }

  /// One file of the set, with the same two ways as its card.
  Widget _row(BuildContext context, MadeFile file, double indent) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final openable = mayOpen(file);
    final busy = saving(file);
    final row = Padding(
      padding: EdgeInsetsDirectional.fromSTEB(20 + indent, 4, 8, 4),
      child: Row(
        children: [
          Icon(fileIcon(file.name), size: 20, color: c.ink2),
          const SizedBox(width: 8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(file.name, style: text.bodyMedium),
                Text(
                  [
                    if (file.version > 1) t.versionNumber(file.version),
                    formatSize(
                      file.size,
                      Localizations.localeOf(context).languageCode,
                    ),
                  ].join(', '),
                  style: text.bodySmall!.copyWith(color: c.muted),
                ),
              ],
            ),
          ),
          if (onSave case final save?) ...[
            if (openable)
              TextButton(
                key: Key('open-${file.fileId}'),
                onPressed: () => onOpen(file),
                child: Text(t.openFile),
              ),
            if (openable && !busy)
              IconButton(
                key: Key('save-${file.fileId}'),
                tooltip: t.save,
                onPressed: () => save(file),
                icon: const Icon(Icons.save_alt),
              )
            else
              TextButton(
                key: Key('save-${file.fileId}'),
                onPressed: busy ? null : () => save(file),
                child: Text(busy ? t.saving : t.save),
              ),
          ] else if (openable) ...[
            TextButton(
              key: Key('open-${file.fileId}'),
              onPressed: () => onOpen(file),
              child: Text(t.openFile),
            ),
            IconButton(
              key: Key('reveal-${file.fileId}'),
              tooltip: t.showInFinder,
              onPressed: () => onReveal(file),
              icon: const Icon(Icons.folder_open),
            ),
          ] else
            TextButton(
              key: Key('reveal-${file.fileId}'),
              onPressed: () => onReveal(file),
              child: Text(t.showInFinder),
            ),
        ],
      ),
    );
    final changed = file.changed;
    final came = onSave == null ? null : kept(file);
    if (changed == null && came == null) return row;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        row,
        Padding(
          // Under the name of its file.
          padding: EdgeInsetsDirectional.fromSTEB(44 + indent, 0, 20, 8),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              // Above the changes, which can be a long list.
              if (came != null)
                _AfterSave(
                  id: file.fileId,
                  kept: came,
                  count: 1,
                  savedNote: openable ? t.openOnlyLooksSaved : null,
                  onShow: onShow,
                ),
              if (changed != null)
                _Changes(
                  changed,
                  file: file,
                  open: changesOpen(file),
                  onToggle: () => onChanges(file),
                ),
            ],
          ),
        ),
      ],
    );
  }
}

/// The two ways for all files of an answer at once.
class AllFiles extends StatelessWidget {
  const AllFiles({
    super.key,
    required this.count,
    required this.onOpen,
    required this.onSave,
    required this.onShow,
    required this.kept,
    required this.saving,
  });
  final int count;
  final VoidCallback onOpen;
  final VoidCallback? onSave;
  final ValueChanged<String> onShow;
  final Kept? kept;
  final bool saving;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final open = Text(t.lookAll);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 4,
          children: [
            if (onSave case final save?) ...[
              FilledButton(
                key: const Key('save-all'),
                onPressed: saving ? null : save,
                child: Text(saving ? t.saving : t.save),
              ),
              TextButton(onPressed: onOpen, child: open),
            ] else
              FilledButton(onPressed: onOpen, child: open),
          ],
        ),
        if (onSave != null)
          _AfterSave(
            id: 'all',
            kept: kept,
            count: count,
            note: t.openOnlyLooksAll,
            savedNote: t.openOnlyLooksSavedAll,
            onShow: onShow,
          ),
      ],
    );
  }
}

/// Below the buttons: where the saved files are or why they were not saved, and
/// before that [note]. Once they are saved, [savedNote] says what Open shows.
class _AfterSave extends StatelessWidget {
  const _AfterSave({
    required this.id,
    required this.kept,
    required this.count,
    required this.onShow,
    this.note,
    this.savedNote,
  });
  final String id;
  final Kept? kept;
  final int count;
  final ValueChanged<String>? onShow;
  final String? note;
  final String? savedNote;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final style = Theme.of(context).textTheme.bodySmall!;
    Widget say(String words) => Padding(
      padding: const EdgeInsets.only(top: 8),
      child: Text(words, style: style.copyWith(color: c.muted)),
    );
    final came = kept;
    if (came == null) {
      return note == null ? const SizedBox.shrink() : say(note!);
    }
    final place = came.place;
    String words;
    if (place == null) {
      final code = switch (came.trouble) {
        FileSystemException(:final osError) => osError?.errorCode,
        _ => null,
      };
      words = switch (code) {
        // No room, or no share of the disk left for this person.
        28 || 69 => t.saveNoRoom,
        // Not permitted, denied, or a disk that only reads.
        1 || 13 || 30 => t.saveNotAllowed,
        _ => t.saveFailed,
      };
    } else if (count > 1) {
      words = t.savedMany(count, place.folder);
      // Named, so that the file that was there is not handed on for this one.
      if (place.renamed case final renamed when renamed.isNotEmpty) {
        final names = [...renamed.take(3), if (renamed.length > 3) '…'];
        words = '$words\n${t.savedRenamed(renamed.length, names.join(', '))}';
      }
    } else if (place.renamed case [final name, ...]) {
      words = t.savedAs(place.folder, name);
    } else {
      words = t.savedIn(place.folder);
    }
    final saved = Padding(
      padding: const EdgeInsets.only(top: 4),
      child: Wrap(
        spacing: 8,
        crossAxisAlignment: WrapCrossAlignment.center,
        children: [
          Semantics(
            liveRegion: true,
            child: Text(
              words,
              style: style.copyWith(
                color: place == null ? c.attention : c.ink2,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          if (place != null)
            TextButton(
              key: Key('shown-$id'),
              onPressed: () => onShow?.call(place.show),
              child: Text(t.showSaved),
            ),
        ],
      ),
    );
    if (place == null || savedNote == null) return saved;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [saved, say(savedNote!)],
    );
  }
}

/// What the program found changed in a file: one line that opens to the lines,
/// before and now. It is Sandy's finding, not the AI's.
class _Changes extends StatelessWidget {
  const _Changes(
    this.changed, {
    required this.file,
    required this.open,
    required this.onToggle,
  });
  final Changed changed;
  final MadeFile file;
  final bool open;
  final VoidCallback? onToggle;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final Changed(:against, changed: other, :gone, :added, :lines) = changed;
    // The first count says that lines are meant, the others need not.
    final counts = [
      if (other > 0) t.linesChanged(other),
      if (gone > 0) other > 0 ? t.alsoGone(gone) : t.linesGone(gone),
      if (added > 0) other + gone > 0 ? t.alsoNew(added) : t.linesNew(added),
    ].join(', ');
    // A file is not said to be compared with one of its own name: that is what
    // it was before, the person's own or an earlier version.
    final same =
        against ==
        (changed.given || file.folder.isEmpty
            ? file.name
            : '${file.folder}/${file.name}');
    final said = !same
        ? t.changesFound(against, counts)
        : changed.given
        ? t.countedAgainstYours(counts)
        : t.countedSinceVersion(counts);

    List<Widget> line(String word, String words, Color color) => [
      Text(
        word,
        style: text.bodySmall!.copyWith(
          color: c.muted,
          fontWeight: FontWeight.w600,
        ),
      ),
      // A tab of a table row is not drawn by every font.
      Text(
        words.replaceAll('\t', '   '),
        style: text.bodyMedium!.copyWith(color: color),
      ),
    ];

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: MergeSemantics(
            child: Semantics(
              expanded: open,
              child: TextButton(
                key: Key('changes-${file.fileId}'),
                onPressed: onToggle,
                style: TextButton.styleFrom(
                  foregroundColor: c.ink,
                  textStyle: text.bodyMedium,
                  alignment: AlignmentDirectional.centerStart,
                  padding: const EdgeInsets.symmetric(horizontal: 4),
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Flexible(child: Text(said)),
                    const SizedBox(width: 4),
                    Icon(
                      open ? Icons.expand_less : Icons.expand_more,
                      size: 20,
                      color: c.ink2,
                    ),
                  ],
                ),
              ),
            ),
          ),
        ),
        if (open) ...[
          for (final (before, after) in lines)
            MergeSemantics(
              child: Container(
                padding: const EdgeInsets.symmetric(vertical: 8),
                decoration: BoxDecoration(
                  border: Border(top: BorderSide(color: c.line)),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (before != null)
                      ...line(
                        after == null ? t.lineRemoved : t.lineBefore,
                        before,
                        c.ink2,
                      ),
                    if (before != null && after != null)
                      const SizedBox(height: 8),
                    if (after != null)
                      ...line(
                        before == null ? t.lineAdded : t.lineNow,
                        after,
                        c.ink,
                      ),
                  ],
                ),
              ),
            ),
          // A changed line is one of both counts, so this is at least them all.
          if (lines.length < other + gone + added)
            Text(
              t.linesFirst(lines.length),
              style: text.bodySmall!.copyWith(color: c.muted),
            ),
        ],
      ],
    );
  }
}

/// The whole first page, or the whole of a picture, scaled to lie on a mat.
class _Page extends StatelessWidget {
  const _Page({
    required this.picture,
    required this.label,
    required this.onOpen,
    this.height,
  });
  final ImageProvider? picture;
  final String label;
  final VoidCallback? onOpen;

  /// How high the picture and its mat are. Null where it lies beside the text:
  /// then it has no mat, and a line around the paper instead.
  final double? height;

  @override
  Widget build(BuildContext context) => Semantics(
    button: onOpen != null,
    image: true,
    label: label,
    excludeSemantics: true,
    onTap: onOpen,
    child: MouseRegion(
      cursor: onOpen == null ? MouseCursor.defer : SystemMouseCursors.click,
      child: GestureDetector(
        onTap: onOpen,
        child: Container(
          height: height,
          padding: height == null ? null : const EdgeInsets.all(16),
          color: height == null
              ? null
              : SandyColors.of(context).muted.withValues(alpha: .14),
          child: picture == null
              ? null
              : Align(
                  alignment: height == null
                      ? AlignmentDirectional.topStart
                      : Alignment.center,
                  // Paper stays white in the dark theme too.
                  child: DecoratedBox(
                    position: DecorationPosition.foreground,
                    decoration: BoxDecoration(
                      border: height == null
                          ? Border.all(color: SandyColors.of(context).line)
                          : null,
                    ),
                    child: ColoredBox(
                      color: const Color(0xFFFFFFFF),
                      child: Image(
                        image: picture!,
                        fit: BoxFit.contain,
                        filterQuality: FilterQuality.medium,
                        errorBuilder: (context, _, _) => Padding(
                          padding: const EdgeInsets.all(20),
                          child: Text(
                            AppLocalizations.of(context).pageUnavailable,
                            textAlign: TextAlign.center,
                            style: Theme.of(context).textTheme.bodySmall!
                                .copyWith(color: const Color(0xFF5C6B64)),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
        ),
      ),
    ),
  );
}

/// Where the slip would tear off the page.
class TearLine extends CustomPainter {
  const TearLine(this.color);
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..strokeWidth = 1;
    for (var x = 0.0; x < size.width; x += 9) {
      canvas.drawLine(Offset(x, .5), Offset(x + 5, .5), paint);
    }
  }

  @override
  bool shouldRepaint(TearLine old) => old.color != color;
}
