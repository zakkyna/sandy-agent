/// The brain's answer: paragraphs, lists, bold, code and small tables. Nothing
/// is loaded from it and no address in it can be pressed: an address can carry
/// a file's contents out.
library;

import 'package:material_ui/material_ui.dart';

import 'theme.dart';

// The words start at the first letter after the space, so that a long run of
// spaces can be split in one way only. The same holds for the link below.
final _item = RegExp(r'^(\s*)([-*+•]|\d{1,9}[.)])\s+(\S.*)?$');
final _heading = RegExp(r'^#{1,6}\s+(\S.*)?$');
// A table draws a cell for every column of its head in every row, also where
// the row is empty, so the cells of one answer are counted together. What is
// beyond this is shown as plain lines.
const _maxCells = 2000;
// The line under a table's head holds a dash and only these.
final _rule = RegExp(r'^[\s:|-]*$');
final _inline = RegExp(
  // Lengths are bounded, or a long run of brackets is searched again and again.
  r'!?\[([^\]\n]{0,500})\]\(([^)\s]{0,2000})(?:\s[^)\n]{0,500})?\)'
  r'|\*\*(.+?)\*\*'
  r'|`([^`\n]+)`'
  r'|(?<![\w*])\*(?![\s*])([^*\n]+?)(?<![\s*])\*(?![\w*])',
);

class AnswerText extends StatelessWidget {
  const AnswerText(this.source, {this.files = const [], super.key});
  final String source;

  /// Stand after the first paragraph, and after a list, table or code that
  /// follows it. A text that starts with something else stays whole, and they
  /// follow it.
  final List<Widget> files;

