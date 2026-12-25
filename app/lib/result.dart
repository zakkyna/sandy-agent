/// A file Sandy made, as the person gets it: the picture of its first page and,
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
    this.picture,
  });
  final MadeFile file;

  /// The first page, or the picture itself. Null when there is none to show.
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
          if (picture != null)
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
    return Align(
      alignment: AlignmentDirectional.topStart,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 420),
        child: DecoratedBox(
          decoration: BoxDecoration(
            color: c.raised,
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
              children: [
                if (picture != null)
                  _Page(
                    picture: picture!,
                    label: t.pagePicture(file.name),
                    // A page is paper; a photo is shown whole.
                    whole: file.pages == null,
                    onOpen: openable ? onOpen : null,
                  ),
                slip,
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// The top of the first page, or the whole of a picture.
class _Page extends StatelessWidget {
  const _Page({
    required this.picture,
    required this.label,
    required this.whole,
    required this.onOpen,
  });
  final ImageProvider picture;
  final String label;
  final bool whole;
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
          height: 240,
          // Paper stays white in the dark theme too.
          color: const Color(0xFFFFFFFF),
          child: Image(
            image: picture,
            fit: whole ? BoxFit.contain : BoxFit.fitWidth,
            alignment: whole ? Alignment.center : Alignment.topCenter,
            filterQuality: FilterQuality.medium,
            errorBuilder: (context, _, _) => Center(
              child: Padding(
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
