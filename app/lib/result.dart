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
    this.saysOpenOnlyLooks = true,
  });

  /// Saves the file where the person says. Null where nothing can be saved, and
  /// then the folder of its copy can be opened instead.
  final VoidCallback? onSave;
  final ValueChanged<String>? onShow;
  final Kept? kept;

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
    Widget button(String what, String word, VoidCallback run, bool first) {
      final key = Key('$what-${file.fileId}');
      return first
          ? FilledButton(key: key, onPressed: run, child: Text(word))
          : TextButton(key: key, onPressed: run, child: Text(word));
    }

    final save = onSave;
    final actions = [
      if (save != null) button('save', t.save, save, true),
      if (openable) button('open', t.openFile, onOpen, save == null),
      if (save == null) button('reveal', t.showInFinder, onReveal, !openable),
    ];
    final slip = Material(
      color: c.raised,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (hasPicture)
            CustomPaint(
              size: const Size.fromHeight(1),
              painter: _TearLine(c.muted),
            ),
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 16, 20, 16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Icon(fileIcon(file.name), size: 24, color: c.accent),
                    const SizedBox(width: 12),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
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
                            style: text.bodySmall!.copyWith(
                              color: c.muted,
                              fontFamily: monoFamily,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ],
                ),
                if (file.changed case final changed?)
                  Padding(
                    padding: const EdgeInsets.only(top: 8),
                    child: _Changes(
                      changed,
                      fileId: file.fileId,
                      open: changesOpen,
                      onToggle: onChanges,
                    ),
                  ),
                const SizedBox(height: 12),
                Wrap(spacing: 8, runSpacing: 4, children: actions),
                if (save != null)
                  _AfterSave(
                    id: file.fileId,
                    kept: kept,
                    count: 1,
                    note: saysOpenOnlyLooks && openable
                        ? t.openOnlyLooks
                        : null,
                    onShow: onShow,
                  ),
              ],
            ),
          ),
        ],
      ),
    );
    return _Paper([
      if (hasPicture)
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
class _Paper extends StatelessWidget {
  const _Paper(this.children);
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

    return _Paper([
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
                    ),
                  ],
                ),
              ),
              CustomPaint(
                size: const Size.fromHeight(1),
                painter: _TearLine(c.muted),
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
            if (openable) ...[
              TextButton(
                key: Key('open-${file.fileId}'),
                onPressed: () => onOpen(file),
                child: Text(t.openFile),
              ),
              IconButton(
                key: Key('save-${file.fileId}'),
                tooltip: t.save,
                onPressed: () => save(file),
                icon: const Icon(Icons.save_alt),
              ),
            ] else
              TextButton(
                key: Key('save-${file.fileId}'),
                onPressed: () => save(file),
                child: Text(t.save),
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
              if (changed != null)
                _Changes(
                  changed,
                  fileId: file.fileId,
                  open: changesOpen(file),
                  onToggle: () => onChanges(file),
                ),
              if (came != null)
                _AfterSave(
                  id: file.fileId,
                  kept: came,
                  count: 1,
                  onShow: onShow,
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
  });
  final int count;
  final VoidCallback onOpen;
  final VoidCallback? onSave;
  final ValueChanged<String> onShow;
  final Kept? kept;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final open = Text(t.openAll(count));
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
                onPressed: save,
                child: Text(t.save),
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
            onShow: onShow,
          ),
      ],
    );
  }
}

/// Below the buttons: where the saved files are or why they were not saved, and
/// before that [note].
class _AfterSave extends StatelessWidget {
  const _AfterSave({
    required this.id,
    required this.kept,
    required this.count,
    required this.onShow,
    this.note,
  });
  final String id;
  final Kept? kept;
  final int count;
  final ValueChanged<String>? onShow;
  final String? note;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final style = Theme.of(context).textTheme.bodySmall!;
    final came = kept;
    if (came == null) {
      return note == null
          ? const SizedBox.shrink()
          : Padding(
              padding: const EdgeInsets.only(top: 8),
              child: Text(note!, style: style.copyWith(color: c.muted)),
            );
    }
    final place = came.place;
    final String words;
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
    } else if (place.name case final name?) {
      words = t.savedAs(place.folder, name);
    } else {
      words = t.savedIn(place.folder);
    }
    return Padding(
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
  }
}

/// What the program found changed in a file: one line that opens to the lines,
/// before and now. It is Sandy's finding, not the AI's.
class _Changes extends StatelessWidget {
  const _Changes(
    this.changed, {
    required this.fileId,
    required this.open,
    required this.onToggle,
  });
  final Changed changed;
  final String fileId;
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
                key: Key('changes-$fileId'),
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
                    Flexible(child: Text(t.changesFound(against, counts))),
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
    required this.height,
  });
  final ImageProvider? picture;
  final String label;
  final VoidCallback? onOpen;
  final double height;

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
          // A low page keeps its size by a narrower mat.
          padding: EdgeInsets.all(height < 200 ? 8 : 16),
          color: SandyColors.of(context).muted.withValues(alpha: .14),
          child: picture == null
              ? null
              : Center(
                  // Paper stays white in the dark theme too.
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
  );
}

/// Where the slip would tear off the page.
class _TearLine extends CustomPainter {
  const _TearLine(this.color);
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
  bool shouldRepaint(_TearLine old) => old.color != color;
}
