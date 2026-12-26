/// Attached files as sheets of paper that stand in the upper edge of the box,
/// each with its real first page, and the box that waits for files to fall.
library;

import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'composer.dart' show isDesktop;
import 'draft.dart';
import 'files.dart';
import 'l10n/app_localizations.dart';
import 'ports.dart';
import 'theme.dart';

/// Paper stays light in the dark, and what is written on it stays dark.
Color _paper(BuildContext context) =>
    Theme.of(context).brightness == Brightness.dark
    ? const Color(0xFFF4F6F2)
    : const Color(0xFFFFFFFF);

BoxDecoration _paperSheet(BuildContext context) => BoxDecoration(
  color: _paper(context),
  borderRadius: BorderRadius.circular(2),
  boxShadow: Theme.of(context).brightness == Brightness.dark
      ? const [
          BoxShadow(
            color: Color.fromRGBO(0, 0, 0, .35),
            blurRadius: 16,
            offset: Offset(0, 6),
          ),
        ]
      : const [
          BoxShadow(
            color: Color.fromRGBO(20, 36, 31, .10),
            blurRadius: 2,
            offset: Offset(0, 1),
          ),
          BoxShadow(
            color: Color.fromRGBO(20, 36, 31, .10),
            blurRadius: 16,
            offset: Offset(0, 6),
          ),
        ],
);

/// The first pages of attached files, each asked for once. A file that is chosen
/// again is another one, as it may have changed meanwhile.
class Previews extends ChangeNotifier {
  Previews(this.port);
  final Previewer? port;
  final _made = <String, Preview?>{};
  bool _disposed = false;

  Preview? of(Ref file) {
    final handle = file.handle;
    if (port == null || handle == null) return null;
    if (!_made.containsKey(file.id)) {
      _made[file.id] = null;
      _ask(file, handle);
    }
    return _made[file.id];
  }

  Future<void> _ask(Ref file, String handle) async {
    try {
      final made = await port!.preview(
        IncomingFile(
          file.label,
          file.size ?? 0,
          handle,
          id: file.id,
          version: file.version,
        ),
      );
      if (_disposed || made == null) return;
      _made[file.id] = made;
      notifyListeners();
    } on Exception {
      // The sheet says the kind of file in words.
    }
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}

/// One attached file as its sheet shows it.
class Sheet {
  const Sheet(this.file, this.fact, {this.picture, this.attention = false});
  final Ref file;

  /// One thing about it, below its name.
  final String fact;

  /// Its first page. Null when nothing can picture it.
  final ImageProvider? picture;
  final bool attention;
}

/// The size of the sheets on this screen, in one place, as the box has to leave
/// room for them.
class SheetSize {
  /// In little [room] the pages are cut lower, so that the words and the
  /// buttons below them still fit.
  SheetSize.of(BuildContext context, this._room)
    : _window = MediaQuery.sizeOf(context).width,
      _scaler = MediaQuery.textScalerOf(context);
  final double _window;
  final TextScaler _scaler;
  final double _room;

  bool get _narrow => _window <= 480;

  /// So that three sheets stand side by side on the smallest phones too.
  bool get _slim => _window < 372;

  double get width => _slim
      ? 88
      : _narrow
      ? 96
      : 112;
  double get page =>
      (_room - over - _words).clamp(40, _narrow ? 113.0 : 132.0).toDouble();
  double get gap => _slim
      ? 6
      : _narrow
      ? 4
      : 20;
  double get side => _narrow ? 14 : 20;

  /// The words may be a little wider than a narrow page, and larger letters get
  /// a wider column, so that a name can still be told.
  double get column =>
      (_narrow ? width + (_slim ? 10 : 8) : width) *
      (_scaler.scale(10) / 10).clamp(1, 1.5);

  /// Room above the pages for the button that takes one away.
  static const over = 22.0;

  /// How far the row stands out above the edge of the box.
  double get rise => over + math.min(52, page * .4);

