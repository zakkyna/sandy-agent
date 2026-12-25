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
  });
  final MadeFile file;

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
  });
  final List<MadeFile> files;
  final bool Function(String folder) isOpen;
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
    return Padding(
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
  }
}

/// The whole first page, or the whole of a picture, scaled to lie on a mat.
class _Page extends StatelessWidget {
  const _Page({
    required this.picture,
    required this.label,
    required this.onOpen,
  });
  final ImageProvider? picture;
  final String label;
  final VoidCallback? onOpen;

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
          height: 360,
          padding: const EdgeInsets.all(16),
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
