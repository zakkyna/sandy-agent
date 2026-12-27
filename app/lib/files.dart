/// What the screen says of a file: its kind, its size and where it stands.
library;

import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

import 'draft.dart';
import 'l10n/app_localizations.dart';
import 'ports.dart' show thisComputer;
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
  'changed' => t.failChanged,
  'locked' => t.failLocked,
  'missing' => t.failMissing,
  'empty' => t.failEmpty,
  _ => t.failInterrupted,
};

/// The computer's name as the screen says it.
String computerName(AppLocalizations t, String computer) =>
    computer == thisComputer || computer.startsWith('$thisComputer:')
    ? t.thisComputer
    : computer;

/// Where an item of a draft, or one already on the computer, stands in words.
String itemState(AppLocalizations t, Ref file, String computer) {
  final detail = file.detail ?? '';
  return switch (file.elsewhere(computer) ? 'attached' : file.state) {
    'available' => t.stateAvailable(computerName(t, computer)),
    'readable' when detail.startsWith('sheets:') => t.coverageSheets(
      detail.substring(7),
    ),
    'readable' when detail == 'textOnly' => t.coverageTextOnly,
    'readable' when detail == 'noReader' => t.coverageNoReader,
    'readable' => t.coverageAll,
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

/// The kind of a file in a word a person knows, by the ending of its name. Null
/// for a kind that has none, where the size says enough.
String? kindWord(AppLocalizations t, String name) =>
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
      'zip' => 'Zip',
      'mp4' || 'mov' => t.kindVideo,
      'mp3' || 'm4a' || 'wav' => t.kindSound,
      _ => null,
    };

/// The kind of an attached file, as a word that stands by itself.
String sheetKind(AppLocalizations t, String name) {
  final kind = kindWord(t, name) ?? t.kindFile;
  return kind == t.kindPicture ? t.kindPhoto : kind;
}

/// The kind of an attached file and one thing that was counted: its pages, else
/// its size.
String fileFact(
  AppLocalizations t,
  String name,
  String language, {
  int? size,
  int? pages,
}) {
  final kind = sheetKind(t, name);
  if (kind == t.kindPhoto) return kind;
  final counted = pages != null
      ? t.pageCount(pages)
      : size == null
      ? null
      : size >= 1024 && size < 1024 * 1024
      ? '${(size / 1024).round()} KB'
      : formatSize(size, language);
  return [kind, ?counted].join(', ');
}

/// The icon of a file, with its name and where it stands.
class FileSummary extends StatelessWidget {
  const FileSummary({
    super.key,
    required this.icon,
    required this.name,
    required this.status,
    this.attention = false,
  });
  final IconData icon;
  final String name;
  final String status;

  /// The person has to do something about it.
  final bool attention;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    return Row(
      children: [
        Icon(icon, size: 20, color: c.ink2),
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
                if (status.isNotEmpty)
                  Text(
                    status,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: text.bodySmall!.copyWith(
                      color: attention ? c.attention : c.muted,
                    ),
                  ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}
