/// Attached files as one quiet list, with what each one needs next.
library;

import 'package:flutter/services.dart';
import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

import 'composer.dart' show isDesktop;
import 'draft.dart';
import 'l10n/app_localizations.dart';
import 'theme.dart';

String formatSize(int bytes, String language) {
  if (bytes < 1024) return '$bytes B';
  final format = NumberFormat.decimalPatternDigits(
    locale: language,
    decimalDigits: 1,
  );
  return bytes < 1024 * 1024
      ? '${format.format(bytes / 1024)} KB'
      : '${format.format(bytes / (1024 * 1024))} MB';
}

String failureReason(AppLocalizations t, String? detail) => switch (detail) {
  'tooLarge' => t.failTooLarge,
  'damaged' => t.failDamaged,
  'locked' => t.failLocked,
  'missing' => t.failMissing,
  _ => t.failInterrupted,
};

/// Retrying helps only when the copy itself stopped.
bool canRetry(Ref file) =>
    file.state == 'failed' &&
    (file.detail == null || file.detail == 'interrupted');

/// Where an item stands, in words.
String itemState(AppLocalizations t, Ref file, String computer) {
  final detail = file.detail ?? '';
  return switch (file.state) {
    'transferring' => t.stateCopying(
      computer,
      '${(file.progress * 100).round()}',
    ),
    'available' => t.stateAvailable(computer),
    'readable' when detail.startsWith('sheets:') => t.coverageSheets(
      detail.substring(7),
    ),
    'readable' when detail == 'textOnly' => t.coverageTextOnly,
    'readable' when detail == 'noReader' => t.coverageNoReader,
    'readable' => t.coverageAll,
    'failed' => failureReason(t, file.detail),
    _ => t.stateAttached,
  };
}

IconData fileIcon(String name) {
  final dot = name.lastIndexOf('.');
  return switch (dot < 0 ? '' : name.substring(dot + 1).toLowerCase()) {
    'png' || 'jpg' || 'jpeg' || 'heic' || 'gif' => Icons.image_outlined,
    'mp3' || 'm4a' || 'wav' => Icons.graphic_eq,
    'mp4' || 'mov' => Icons.movie_outlined,
    'zip' || '7z' || 'rar' => Icons.folder_zip_outlined,
    _ => Icons.description_outlined,
  };
}

/// One file. Alt with an arrow moves it and Delete removes it.
class FileRow extends StatelessWidget {
  const FileRow({
    super.key,
    required this.file,
    required this.index,
    required this.count,
    required this.computer,
    required this.focusNode,
    required this.onMove,
    required this.onRemove,
    required this.onRetry,
    required this.onReplace,
  });
  final Ref file;
  final int index;
  final int count;
  final String computer;
  final FocusNode focusNode;
  final ValueChanged<int> onMove;
  final VoidCallback onRemove;
  final VoidCallback onRetry;

  /// Null without a file picker.
  final VoidCallback? onReplace;

  KeyEventResult _onKey(FocusNode node, KeyEvent event) {
    if (event is! KeyDownEvent) return KeyEventResult.ignored;
    final key = event.logicalKey;
    final alt = HardwareKeyboard.instance.isAltPressed;
    if (alt && key == LogicalKeyboardKey.arrowUp) {
      onMove(index - 1);
    } else if (alt && key == LogicalKeyboardKey.arrowDown) {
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
    final desktop = isDesktop(Theme.of(context).platform);
    final language = Localizations.localeOf(context).languageCode;
    final failed = file.state == 'failed';
    final wide = MediaQuery.sizeOf(context).width >= 900;
    Widget worded(String word, IconData icon) => Padding(
      padding: const EdgeInsets.all(8),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(icon, size: 20, color: c.ink2),
          const SizedBox(width: 4),
          Text(word, style: text.bodySmall!.copyWith(color: c.ink2)),
        ],
      ),
    );
    final status = [
      // A failure needs the words more than the size.
      if (file.size case final int size when file.state != 'failed')
        formatSize(size, language),
      itemState(t, file, computer),
    ].join(', ');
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

    return Focus(
      focusNode: focusNode,
      onKeyEvent: _onKey,
      child: ListenableBuilder(
        listenable: focusNode,
        builder: (context, child) => Material(
          color: focusNode.hasPrimaryFocus ? c.docket : Colors.transparent,
          shape: Border(bottom: BorderSide(color: c.line)),
          child: child,
        ),
        child: Stack(
          children: [
            ConstrainedBox(
              constraints: BoxConstraints(minHeight: desktop ? 44 : 56),
              child: Padding(
                padding: const EdgeInsetsDirectional.only(start: 4),
                child: Row(
                  children: [
                    SizedBox(
                      width: 24,
                      child: Text(
                        '${index + 1}',
                        textAlign: TextAlign.end,
                        style: text.bodySmall!.copyWith(color: c.muted),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Icon(fileIcon(file.label), size: 20, color: c.ink2),
                    const SizedBox(width: 8),
                    Expanded(
                      child: MergeSemantics(
                        child: Column(
                          mainAxisSize: MainAxisSize.min,
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              name,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: text.bodyMedium,
                            ),
                            Text(
                              status,
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                              style: text.bodySmall!.copyWith(
                                color: failed ? c.attention : c.muted,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                    if (failed)
                      TextButton(
                        key: Key('next-${file.id}'),
                        onPressed: canRetry(file)
                            ? onRetry
                            : onReplace ?? onRemove,
                        child: Text(
                          canRetry(file)
                              ? t.retry
                              : onReplace != null
                              ? t.replace
                              : t.remove,
                        ),
                      ),
                    PopupMenuButton<VoidCallback>(
                      key: Key('options-${file.id}'),
                      tooltip: t.fileOptions(name),
                      icon: wide ? null : const Icon(Icons.more_horiz),
                      child: wide ? worded(t.more, Icons.more_horiz) : null,
                      onSelected: (run) => run(),
                      itemBuilder: (context) => [
                        item('replace', t.replace, onReplace),
                        item(
                          'up',
                          t.moveUp,
                          index > 0 ? () => onMove(index - 1) : null,
                        ),
                        item(
                          'down',
                          t.moveDown,
                          index < count - 1 ? () => onMove(index + 1) : null,
                        ),
                        item('remove', t.remove, onRemove),
                      ],
                    ),
                    ReorderableDragStartListener(
                      index: index,
                      child: Tooltip(
                        message: t.dragToReorder,
                        child: wide
                            ? worded(t.move, Icons.drag_handle)
                            : SizedBox(
                                width: 40,
                                height: 48,
                                child: Icon(
                                  Icons.drag_handle,
                                  size: 20,
                                  color: c.muted,
                                ),
                              ),
                      ),
                    ),
                  ],
                ),
              ),
            ),
            // Drawn over the row, so copying never moves anything.
            if (file.state == 'transferring')
              Positioned(
                left: 40,
                right: 0,
                bottom: 0,
                child: LinearProgressIndicator(
                  value: file.progress,
                  minHeight: 2,
                  backgroundColor: c.line,
                ),
              ),
          ],
        ),
      ),
    );
  }
}
