/// The places a person can go: the chat, the files and their topics.
/// The protocol calls a topic a channel.
library;

import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'theme.dart';

class TopicView {
  const TopicView({
    required this.id,
    required this.name,
    this.pinned = false,
    this.unread = false,
  });
  final String id;
  final String name;
  final bool pinned;
  final bool unread;
}

/// Where the person is. [library] has no topic of its own.
sealed class Place {
  const Place();
}

class TopicPlace extends Place {
  const TopicPlace(this.id);
  final String id;
}

class LibraryPlace extends Place {
  const LibraryPlace();
}

class Places extends StatelessWidget {
  const Places({
    super.key,
    required this.topics,
    required this.here,
    required this.onGo,
    required this.onNewTopic,
    this.waiting = 0,
  });

  /// A list of one place is no choice, so it stays away until there is more.
  static bool needed({required bool topics, required bool files}) =>
      topics || files;

  /// Without the main chat, which is always first.
  final List<TopicView> topics;
  final Place here;
  final ValueChanged<Place> onGo;
  final VoidCallback? onNewTopic;

  /// Questions nobody has answered yet, each counted once.
  final int waiting;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final here = this.here;
    final ordered = [
      ...topics.where((topic) => topic.pinned),
      ...topics.where((topic) => !topic.pinned),
    ];

    Widget place({
      required String key,
      required IconData icon,
      required String name,
      required bool chosen,
      required VoidCallback onTap,
      bool unread = false,
      int count = 0,
    }) => Semantics(
      selected: chosen,
      button: true,
      label: [
        name,
        if (count > 0) '${t.needsYou}, $count',
        if (unread) t.newSince,
      ].join(', '),
      excludeSemantics: true,
      onTap: onTap,
      child: Material(
        color: chosen ? c.docket : Colors.transparent,
        borderRadius: BorderRadius.circular(10),
        child: InkWell(
          key: Key(key),
          borderRadius: BorderRadius.circular(10),
          onTap: onTap,
          child: Container(
            constraints: const BoxConstraints(minHeight: 48),
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
            child: Row(
              children: [
                Icon(icon, size: 20, color: chosen ? c.ink : c.ink2),
                const SizedBox(width: 10),
                Expanded(
                  child: Text(
                    name,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: text.labelLarge!.copyWith(
                      fontWeight: unread ? FontWeight.w600 : null,
                    ),
                  ),
                ),
                if (count > 0)
                  Text(
                    '$count',
                    style: text.labelLarge!.copyWith(
                      color: c.attention,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        place(
          key: 'place-general',
          icon: Icons.chat_bubble_outline,
          name: t.general,
          chosen: here is TopicPlace && here.id == 'general',
          count: waiting,
          onTap: () => onGo(const TopicPlace('general')),
        ),
        place(
          key: 'place-library',
          icon: Icons.insert_drive_file_outlined,
          name: t.library,
          chosen: here is LibraryPlace,
          onTap: () => onGo(const LibraryPlace()),
        ),
        // Nobody needs to know about topics before making one.
        if (ordered.isNotEmpty)
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 20, 12, 4),
            child: Semantics(
              header: true,
              child: Text(
                t.topics,
                style: text.bodySmall!.copyWith(color: c.muted),
              ),
            ),
          ),
        for (final topic in ordered)
          place(
            key: 'place-${topic.id}',
            icon: topic.pinned ? Icons.push_pin_outlined : Icons.tag,
            name: topic.name,
            chosen: here is TopicPlace && here.id == topic.id,
            unread: topic.unread,
            onTap: () => onGo(TopicPlace(topic.id)),
          ),
        if (ordered.isNotEmpty && onNewTopic != null)
          place(
            key: 'new-topic',
            icon: Icons.add,
            name: t.newTopic,
            chosen: false,
            onTap: onNewTopic!,
          ),
      ],
    );
  }
}
