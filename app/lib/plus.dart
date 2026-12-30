/// The menu of the plus: what can be added to a request.
library;

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'files.dart';
import 'l10n/app_localizations.dart';
import 'question.dart' show eitherOf;
import 'theme.dart';

/// One choice: a picture of it, its word, and a line that explains it.
class MenuRow extends StatelessWidget {
  const MenuRow({
    super.key,
    this.icon,
    this.leading,
    required this.label,
    this.detail,
    this.focusNode,
    this.selected = false,
    this.toggled,
    this.trailing,
    required this.onTap,
  });
  final IconData? icon;

  /// In the place of [icon].
  final Widget? leading;
  final String label;
  final String? detail;
  final FocusNode? focusNode;

  /// The choice that is in force.
  final bool selected;

  /// For a switch, whether it is on.
  final bool? toggled;
  final Widget? trailing;

  /// Null for something that cannot be used now.
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final off = onTap == null;
    return MergeSemantics(
      child: Semantics(
        button: toggled == null,
        enabled: !off,
        selected: selected,
        toggled: toggled,
        child: Material(
          color: selected ? c.docket : Colors.transparent,
          borderRadius: BorderRadius.circular(8),
          child: InkWell(
            focusNode: focusNode,
            canRequestFocus: !off,
            borderRadius: BorderRadius.circular(8),
            hoverColor: c.docket,
            focusColor: c.docket,
            onTap: onTap,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  leading ??
                      Icon(icon, size: 20, color: off ? c.muted : c.accent),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          children: [
                            Expanded(
                              child: Text(
                                label,
                                style: text.labelLarge!.copyWith(
                                  color: off ? c.muted : c.ink,
                                ),
                              ),
                            ),
                            ?trailing,
                          ],
                        ),
                        if (detail case final detail?)
                          Text(
                            detail,
                            style: text.bodySmall!.copyWith(color: c.muted),
                          ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// A file Sandy made earlier in this chat.
typedef Earlier = ({MadeFile file, ImageProvider? picture, bool added});

/// What the plus offers.
class PlusMenu extends StatefulWidget {
  const PlusMenu({
    super.key,
    required this.onFiles,
    required this.onPhotos,
    required this.onScreen,
    required this.results,
    required this.onResult,
    this.research = false,
    this.onResearch,
    this.onFolder,
    required this.search,
    required this.onSearch,
    this.takesFocus = false,
  });

  /// Null where files cannot be added.
  final VoidCallback? onFiles, onPhotos;

  /// Null on a computer that cannot picture its screen.
  final VoidCallback? onScreen;

  /// Newest first.
  final List<Earlier> results;
  final ValueChanged<MadeFile> onResult;

  /// Whether the next message asks for research.
  final bool research;

  /// Null where there is no research.
  final VoidCallback? onResearch;

  /// Null where no folder can be worked on.
  final VoidCallback? onFolder;

  /// Null from a program that cannot search.
  final Search? search;
  final ValueChanged<bool> onSearch;

  /// Opened from the keyboard, so the keyboard goes on in here.
  final bool takesFocus;

  @override
  State<PlusMenu> createState() => _PlusMenuState();
}

enum _Page { all, photos, results }

class _PlusMenuState extends State<PlusMenu> {
  var _page = _Page.all;
  final _first = FocusNode(debugLabel: 'menu');

  @override
  void initState() {
    super.initState();
    if (widget.takesFocus) _focusFirst();
  }

  @override
  void dispose() {
    _first.dispose();
    super.dispose();
  }

  void _focusFirst() => WidgetsBinding.instance.addPostFrameCallback((_) {
    if (mounted) _first.requestFocus();
  });

  void _show(_Page page) {
    // The row that was pressed goes, and the keyboard with it.
    if (widget.takesFocus) _focusFirst();
    setState(() => _page = page);
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final rows = switch (_page) {
      _Page.all => _all(t),
      _Page.photos => [
        _back(t.plusPhoto),
        MenuRow(
          key: const Key('menu-choose-photos'),
          icon: Icons.photo_library_outlined,
          label: t.choosePhotos,
          onTap: widget.onPhotos,
        ),
        MenuRow(
          key: const Key('menu-screen'),
          icon: Icons.screenshot_monitor_outlined,
          label: t.screenCapture,
          onTap: widget.onScreen,
        ),
      ],
      _Page.results => [
        _back(t.plusResults),
        for (final earlier in widget.results) _result(t, earlier),
      ],
    };
    return SingleChildScrollView(
      padding: const EdgeInsets.all(8),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: rows,
      ),
    );
  }

  Widget _back(String title) => MenuRow(
    key: const Key('menu-back'),
    focusNode: _first,
    icon: Icons.arrow_back,
    label: title,
    onTap: () => _show(_Page.all),
  );

  List<Widget> _all(AppLocalizations t) {
    final files = widget.onFiles;
    final search = widget.search;
    final some = widget.results.isNotEmpty;
    return [
      MenuRow(
        key: const Key('menu-files'),
        focusNode: _first,
        icon: Icons.insert_drive_file_outlined,
        label: t.plusFile,
        detail: files == null ? t.attachUnavailable : null,
        onTap: files,
      ),
      if (widget.onPhotos != null)
        MenuRow(
          key: const Key('menu-photos'),
          icon: Icons.image_outlined,
          label: t.plusPhoto,
          onTap: widget.onScreen == null
              ? widget.onPhotos
              : () => _show(_Page.photos),
        ),
      if (widget.onFolder case final onFolder?)
        MenuRow(
          key: const Key('menu-folder'),
          icon: Icons.folder_outlined,
          label: t.plusFolder,
          detail: t.plusFolderHelp,
          onTap: onFolder,
        ),
      MenuRow(
        key: const Key('menu-results'),
        icon: Icons.history,
        label: t.plusResults,
        detail: some ? t.plusResultsHelp : t.plusResultsNone,
        onTap: some ? () => _show(_Page.results) : null,
      ),
      if (widget.onResearch case final onResearch?)
        MenuRow(
          key: const Key('research-switch'),
          icon: Icons.travel_explore,
          label: t.research,
          detail: t.researchHelp,
          toggled: widget.research,
          trailing: SwitchSign(widget.research),
          onTap: onResearch,
        ),
      if (search != null) ...[
        const Padding(
          padding: EdgeInsets.symmetric(horizontal: 4, vertical: 4),
          child: Divider(),
        ),
        MenuRow(
          key: const Key('search-switch'),
          icon: Icons.language,
          label: t.searchSwitch,
          // Where Sandy no longer asks, the switch is the yes, so it says who
          // gets the words.
          detail: switch (search.state) {
            SearchState.off => t.searchOff,
            SearchState.ask => t.searchAsks,
            // A yes for good is said, not only shown by the switch.
            SearchState.on => [
              t.searchUnasked,
              if (search.readers.isNotEmpty)
                t.searchReaders(eitherOf(t, search.readers)),
            ].join('. '),
          },
          toggled: search.state != SearchState.off,
          trailing: SwitchSign(search.state != SearchState.off),
          onTap: () => widget.onSearch(search.state == SearchState.off),
        ),
      ],
    ];
  }

  Widget _result(AppLocalizations t, Earlier earlier) {
    final file = earlier.file;
    final c = SandyColors.of(context);
    return MenuRow(
      key: Key('result-${file.fileId}'),
      leading: FileSheet(name: file.name, picture: earlier.picture),
      label: file.name,
      detail: [
        fileFact(
          t,
          file.name,
          Localizations.localeOf(context).languageCode,
          size: file.size,
          pages: file.pages,
        ),
        if (file.version > 1) t.versionNumber(file.version),
      ].join(', '),
      trailing: earlier.added
          ? Icon(Icons.check, size: 20, color: c.accent)
          : null,
      onTap: earlier.added ? null : () => widget.onResult(file),
    );
  }
}

class SwitchSign extends StatelessWidget {
  const SwitchSign(this.on, {super.key});
  final bool on;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final still = MediaQuery.disableAnimationsOf(context);
    final scale = MediaQuery.textScalerOf(context);
    return AnimatedContainer(
      duration: still ? Duration.zero : motionDuration,
      curve: motionCurve,
      width: scale.scale(36),
      height: scale.scale(22),
      padding: EdgeInsets.all(scale.scale(3)),
      alignment: on ? Alignment.centerRight : Alignment.centerLeft,
      decoration: BoxDecoration(
        color: on ? c.accent : c.muted,
        borderRadius: BorderRadius.circular(scale.scale(11)),
      ),
      child: Container(
        width: scale.scale(16),
        height: scale.scale(16),
        decoration: BoxDecoration(color: c.raised, shape: BoxShape.circle),
      ),
    );
  }
}

/// A small white sheet with the first page of a file, or the sign of its kind.
class FileSheet extends StatelessWidget {
  const FileSheet({super.key, required this.name, this.picture});
  final String name;
  final ImageProvider? picture;
  @override
  Widget build(BuildContext context) => Container(
    width: 32,
    height: 40,
    clipBehavior: Clip.antiAlias,
    decoration: BoxDecoration(
      color: const Color(0xFFFFFFFF),
      borderRadius: BorderRadius.circular(2),
      border: Border.all(color: SandyColors.of(context).line),
    ),
    child: picture == null
        ? Icon(fileIcon(name), size: 20, color: SandyColors.light.accent)
        : Image(
            image: picture!,
            fit: BoxFit.cover,
            alignment: Alignment.topCenter,
            excludeFromSemantics: true,
            errorBuilder: (_, _, _) => const SizedBox.shrink(),
          ),
  );
}