  @override
  Widget build(BuildContext context) {
    final (blocks, opening) = _blocks(context);
    final children = <Widget>[
      for (final (i, block) in blocks.indexed)
        Padding(
          padding: EdgeInsets.only(top: i == 0 ? 0 : 8),
          child: block,
        ),
    ];
    final at = opening ?? children.length;
    if (files.isNotEmpty) {
      children.insert(
        at,
        // A card is not part of the words a person selects and copies.
        SelectionContainer.disabled(
          child: Padding(
            padding: EdgeInsets.only(bottom: at < blocks.length ? 8 : 0),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (final (i, file) in files.indexed)
                  Padding(
                    padding: EdgeInsets.only(top: at + i == 0 ? 0 : 16),
                    child: file,
                  ),
              ],
            ),
          ),
        ),
      );
    }
    return SelectionArea(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: children,
      ),
    );
  }

  /// The blocks, and how many of them a first plain paragraph takes with it:
  /// itself and what it opens. Null when the first one is something else.
  (List<Widget>, int?) _blocks(BuildContext context) {
    final c = SandyColors.of(context);
    final style = Theme.of(context).textTheme.bodyLarge!;
    final strong = style.copyWith(fontWeight: FontWeight.w600);
    final mono = style.copyWith(fontFamily: monoFamily, fontSize: 13);
    final blocks = <Widget>[];
    final lines = source.replaceAll('\r\n', '\n').split('\n');
    final paragraph = <String>[];
    var room = _maxCells;
    var opens = false;
    // The lists, tables and code, by their place in blocks.
    final opened = <int>{};

    Widget rich(String words, TextStyle base) =>
        Text.rich(TextSpan(children: _spans(words, mono)), style: base);
    void flush() {
      if (paragraph.isEmpty) return;
      if (blocks.isEmpty) opens = true;
      // Indented words under an item are still the list's.
      if (opened.contains(blocks.length - 1) &&
          paragraph.first.startsWith(RegExp(r'\s'))) {
        opened.add(blocks.length);
      }
      blocks.add(rich(paragraph.join('\n'), style));
      paragraph.clear();
    }

    List<String> cells(String line) {
      var row = line.trim();
      if (row.startsWith('|')) row = row.substring(1);
      if (row.endsWith('|')) row = row.substring(0, row.length - 1);
      return [for (final cell in row.split('|')) cell.trim()];
    }

    Widget plain(List<String> code) => Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: c.docket,
        borderRadius: BorderRadius.circular(8),
      ),
      child: Text(code.join('\n'), style: mono),
    );

    for (var i = 0; i < lines.length; i++) {
      final line = lines[i];
      if (line.trimLeft().startsWith('```')) {
        flush();
        final code = <String>[];
        for (i++; i < lines.length; i++) {
          if (lines[i].trimLeft().startsWith('```')) break;
          code.add(lines[i]);
        }
        opened.add(blocks.length);
        blocks.add(plain(code));
      } else if (line.contains('|') &&
          i + 1 < lines.length &&
          lines[i + 1].contains('|') &&
          lines[i + 1].contains('-') &&
          _rule.hasMatch(lines[i + 1])) {
        flush();
        final head = cells(line);
        final rows = <List<String>>[head];
        final start = i;
        for (i += 2; i < lines.length && lines[i].contains('|'); i++) {
          rows.add(cells(lines[i]));
        }
        i--;
        final size = head.length * rows.length;
        opened.add(blocks.length);
        if (size > room) {
          blocks.add(plain(lines.sublist(start, i + 1)));
          continue;
        }
        room -= size;
        blocks.add(
          SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            child: Table(
              defaultColumnWidth: const IntrinsicColumnWidth(),
              border: TableBorder(
                horizontalInside: BorderSide(color: c.line),
                bottom: BorderSide(color: c.line),
              ),
              children: [
                for (final (r, row) in rows.indexed)
                  TableRow(
                    children: [
                      for (var n = 0; n < head.length; n++)
                        Padding(
                          padding: const EdgeInsetsDirectional.fromSTEB(
                            0,
                            6,
                            20,
                            6,
                          ),
                          child: rich(
                            n < row.length ? row[n] : '',
                            r == 0 ? strong : style,
                          ),
                        ),
                    ],
                  ),
              ],
            ),
          ),
        );
      } else if (_item.firstMatch(line) case final match?) {
        flush();
        final mark = match[2]!;
        final number = RegExp(r'^\d').hasMatch(mark);
        opened.add(blocks.length);
        blocks.add(
          Padding(
            padding: EdgeInsetsDirectional.only(
              start: match[1]!.length >= 2 ? 24 : 0,
            ),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                SizedBox(
                  width: 24,
                  child: Text(number ? mark : '•', style: style),
                ),
                Expanded(child: rich(match[3] ?? '', style)),
              ],
            ),
          ),
        );
      } else if (_heading.firstMatch(line) case final match?) {
        flush();
        blocks.add(rich(match[1] ?? '', strong));
      } else if (line.trim().isEmpty) {
        flush();
      } else {
        paragraph.add(line);
      }
    }
    flush();
    if (!opens) return (blocks, null);
    var taken = 1;
    while (opened.contains(taken)) {
      taken++;
    }
    return (blocks, taken);
  }

  static List<InlineSpan> _spans(String words, TextStyle mono) {
    final spans = <InlineSpan>[];
    var at = 0;
    for (final match in _inline.allMatches(words)) {
      spans.add(TextSpan(text: words.substring(at, match.start)));
      at = match.end;
      spans.add(switch (match) {
        // A link or a picture is its words and, in plain sight, its address.
        _ when match[2] != null => TextSpan(
          text: match[1]!.isEmpty ? match[2] : '${match[1]} (${match[2]})',
        ),
        _ when match[3] != null => TextSpan(
          style: const TextStyle(fontWeight: FontWeight.w600),
          children: _spans(match[3]!, mono),
        ),
        _ when match[4] != null => TextSpan(text: match[4], style: mono),
        _ => TextSpan(
          text: match[5],
          style: const TextStyle(fontStyle: FontStyle.italic),
        ),
      });
    }
    spans.add(TextSpan(text: words.substring(at)));
    return spans;
  }
}
