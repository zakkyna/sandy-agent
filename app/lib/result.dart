/// A file Sandy made, as the person gets it: its whole first page and,
/// torn off below, a slip with its name and what to do with it.
library;

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'computer.dart' show mayOpen;
import 'files.dart' show fileIcon, formatSize;
import 'l10n/app_localizations.dart';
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
  });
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
    final ending = file.name.contains('.')
        ? file.name.split('.').last.toUpperCase()
        : '';
    final facts = [
      if (ending.isNotEmpty && ending.length <= 5) ending,
      formatSize(file.size, Localizations.localeOf(context).languageCode),
      if ((file.pages ?? 1) > 1) t.pageCount(file.pages!),
    ];
    final reveal = openable
        ? TextButton(
            key: Key('reveal-${file.fileId}'),
            onPressed: onReveal,
            child: Text(t.showInFinder),
          )
        : FilledButton(
            key: Key('reveal-${file.fileId}'),
            onPressed: onReveal,
            child: Text(t.showInFinder),
          );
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
                Wrap(
                  spacing: 8,
                  runSpacing: 4,
                  children: [
                    if (openable)
                      FilledButton(
                        key: Key('open-${file.fileId}'),
                        onPressed: onOpen,
                        child: Text(t.openFile),
                      ),
                    reveal,
                  ],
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
  });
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
                    FilledButton(
                      onPressed: onAll,
                      child: Text(t.openAll(files.length)),
                    ),
                  ],
                ),
              ),
              CustomPaint(
                size: const Size.fromHeight(1),
                painter: _TearLine(c.muted),
              ),
            ],
            for (final (i, MapEntry(:key, :value))
                in folders.entries.indexed) ...[
              if (i > 0) const Divider(),
              folder(key, value),
            ],
            if (shown.isNotEmpty) ...[
              const Divider(),
              for (final file in shown) _row(context, file, 0),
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
          if (openable) ...[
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
    if (changed == null) return row;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        row,
        Padding(
          // Under the name of its file.
          padding: EdgeInsetsDirectional.fromSTEB(44 + indent, 0, 20, 8),
          child: _Changes(
            changed,
            fileId: file.fileId,
            open: changesOpen(file),
            onToggle: () => onChanges(file),
          ),
        ),
      ],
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
