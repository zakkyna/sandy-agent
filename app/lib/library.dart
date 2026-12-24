/// Finished files, newest first, as small sheets.
library;

import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'result.dart';
import 'theme.dart';

class LibraryItem {
  const LibraryItem({
    required this.result,
    required this.when,
    this.topicId = '',
    this.topic = '',
    this.page,
  });
  final ResultView result;

  /// The day in words, in the person's language.
  final String when;
  final String topicId;
  final String topic;
  final ImageProvider? page;
}

class LibraryView extends StatefulWidget {
  const LibraryView({super.key, required this.items, required this.onOpen});
  final List<LibraryItem> items;
  final ValueChanged<LibraryItem> onOpen;

  @override
  State<LibraryView> createState() => _LibraryViewState();
}

class _LibraryViewState extends State<LibraryView> {
  String? _topic;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final topics = {for (final item in widget.items) item.topicId: item.topic};
    // A topic that is gone shows everything again.
    final chosen = topics.containsKey(_topic) ? _topic : null;
    final items = [
      for (final item in widget.items)
        if (chosen == null || item.topicId == chosen) item,
    ];
    if (widget.items.isEmpty) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(t.libraryEmpty, style: text.titleLarge),
          const SizedBox(height: 4),
          Text(
            t.libraryEmptyHint,
            style: text.bodyMedium!.copyWith(color: c.ink2),
          ),
        ],
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (topics.length > 1)
          Padding(
            padding: const EdgeInsets.only(bottom: 20),
            child: Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                for (final (id, name) in [
                  (null, t.allTopics),
                  for (final entry in topics.entries) (entry.key, entry.value),
                ])
                  _filter(context, id, name, id == chosen),
              ],
            ),
          ),
        LayoutBuilder(
          builder: (context, box) {
            final least = MediaQuery.textScalerOf(context).scale(140);
            final columns = ((box.maxWidth + 20) / (least + 20)).floor().clamp(
              1,
              4,
            );
            final width = (box.maxWidth - (columns - 1) * 20) / columns;
            return Wrap(
              spacing: 20,
              runSpacing: 28,
              children: [
                for (final item in items)
                  SizedBox(
                    width: width,
                    child: SheetCard(
                      key: Key('sheet-${item.result.id}'),
                      result: item.result,
                      page: item.page,
                      note: item.when,
                      onOpen: () => widget.onOpen(item),
                    ),
                  ),
              ],
            );
          },
        ),
      ],
    );
  }

  Widget _filter(BuildContext context, String? id, String name, bool chosen) {
    final c = SandyColors.of(context);
    return Semantics(
      inMutuallyExclusiveGroup: true,
      checked: chosen,
      child: TextButton(
        key: Key('topic-${id ?? 'all'}'),
        onPressed: () => setState(() => _topic = id),
        style: TextButton.styleFrom(
          backgroundColor: chosen ? c.docket : null,
          foregroundColor: chosen ? c.ink : c.ink2,
          minimumSize: const Size(0, 48),
          padding: const EdgeInsets.symmetric(horizontal: 14),
        ),
        child: Text(name),
      ),
    );
  }
}