  /// The name and the fact, with the space around them.
  double get _words => 10 + _scaler.scale(13) * 1.4 * 2 + 10;
  double get height => over + page + _words;
}

/// The row of sheets. They are put in another order by dragging, by their menu,
/// or with Alt and an arrow. Delete removes the one with the keyboard.
class Sheets extends StatefulWidget {
  const Sheets({
    super.key,
    required this.sheets,
    required this.size,
    required this.node,
    required this.onMove,
    required this.onRemove,
    required this.onReplace,
    required this.onMenu,
  });
  final List<Sheet> sheets;
  final SheetSize size;

  /// The focus of a sheet, kept by the screen.
  final FocusNode Function(String id) node;
  final void Function(String id, int to) onMove;
  final ValueChanged<String> onRemove;

  /// Null without a file picker.
  final ValueChanged<String>? onReplace;

  /// Told when a menu opens and closes.
  final ValueChanged<bool> onMenu;

  @override
  State<Sheets> createState() => _SheetsState();
}

class _SheetsState extends State<Sheets> {
  final _scroll = ScrollController();

  @override
  void didUpdateWidget(Sheets old) {
    super.didUpdateWidget(old);
    if (widget.sheets.length <= old.sheets.length) return;
    // What was just added is seen, also behind many others.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && _scroll.hasClients) {
        _scroll.jumpTo(_scroll.position.maxScrollExtent);
      }
    });
  }

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final size = widget.size;
    final sheets = widget.sheets;
    final desktop = isDesktop(Theme.of(context).platform);
    return SizedBox(
      height: size.height,
      child: Scrollbar(
        controller: _scroll,
        // A mouse has no other sign that there are more.
        thumbVisibility: desktop,
        child: ReorderableList(
          controller: _scroll,
          scrollDirection: Axis.horizontal,
          padding: EdgeInsets.symmetric(horizontal: size.side),
          itemCount: sheets.length,
          onReorderItem: (from, to) => widget.onMove(sheets[from].file.id, to),
          // Held above the app, where the buttons of a sheet have nothing to
          // stand on. It lies there as it is, without a shadow around it.
          proxyDecorator: (sheet, _, _) =>
              Material(type: MaterialType.transparency, child: sheet),
          itemBuilder: (context, i) {
            final id = sheets[i].file.id;
            final view = _SheetView(
              sheet: sheets[i],
              index: i,
              count: sheets.length,
              size: size,
              node: widget.node(id),
              onMove: (to) => widget.onMove(id, to),
              onRemove: () => widget.onRemove(id),
              onReplace: widget.onReplace == null
                  ? null
                  : () => widget.onReplace!(id),
              onMenu: widget.onMenu,
            );
            final placed = Padding(
              padding: EdgeInsetsDirectional.only(
                end: i == sheets.length - 1 ? 0 : size.gap,
              ),
              child: view,
            );
            return KeyedSubtree(
              key: ValueKey(id),
              child: sheets.length < 2
                  ? placed
                  : desktop
                  ? ReorderableDragStartListener(index: i, child: placed)
                  : ReorderableDelayedDragStartListener(
                      index: i,
                      child: placed,
                    ),
            );
          },
        ),
      ),
    );
  }
}

/// How each sheet leans, so that a row looks put down by hand.
const _tilts = [-1.6, 1.2, -.6];

class _SheetView extends StatelessWidget {
  const _SheetView({
    required this.sheet,
    required this.index,
    required this.count,
    required this.size,
    required this.node,
    required this.onMove,
    required this.onRemove,
    required this.onReplace,
    required this.onMenu,
  });
  final Sheet sheet;
  final int index, count;
  final SheetSize size;
  final FocusNode node;
  final ValueChanged<int> onMove;
  final VoidCallback onRemove;
  final VoidCallback? onReplace;
  final ValueChanged<bool> onMenu;

