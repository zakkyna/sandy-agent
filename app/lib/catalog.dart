/// What `/` and `@` can offer, how it is found and where typing may open it.
library;

import 'draft.dart';

/// Group order in every list. `action` is what `/` offers.
const groups = [
  'action',
  'skill',
  'file',
  'result',
  'source',
  'project',
  'conversation',
  'app',
  'tool',
];

/// One thing that can be picked. It is identified by [target], [id] and
/// [version]; names and aliases only help to find it.
class CatalogItem {
  const CatalogItem(
    this.target,
    this.id,
    this.names, {
    this.version = '1',
    this.aliases = const [],
    this.source = '',
    this.recent = 0,
    this.children = const [],
    this.command,
    this.hint = const {},
  });
  final String target;
  final String id;
  final String version;

  /// By interface language. English is always present.
  final Map<String, String> names;
  final List<String> aliases;

  /// Where it comes from, to tell equal names apart.
  final String source;

  /// Higher was used more recently.
  final int recent;

  /// Choices inside an action, such as the kind of thing to create.
  final List<CatalogItem> children;

  /// The word after `/`, accepted in every language.
  final String? command;

  /// What an action is for, by interface language.
  final Map<String, String> hint;

  String name(String language) => names[language] ?? names['en']!;
  String get key => '$target:$id@$version';
}

/// Sandy's actions. Which of them work is for the host to say.
const actions = [
  CatalogItem(
    'tool',
    'create',
    {'en': 'Create', 'id': 'Buat'},
    command: 'create',
    hint: {
      'en': 'A PDF, a document or an image',
      'id': 'PDF, dokumen, atau gambar',
    },
    aliases: ['buat', 'membuat', 'rancang'],
    children: [
      CatalogItem(
        'tool',
        'create.pdf',
        {'en': 'PDF', 'id': 'PDF'},
        aliases: ['pdf'],
      ),
      CatalogItem(
        'tool',
        'create.document',
        {'en': 'Document', 'id': 'Dokumen'},
        aliases: ['dokumen', 'document'],
      ),
      CatalogItem(
        'tool',
        'create.image',
        {'en': 'Image', 'id': 'Gambar'},
        aliases: ['gambar', 'image'],
      ),
    ],
  ),
  CatalogItem(
    'tool',
    'search',
    {'en': 'Search', 'id': 'Cari'},
    command: 'search',
    hint: {'en': 'Look something up', 'id': 'Cari satu informasi'},
    aliases: ['cari', 'telusuri', 'pencarian'],
  ),
  CatalogItem(
    'tool',
    'research',
    {'en': 'Research', 'id': 'Riset'},
    command: 'research',
    hint: {'en': 'Compare several sources', 'id': 'Bandingkan beberapa sumber'},
    aliases: ['riset', 'penelitian'],
  ),
  CatalogItem(
    'tool',
    'analyze',
    {'en': 'Analyze', 'id': 'Analisis'},
    command: 'analyze',
    hint: {
      'en': 'Find what matters in a file',
      'id': 'Temukan hal penting dalam file',
    },
    aliases: ['analisis', 'menganalisis'],
  ),
  CatalogItem(
    'tool',
    'review',
    {'en': 'Review', 'id': 'Tinjau'},
    command: 'review',
    hint: {
      'en': 'Check a text or a result',
      'id': 'Periksa tulisan atau hasil',
    },
    aliases: ['tinjau', 'periksa', 'pemeriksaan'],
  ),
  CatalogItem(
    'tool',
    'schedule',
    {'en': 'Schedule', 'id': 'Jadwalkan'},
    command: 'schedule',
    hint: {
      'en': 'Repeat it on the days you choose',
      'id': 'Ulangi pada hari yang Anda pilih',
    },
    aliases: ['jadwal', 'penjadwalan'],
  ),
  CatalogItem(
    'tool',
    'skills',
    {'en': 'Skills', 'id': 'Keahlian'},
    command: 'skills',
    hint: {
      'en': 'Ways of working Sandy knows',
      'id': 'Cara kerja yang Sandy kuasai',
    },
    aliases: ['keahlian', 'kemampuan'],
  ),
];

/// What the host currently permits this device to know about.
class CatalogSnapshot {
  const CatalogSnapshot({this.items = const [], this.actions = const {}});
  final List<CatalogItem> items;

  /// Ids of the actions that work now.
  final Set<String> actions;
}

