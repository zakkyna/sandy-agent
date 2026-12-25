/// The `/` and `@` suggestions, and the same choices listed for touch.
library;

import 'package:material_ui/material_ui.dart';

import 'catalog.dart';
import 'draft.dart';
import 'l10n/app_localizations.dart';
import 'theme.dart';

/// The open suggestion list: where it was typed and which row is chosen.
class Picker {
  /// Offset of the `/` or `@`. Null while closed.
  int? start;
  String trigger = '@';

  /// `skill` or the id of an action whose own choices are shown.
  String? within;
  List<CatalogItem> items = const [];
  int _index = 0;

  bool get isOpen => start != null;
  int get index => _index;
  CatalogItem? get highlighted => items.isEmpty ? null : items[_index];

  void open(int offset, String char) {
    start = offset;
    trigger = char;
    within = null;
    items = const [];
    _index = 0;
  }

  void close() {
    start = null;
    within = null;
    items = const [];
  }

  /// What was typed after the trigger, or null when the list should close.
  String? query(String text, TextSelection selection) {
    final from = start;
    if (from == null ||
        from >= text.length ||
        text[from] != trigger ||
        !selection.isValid ||
        !selection.isCollapsed ||
        selection.end <= from) {
      return null;
    }
    final query = text.substring(from + 1, selection.end);
    final stops = trigger == '/' ? r'[\n\uFFFC/.:]' : r'[\n\uFFFC@/]';
    return query.length > 40 ||
            query.startsWith(' ') ||
            query.contains(RegExp(stops))
        ? null
        : query;
  }

  /// Takes new results, keeping the chosen row where it is in them.
  void show(List<CatalogItem> next) {
    final chosen = highlighted?.key;
    items = next;
    final at = items.indexWhere((item) => item.key == chosen);
    _index = at < 0 ? 0 : at;
  }

  void move(int by) {
    if (items.isNotEmpty) _index = (_index + by) % items.length;
  }

  /// The choices for [query], from the permitted index and attached files.
  List<CatalogItem> results(
    String query,
    CatalogSnapshot snapshot,
    List<Ref> files,
    String language,
  ) {
    var q = query;
    final skills = snapshot.items.where((i) => i.target == 'skill');
    if (within == 'skill') return rank(skills, q, language);
    if (within != null) {
      return rank(
        actions.firstWhere((a) => a.id == within).children,
        q,
        language,
      );
    }
    if (trigger == '/') {
      return rank(
        actions.where((a) => snapshot.actions.contains(a.id)),
        q,
        language,
        perGroup: actions.length,
      );
    }
    final narrowed = RegExp(
      r'^(skills?|keahlian)( |$)',
      caseSensitive: false,
    ).firstMatch(q);
    if (narrowed != null) {
      return rank(skills, q.substring(narrowed.end), language);
    }
    return rank(
      [
        ...snapshot.items,
        for (final file in files)
          CatalogItem('file', file.id, {'en': file.label}),
      ],
      q,
      language,
    );
  }
}

String groupName(AppLocalizations t, String group) => switch (group) {
  'action' => t.groupAction,
  'skill' => t.groupSkill,
  'file' => t.groupFile,
  'result' => t.groupResult,
  'source' => t.groupSource,
  'project' => t.groupProject,
  'conversation' => t.groupConversation,
  'app' => t.groupApp,
  _ => t.groupTool,
};

IconData targetIcon(String? target) => switch (target) {
  'skill' => Icons.bookmark_outline,
  'result' => Icons.task_outlined,
  'source' => Icons.article_outlined,
  'project' => Icons.folder_outlined,
  'conversation' => Icons.chat_bubble_outline,
  'app' => Icons.apps_outlined,
  'file' => Icons.description_outlined,
  _ => Icons.bolt_outlined,
};

IconData itemIcon(CatalogItem item) =>
    switch (item.target == 'tool' ? item.id : null) {
      'create' => Icons.note_add_outlined,
      'create.pdf' => Icons.picture_as_pdf_outlined,
      'create.document' => Icons.article_outlined,
      'create.image' => Icons.image_outlined,
      'search' => Icons.search,
      'research' => Icons.travel_explore_outlined,
      'analyze' => Icons.query_stats,
      'review' => Icons.fact_check_outlined,
      'schedule' => Icons.event_outlined,
      'skills' => Icons.bookmark_outline,
      _ => targetIcon(item.target),
    };

/// Source and version, shown so equal names can be told apart.
String? itemDetail(
  AppLocalizations t,
  CatalogItem item,
  List<CatalogItem> all,
  String language,
) {
  final twin = all.any(
    (other) =>
        other.key != item.key &&
        groupOf(other) == groupOf(item) &&
        other.name(language) == item.name(language),
  );
  final detail = [
    ?item.hint[language] ?? item.hint['en'],
    if (item.source.isNotEmpty) item.source,
    if (twin) t.versionLabel(item.version),
  ].join(', ');
  return detail.isEmpty ? null : detail;
}