  KeyEventResult _onKey(FocusNode node, KeyEvent event) {
    if (event is! KeyDownEvent) return KeyEventResult.ignored;
    final key = event.logicalKey;
    final alt = HardwareKeyboard.instance.isAltPressed;
    final before =
        key == LogicalKeyboardKey.arrowUp ||
        key == LogicalKeyboardKey.arrowLeft;
    final after =
        key == LogicalKeyboardKey.arrowDown ||
        key == LogicalKeyboardKey.arrowRight;
    if (alt && before) {
      onMove(index - 1);
    } else if (alt && after) {
      onMove(index + 1);
    } else if (node.hasPrimaryFocus &&
        (key == LogicalKeyboardKey.delete ||
            key == LogicalKeyboardKey.backspace)) {
      onRemove();
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final file = sheet.file;
    final name = file.unavailable ? t.unavailableItem : file.label;

    PopupMenuItem<VoidCallback> item(
      String key,
      String label,
      VoidCallback? run,
    ) => PopupMenuItem(
      key: Key(key),
      enabled: run != null,
      value: run,
      child: Text(label),
    );

    Widget page = ListenableBuilder(
      listenable: node,
      builder: (context, child) => Container(
        width: size.width,
        height: size.page,
        clipBehavior: Clip.antiAlias,
        decoration: _paperSheet(context),
        foregroundDecoration: node.hasPrimaryFocus
            ? BoxDecoration(
                border: Border.all(color: SandyColors.light.accent, width: 3),
                borderRadius: BorderRadius.circular(2),
              )
            : null,
        child: child,
      ),
      child: _page(context, name),
    );
    if (count > 1 || onReplace != null) {
      page = PopupMenuButton<VoidCallback>(
        key: Key('options-${file.id}'),
        tooltip: t.fileOptions(name),
        padding: EdgeInsets.zero,
        position: PopupMenuPosition.under,
        onOpened: () => onMenu(true),
        onCanceled: () => onMenu(false),
        onSelected: (run) {
          run();
          onMenu(false);
        },
        itemBuilder: (context) => [
          item('replace', t.replace, onReplace),
          if (count > 1) ...[
            item(
              'left',
              t.moveLeft,
              index > 0 ? () => onMove(index - 1) : null,
            ),
            item(
              'right',
              t.moveRight,
              index < count - 1 ? () => onMove(index + 1) : null,
            ),
          ],
        ],
        child: page,
      );
    }

    // A finger needs more room than what is drawn.
    final target = isDesktop(Theme.of(context).platform) ? 32.0 : 48.0;
    return Focus(
      focusNode: node,
      onKeyEvent: _onKey,
      child: SizedBox(
        width: size.column,
        child: Stack(
          clipBehavior: Clip.none,
          children: [
            Positioned(
              left: 0,
              top: SheetSize.over,
              child: Transform.rotate(
                angle: _tilts[index % _tilts.length] * math.pi / 180,
                child: page,
              ),
            ),
            Positioned(
              left: 0,
              right: 0,
              top: SheetSize.over + size.page + 10,
              child: MergeSemantics(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    _Name(
                      name,
                      style: text.bodySmall!.copyWith(
                        fontWeight: FontWeight.w500,
                        color: file.unavailable ? c.attention : null,
                      ),
                    ),
                    Text(
                      sheet.fact,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: text.bodySmall!.copyWith(
                        color: sheet.attention ? c.attention : c.muted,
                      ),
                    ),
                  ],
                ),
              ),
            ),
            Positioned(
              left: size.width - 2 - target / 2,
              top: SheetSize.over + 2 - target / 2,
              child: _Away(
                key: Key('remove-${file.id}'),
                word: t.removeNamed(name),
                target: target,
                onPressed: onRemove,
              ),
            ),
          ],
        ),
      ),
    );
  }

  /// The first page, or the kind of file in words where nothing pictures it.
  Widget _page(BuildContext context, String name) {
    final t = AppLocalizations.of(context);
    const ink = SandyColors.light;
    final plain = Padding(
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (size.page >= 72)
            Icon(fileIcon(sheet.file.label), size: 24, color: ink.accent),
          const Spacer(),
          // The sheet does not grow with the letters.
          Text(
            sheetKind(t, sheet.file.label),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            textScaler: TextScaler.noScaling,
            style: Theme.of(context).textTheme.bodyLarge!
                .copyWith(color: ink.ink, fontWeight: FontWeight.w600),
          ),
        ],
      ),
    );
    return ExcludeSemantics(
      child: switch (sheet.picture) {
        null => plain,
        final picture => Image(
          image: picture,
          fit: BoxFit.cover,
          alignment: Alignment.topCenter,
          errorBuilder: (_, _, _) => plain,
        ),
      },
    );
  }
}