/// A local index of permitted choices. Nothing is looked up remotely.
abstract interface class Catalog {
  Stream<CatalogSnapshot> watch();
}

/// Whether [ref] is still what [snapshot] lists, and the listed item with its
/// target and ID, the same version first. A catalog with nothing in it judges
/// nothing.
({bool current, CatalogItem? listed}) standing(
  Ref ref,
  CatalogSnapshot? snapshot,
) {
  if (snapshot == null ||
      (snapshot.items.isEmpty && snapshot.actions.isEmpty) ||
      ref.kind != 'reference' ||
      ref.unavailable) {
    return (current: true, listed: null);
  }
  for (final action in actions) {
    if (ref.target == action.target &&
        [action, ...action.children].any((a) => a.id == ref.id)) {
      return (current: snapshot.actions.contains(action.id), listed: null);
    }
  }
  CatalogItem? other;
  for (final item in snapshot.items) {
    if (item.target != ref.target || item.id != ref.id) continue;
    if (item.version == ref.version) return (current: true, listed: item);
    other ??= item;
  }
  return (current: false, listed: other);
}

/// Lower is closer. Null does not match.
int? _score(CatalogItem item, String query, String language) {
  if (query.isEmpty) return 0;
  final name = item.name(language).toLowerCase();
  if (name.startsWith(query)) return 0;
  final other = [?item.command, ...item.aliases.map((a) => a.toLowerCase())];
  if (other.any((a) => a.startsWith(query))) return 1;
  if (name.contains(' $query')) return 2;
  if (name.contains(query)) return 3;
  return null;
}

/// Matches of [query] in group order, then closeness, recent use and name.
List<CatalogItem> rank(
  Iterable<CatalogItem> items,
  String query,
  String language, {
  int perGroup = 6,
}) {
  final q = query.toLowerCase().trim();
  final found = <(int, int, CatalogItem)>[
    for (final item in items)
      if (_score(item, q, language) case final int score)
        (groups.indexOf(groupOf(item)), score, item),
  ];
  found.sort((a, b) {
    var by = a.$1 - b.$1;
    if (by != 0) return by;
    by = a.$2 - b.$2;
    if (by != 0) return by;
    by = b.$3.recent - a.$3.recent;
    if (by != 0) return by;
    // Sandy's own actions keep the order they are written in.
    by = actions.indexOf(a.$3) - actions.indexOf(b.$3);
    if (by != 0) return by;
    by = a.$3
        .name(language)
        .toLowerCase()
        .compareTo(b.$3.name(language).toLowerCase());
    return by != 0 ? by : a.$3.key.compareTo(b.$3.key);
  });
  final taken = <int, int>{};
  return [
    for (final (group, _, item) in found)
      if ((taken[group] = (taken[group] ?? 0) + 1) <= perGroup) item,
  ];
}

/// Files are a group of their own; actions are apart from connected tools.
String groupOf(CatalogItem item) =>
    item.command != null ||
        (item.target == 'tool' && item.id.startsWith('create.'))
    ? 'action'
    : item.target;

/// Whether a `/` or `@` typed at [offset] starts a token in ordinary writing:
/// not inside a word, address, path, quote or code.
bool opensPicker(Content content, int offset) {
  final text = content.text;
  if (offset > 0) {
    final before = text.codeUnitAt(offset - 1);
    final boundary =
        RegExp(r'[\s(\[\uFFFC]').hasMatch(text[offset - 1]) ||
        // The end of an emoji or another symbol.
        (before >= 0xDC00 && before <= 0xDFFF) ||
        (before >= 0x2190 && before <= 0x2BFF) ||
        before == 0xFE0F;
    if (!boundary) return false;
  }
  if (content.marks.any(
    (m) =>
        const {'code', 'code_block', 'quote'}.contains(m.name) &&
        m.start < offset &&
        offset <= m.end,
  )) {
    return false;
  }
  final before = text.substring(0, offset);
  if ('```'.allMatches(before).length.isOdd) return false;
  final line = before.substring(before.lastIndexOf('\n') + 1);
  if (line.trimLeft().startsWith('>')) return false;
  final plain = line.replaceAll('```', '');
  if ('`'.allMatches(plain).length.isOdd) return false;
  if ('"'.allMatches(plain).length.isOdd) return false;
  return '“'.allMatches(plain).length <= '”'.allMatches(plain).length;
}