/// One choice. Never takes focus, so the caret stays in the editor.
class ChoiceRow extends StatelessWidget {
  const ChoiceRow({
    super.key,
    required this.icon,
    required this.label,
    this.detail,
    this.semanticLabel,
    this.selected = false,
    this.focusable = false,
    required this.onTap,
  });
  final IconData icon;
  final String label;
  final String? detail;
  final String? semanticLabel;
  final bool selected;
  final bool focusable;

  /// Null for something that cannot be used now.
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final color = onTap == null ? c.muted : c.ink;
    final row = Container(
      constraints: const BoxConstraints(minHeight: 48),
      color: selected ? c.docket : null,
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 4),
      child: Row(
        children: [
          Icon(icon, size: 20, color: onTap == null ? c.muted : c.ink2),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  label,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: text.bodyMedium!.copyWith(color: color),
                ),
                if (detail != null)
                  Text(
                    detail!,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: text.bodySmall!.copyWith(color: c.muted),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
    return MergeSemantics(
      child: Semantics(
        button: true,
        enabled: onTap != null,
        selected: selected,
        label: semanticLabel,
        excludeSemantics: semanticLabel != null,
        onTap: semanticLabel == null ? null : onTap,
        child: InkWell(
          canRequestFocus: focusable && onTap != null,
          onTap: onTap,
          child: row,
        ),
      ),
    );
  }
}

class GroupHeading extends StatelessWidget {
  const GroupHeading(this.label, {super.key});
  final String label;

  @override
  Widget build(BuildContext context) => Semantics(
    header: true,
    child: Padding(
      padding: const EdgeInsets.fromLTRB(16, 12, 16, 4),
      child: Text(
        label,
        style: Theme.of(context).textTheme.bodySmall!.copyWith(
          color: SandyColors.of(context).muted,
          fontWeight: FontWeight.w600,
        ),
      ),
    ),
  );
}

/// The panel beside the caret.
class SuggestionPanel extends StatefulWidget {
  const SuggestionPanel({
    super.key,
    required this.picker,
    required this.loading,
    required this.language,
    required this.onChoose,
  });
  final Picker picker;
  final bool loading;
  final String language;
  final ValueChanged<CatalogItem> onChoose;

  @override
  State<SuggestionPanel> createState() => _SuggestionPanelState();
}

class _SuggestionPanelState extends State<SuggestionPanel> {
  final _chosen = GlobalKey();

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final items = widget.picker.items;
    final highlighted = widget.picker.highlighted;
    // Keyboard movement keeps the chosen row in view.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final row = _chosen.currentContext;
      if (row != null) {
        Scrollable.ensureVisible(
          row,
          alignmentPolicy: ScrollPositionAlignmentPolicy.keepVisibleAtEnd,
        );
        Scrollable.ensureVisible(
          row,
          alignmentPolicy: ScrollPositionAlignmentPolicy.keepVisibleAtStart,
        );
      }
    });

    String announce(CatalogItem item) => t.optionPosition(
      [
        item.name(widget.language),
        ?itemDetail(t, item, items, widget.language),
      ].join(', '),
      groupName(t, groupOf(item)),
      '${items.indexOf(item) + 1}',
      '${items.length}',
    );

    final children = <Widget>[];
    String? group;
    for (final item in items) {
      if (groupOf(item) != group) {
        group = groupOf(item);
        children.add(GroupHeading(groupName(t, group)));
      }
      final chosen = item.key == highlighted?.key;
      children.add(
        KeyedSubtree(
          key: chosen ? _chosen : ValueKey(item.key),
          child: ChoiceRow(
            key: Key('option-${item.key}'),
            icon: itemIcon(item),
            label: item.name(widget.language),
            detail: itemDetail(t, item, items, widget.language),
            semanticLabel: announce(item),
            selected: chosen,
            onTap: () => widget.onChoose(item),
          ),
        ),
      );
    }
    if (items.isEmpty) {
      children.add(
        Padding(
          padding: const EdgeInsets.all(16),
          child: Semantics(
            liveRegion: true,
            child: Text(
              widget.loading ? t.searching : t.noMatches,
              style: Theme.of(context).textTheme.bodyMedium!
                  .copyWith(color: c.ink2),
            ),
          ),
        ),
      );
    }

    return Material(
      key: const Key('suggestions'),
      color: c.raised,
      elevation: 2,
      clipBehavior: Clip.antiAlias,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(10),
        side: BorderSide(color: c.line),
      ),
      child: Stack(
        children: [
          SingleChildScrollView(
            padding: const EdgeInsets.only(bottom: 4),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              mainAxisSize: MainAxisSize.min,
              children: children,
            ),
          ),
          // Speaks the chosen row while focus stays in the editor.
          if (highlighted != null)
            Semantics(
              liveRegion: true,
              label: announce(highlighted),
              child: const SizedBox(width: 1, height: 1),
            ),
        ],
      ),
    );
  }
}