/// One line of a file's name. A long one loses its middle, so that the end and
/// with it the type stay.
class _Name extends StatelessWidget {
  const _Name(this.name, {required this.style});
  final String name;
  final TextStyle style;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, room) {
      final painter = TextPainter(
        textDirection: Directionality.of(context),
        textScaler: MediaQuery.textScalerOf(context),
        maxLines: 1,
      );
      final full = DefaultTextStyle.of(context).style.merge(style);
      bool fits(String words) {
        painter
          ..text = TextSpan(text: words, style: full)
          ..layout();
        return painter.width <= room.maxWidth;
      }

      var shown = name;
      if (!fits(name)) {
        final letters = name.characters;
        final dot = name.lastIndexOf('.');
        // The type, and two letters before it where the name has a type. A
        // type has no space in it.
        final type = dot < 0 ? '' : name.substring(dot);
        final kind = type.contains(' ') ? 0 : type.characters.length;
        final tail = letters
            .takeLast(math.min(kind + 2, letters.length ~/ 2))
            .string;
        var head = letters.length - tail.characters.length;
        do {
          shown = '${letters.take(--head)}\u2026$tail';
        } while (head > 1 && !fits(shown));
      }
      painter.dispose();
      return Text(
        shown,
        semanticsLabel: name,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: style,
      );
    },
  );
}

/// The round button that takes a sheet out of the box.
class _Away extends StatelessWidget {
  const _Away({
    super.key,
    required this.word,
    required this.target,
    required this.onPressed,
  });
  final String word;
  final double target;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    return IconButton(
      tooltip: word,
      onPressed: onPressed,
      padding: EdgeInsets.zero,
      style: IconButton.styleFrom(
        minimumSize: Size.square(target),
        maximumSize: Size.square(target),
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
        shape: const CircleBorder(),
      ),
      icon: Container(
        width: 24,
        height: 24,
        decoration: BoxDecoration(
          color: c.raised,
          shape: BoxShape.circle,
          border: Border.all(color: c.line),
          boxShadow: const [
            BoxShadow(
              color: Color.fromRGBO(20, 36, 31, .18),
              blurRadius: 3,
              offset: Offset(0, 1),
            ),
          ],
        ),
        child: Icon(Icons.close, size: 14, color: c.ink),
      ),
    );
  }
}

/// What the box turns into while [count] files are held over the window.
class DropHere extends StatelessWidget {
  const DropHere(this.count, {super.key});
  final int count;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final narrow = MediaQuery.sizeOf(context).width <= 480;
    final words = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(t.dropHere, style: text.headlineSmall),
        const SizedBox(height: 4),
        Text(
          '${t.dropCount(count)}\n${t.dropNotSent}',
          style: text.bodyLarge!.copyWith(color: c.ink2),
        ),
      ],
    );
    final fan = SizedBox(
      width: narrow ? 150 : 200,
      height: narrow ? 118 : 150,
      child: _Fan(math.min(count, 3)),
    );
    return Semantics(
      liveRegion: true,
      container: true,
      child: Container(
        key: const Key('drop-here'),
        constraints: const BoxConstraints(minHeight: 216),
        padding: EdgeInsets.symmetric(horizontal: narrow ? 20 : 40),
        decoration: BoxDecoration(
          color: c.docket,
          borderRadius: BorderRadius.circular(16),
          border: Border.all(color: c.accent, width: 2),
        ),
        child: narrow
            ? Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  // Large letters need the room more than the drawing.
                  Flexible(
                    child: Transform.translate(
                      offset: const Offset(0, -12),
                      child: fan,
                    ),
                  ),
                  words,
                  const SizedBox(height: 20),
                ],
              )
            : Row(
                children: [
                  Transform.translate(offset: const Offset(0, -40), child: fan),
                  const SizedBox(width: 40),
                  Expanded(
                    child: Padding(
                      padding: const EdgeInsets.symmetric(vertical: 20),
                      child: words,
                    ),
                  ),
                ],
              ),
      ),
    );
  }
}

