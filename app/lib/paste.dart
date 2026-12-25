/// Turning rich clipboard content into the safe marks, and nothing else.
library;

import 'draft.dart';

/// A paste longer than either limit may be folded into one label.
const longPasteChars = 2000;
const longPasteLines = 40;

bool isLongPaste(String text) =>
    text.length > longPasteChars ||
    '\n'.allMatches(text).length >= longPasteLines;

/// Web and mail addresses only. Null for anything else, such as `javascript:`.
String? safeUrl(String url) {
  var value = url.trim();
  if (value.isEmpty || value.contains(RegExp(r'\s'))) return null;
  if (!value.contains(':')) {
    if (!value.contains('.')) return null;
    value = 'https://$value';
  }
  final parsed = Uri.tryParse(value);
  return parsed != null &&
          const {'http', 'https', 'mailto'}.contains(parsed.scheme)
      ? value
      : null;
}

const _entities = {
  'amp': '&',
  'lt': '<',
  'gt': '>',
  'quot': '"',
  'apos': "'",
  'nbsp': '\u00a0',
  'ndash': '–',
  'mdash': '—',
  'hellip': '…',
  'rsquo': '’',
  'lsquo': '‘',
  'rdquo': '”',
  'ldquo': '“',
  'bull': '•',
  'euro': '€',
  'times': '×',
};

String _decode(String text) =>
    text.replaceAllMapped(RegExp(r'&(#x[0-9a-fA-F]+|#[0-9]+|[a-zA-Z]+);'), (m) {
      final name = m[1]!;
      if (!name.startsWith('#')) return _entities[name] ?? m[0]!;
      final code = name[1] == 'x'
          ? int.tryParse(name.substring(2), radix: 16)
          : int.tryParse(name.substring(1));
      return code == null || code > 0x10FFFF || code == 0xFFFC
          ? ''
          : String.fromCharCode(code);
    });

/// Elements whose content is never text.
const _discarded = {
  'script',
  'style',
  'head',
  'title',
  'iframe',
  'object',
  'svg',
  'template',
  'noscript',
};

const _formats = {
  'b': 'bold',
  'strong': 'bold',
  'i': 'italic',
  'em': 'italic',
  'code': 'code',
  'pre': 'code_block',
  'blockquote': 'quote',
  'li': 'bullet',
  'h1': 'heading',
  'h2': 'heading',
  'h3': 'heading',
  'h4': 'heading',
  'h5': 'heading',
  'h6': 'heading',
};

const _blocks = {
  'p',
  'div',
  'ul',
  'ol',
  'li',
  'pre',
  'blockquote',
  'table',
  'tr',
  'h1',
  'h2',
  'h3',
  'h4',
  'h5',
  'h6',
};

final _token = RegExp(
  r'<!--.*?(-->|$)'
  r'''|<(/?)([a-zA-Z][a-zA-Z0-9]*)((?:"[^"]*"|'[^']*'|[^'">])*)>'''
  r'|<![^>]*>|[^<]+|<',
  dotAll: true,
);

final _href = RegExp(
  r'''href\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))''',
  caseSensitive: false,
);

/// Reads headings, emphasis, links, lists, quotes and code. Scripts and images,
/// remote or not, leave nothing behind. Nothing is ever fetched.
Content htmlToContent(String html) {
  final out = StringBuffer();
  var length = 0;
  final marks = <Mark>[];
  final open = <(String, int, Map<String, Object?>)>[];
  var skipping = 0;
  var pre = 0;
  var breaks = 0;
  var space = false;

  void write(String text) {
    // Breaks wait until more text follows, so none trails the result.
    if (length > 0 && breaks > 0) {
      out.write('\n' * breaks);
      length += breaks;
      space = false;
    } else if (space && length > 0) {
      out.write(' ');
      length++;
    }
    breaks = 0;
    space = false;
    out.write(text);
    length += text.length;
  }

  int next() => length + (length == 0 ? 0 : breaks);

  void close(String tag) {
    final at = open.lastIndexWhere((o) => o.$1 == tag);
    if (at < 0) return;
    final (_, start, extra) = open.removeAt(at);
    final name = tag == 'a' ? 'link' : _formats[tag];
    if (name == null || length <= start) return;
    marks.add(Mark(name, start, length, extra));
  }

  for (final m in _token.allMatches(html)) {
    final whole = m[0]!;
    final tag = m[3]?.toLowerCase();
    if (tag != null) {
      final closing = m[2] == '/';
      if (_discarded.contains(tag)) {
        if (closing) {
          if (skipping > 0) skipping--;
        } else if (!whole.endsWith('/>')) {
          skipping++;
        }
        continue;
      }
      if (skipping > 0) continue;
      if (tag == 'br') {
        breaks++;
        continue;
      }
      if (_blocks.contains(tag) && breaks == 0 && length > 0) breaks = 1;
      if (tag == 'pre') pre = closing ? (pre > 0 ? pre - 1 : 0) : pre + 1;
      if (tag == 'td' && !closing) space = true;
      if (closing) {
        close(tag);
      } else if (tag == 'a') {
        final href = _href.firstMatch(m[4] ?? '');
        final url = safeUrl(_decode(href?[1] ?? href?[2] ?? href?[3] ?? ''));
        if (url != null) {
          open.add((tag, next() + (space ? 1 : 0), {'url': url}));
        }
      } else if (_formats.containsKey(tag)) {
        // Code inside a code block is already marked.
        if (tag == 'code' && pre > 0) continue;
        open.add((tag, next() + (space && pre == 0 ? 1 : 0), const {}));
      }
      continue;
    }
    if (skipping > 0 || whole.startsWith('<!')) continue;
    var text = _decode(whole).replaceAll(placeholder, '');
    if (pre > 0) {
      text = text.replaceAll('\r\n', '\n');
      // HTML ignores one break right after the opening tag.
      if (open.any((o) => o.$1 == 'pre' && o.$2 == next()) &&
          text.startsWith('\n')) {
        text = text.substring(1);
      }
      if (text.isNotEmpty) write(text);
      continue;
    }
    // Source line breaks are layout, not content. A real no-break space stays.
    final collapsed = text.replaceAll(RegExp(r'[ \t\r\n]+'), ' ');
    if (collapsed.startsWith(' ')) space = true;
    final body = collapsed.trim().isEmpty ? '' : _trim(collapsed);
    if (body.isEmpty) continue;
    if (breaks > 0) space = false;
    write(body);
    if (collapsed.endsWith(' ')) space = true;
  }
  for (final (tag, _, _) in [...open.reversed]) {
    close(tag);
  }
  return Content(out.toString(), mergeMarks(marks));
}

/// Trims ordinary spaces only, keeping no-break spaces.
String _trim(String text) {
  var start = 0;
  var end = text.length;
  while (start < end && text[start] == ' ') {
    start++;
  }
  while (end > start && text[end - 1] == ' ') {
    end--;
  }
  return text.substring(start, end);
}