/// A line of the plus menu that is not a catalog item, such as choosing files.
class MenuAction {
  const MenuAction(this.id, this.icon, this.label, this.run, {this.detail});
  final String id;
  final IconData icon;
  final String label;
  final String? detail;

  /// Null when it cannot be used now.
  final VoidCallback? run;
}

/// Everything `/` and `@` offer, for touch and for browsing.
class ChoiceMenu extends StatefulWidget {
  const ChoiceMenu({
    super.key,
    required this.snapshot,
    required this.files,
    required this.language,
    required this.commands,
    required this.onChoose,
    required this.connects,
  });
  final CatalogSnapshot snapshot;

  /// Whether connecting a computer would bring what is greyed out.
  final bool connects;
  final List<Ref> files;
  final String language;
  final List<MenuAction> commands;
  final ValueChanged<CatalogItem> onChoose;

  @override
  State<ChoiceMenu> createState() => _ChoiceMenuState();
}

class _ChoiceMenuState extends State<ChoiceMenu> {
  final _search = TextEditingController();
  CatalogItem? _inside;

  @override
  void dispose() {
    _search.dispose();
    super.dispose();
  }

  void _choose(CatalogItem item) {
    if (item.children.isNotEmpty) {
      setState(() => _inside = item);
    } else if (item.command == 'skills') {
      setState(() => _inside = item);
    } else {
      widget.onChoose(item);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final query = _search.text;
    final inside = _inside;
    final language = widget.language;
    final skills = widget.snapshot.items.where((i) => i.target == 'skill');
    final available = actions.where(
      (a) => widget.snapshot.actions.contains(a.id),
    );
    final found = inside != null
        ? rank(
            inside.command == 'skills' ? skills : inside.children,
            query,
            language,
          )
        : rank(
            [
              ...available,
              ...widget.snapshot.items,
              for (final f in widget.files)
                CatalogItem('file', f.id, {'en': f.label}),
            ],
            query,
            language,
            perGroup: actions.length,
          );
    final unavailable = inside != null
        ? const <CatalogItem>[]
        : rank(
            actions.where((a) => !widget.snapshot.actions.contains(a.id)),
            query,
            language,
            perGroup: actions.length,
          );
    final q = query.toLowerCase();

    final children = <Widget>[
      if (inside == null)
        for (final action in widget.commands)
          if (action.label.toLowerCase().contains(q))
            ChoiceRow(
              key: Key('menu-${action.id}'),
              icon: action.icon,
              label: action.label,
              detail: action.detail,
              focusable: true,
              onTap: action.run,
            ),
    ];
    String? group;
    for (final item in found) {
      if (groupOf(item) != group) {
        group = groupOf(item);
        children.add(GroupHeading(groupName(t, group)));
      }
      children.add(
        ChoiceRow(
          key: Key('choice-${item.key}'),
          icon: itemIcon(item),
          label: item.name(language),
          detail: itemDetail(t, item, found, language),
          focusable: true,
          onTap: () => _choose(item),
        ),
      );
    }
    if (unavailable.isNotEmpty) {
      // The reason is said once, not on every row.
      children.add(GroupHeading(widget.connects ? t.whenConnected : t.soon));
      for (final item in unavailable) {
        children.add(
          ChoiceRow(
            key: Key('choice-${item.key}'),
            icon: itemIcon(item),
            label: item.name(language),
            detail: itemDetail(t, item, unavailable, language),
            semanticLabel:
                '${item.name(language)}, '
                '${widget.connects ? t.needsComputer : t.soon}',
            onTap: null,
          ),
        );
      }
    }

    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 8, 12, 4),
          child: TextField(
            key: const Key('menu-search'),
            controller: _search,
            onChanged: (_) => setState(() {}),
            style: Theme.of(context).textTheme.bodyLarge,
            decoration: InputDecoration(
              isDense: true,
              hintText: t.search,
              prefixIcon: Icon(Icons.search, size: 20, color: c.muted),
              border: OutlineInputBorder(
                borderRadius: BorderRadius.circular(10),
                borderSide: BorderSide(color: c.line),
              ),
              enabledBorder: OutlineInputBorder(
                borderRadius: BorderRadius.circular(10),
                borderSide: BorderSide(color: c.line),
              ),
            ),
          ),
        ),
        Flexible(
          child: ListView(
            key: const Key('menu-list'),
            shrinkWrap: true,
            padding: const EdgeInsets.only(bottom: 8),
            children: children,
          ),
        ),
      ],
    );
  }
}