/// As many sheets as are held, up to three, spread like a hand of cards. What
/// is on them is not known yet, so they are drawings.
class _Fan extends StatelessWidget {
  const _Fan(this.count);
  final int count;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, room) {
      final height = room.maxHeight;
      final width = height * 118 / 150;
      final angles = switch (count) {
        1 => const [-3.0],
        2 => const [-9.0, 6.0],
        _ => const [-13.0, -1.0, 11.0],
      };
      return Stack(
        clipBehavior: Clip.none,
        children: [
          for (final (i, angle) in angles.indexed)
            Positioned(
              left: (room.maxWidth - width) / 2,
              top: 0,
              width: width,
              height: height,
              child: Transform.rotate(
                angle: angle * math.pi / 180,
                origin: Offset(0, height * .6),
                child: DecoratedBox(
                  decoration: _paperSheet(context),
                  child: CustomPaint(painter: _Drawn(angles.length - 1 - i)),
                ),
              ),
            ),
        ],
      );
    },
  );
}

/// A sheet nobody has looked at yet: a table, a photo or a letter.
class _Drawn extends CustomPainter {
  const _Drawn(this.kind);
  final int kind;

  @override
  void paint(Canvas canvas, Size size) {
    const c = SandyColors.light;
    final line = Paint()..color = c.ink.withValues(alpha: .16);
    final strong = Paint()..color = c.ink.withValues(alpha: .55);
    final u = size.width / 118;
    void bar(double x, double y, double width, double height, Paint paint) =>
        canvas.drawRRect(
          RRect.fromRectAndRadius(
            Rect.fromLTWH(x * u, y * u, width * u, height * u),
            const Radius.circular(1),
          ),
          paint,
        );
    switch (kind) {
      case 0:
        bar(10, 12, 98, 15, Paint()..color = c.docket);
        for (var row = 0; row < 8; row++) {
          final y = 18.0 + row * 15;
          bar(14, y, 8, 3, row == 0 ? strong : line);
          bar(32, y, 30 + (row * 7 % 14), 3, row == 0 ? strong : line);
          bar(86, y, 14, 3, row == 0 ? strong : line);
          bar(10, y + 9, 98, .8, line);
        }
      case 1:
        final all = Offset.zero & size;
        canvas.drawRect(all, Paint()..color = const Color(0xFFB9C6B9));
        canvas.drawRect(
          Rect.fromLTRB(0, size.height * .78, size.width, size.height),
          Paint()..color = const Color(0xFF7E8C7C),
        );
        canvas.drawCircle(
          Offset(86 * u, 34 * u),
          11 * u,
          Paint()..color = const Color(0xFFF2EFDF),
        );
        canvas.drawPath(
          Path()
            ..moveTo(0, size.height * .78)
            ..lineTo(40 * u, 62 * u)
            ..lineTo(68 * u, 92 * u)
            ..lineTo(84 * u, 76 * u)
            ..lineTo(size.width, size.height * .74)
            ..lineTo(size.width, size.height * .78)
            ..close(),
          Paint()..color = const Color(0xFF5F7466),
        );
      default:
        bar(14, 18, 52, 5, strong);
        for (var row = 0; row < 9; row++) {
          bar(14, 34.0 + row * 11, row % 4 == 3 ? 50 : 90, 3, line);
        }
    }
  }

  @override
  bool shouldRepaint(_Drawn old) => old.kind != kind;
}
