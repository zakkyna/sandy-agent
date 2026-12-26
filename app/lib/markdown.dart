/// The brain's answer: paragraphs, lists, bold, code and small tables. Nothing
/// is loaded from it and no address in it can be pressed: an address can carry
/// a file's contents out.
library;

import 'dart:math' as math;

import 'package:flutter/rendering.dart' show Selectable, SelectedContent;
import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'theme.dart';
import 'work.dart' show TextCaret;

// The words start at the first letter after the space, so that a long run of
// spaces can be split in one way only. The same holds for the link below.
final _item = RegExp(r'^(\s*)([-*+•]|\d{1,9}[.)])\s+(\S.*)?$');
final _divider = RegExp('^\\s*([-*_])(\\s*\\1){2,}\\s*$_caret?\$');
// The mark of a quoted line. Deeper than [_deepest], marks are shown as written.
// Before a digit or '=' it compares, as in ">= 90".
final _quoted = RegExp(r'^\s*>(?![=\d])[ \t]?');
// With a space before the amount it can be either, as in "> 75" or "> Rp 500".
// The number of a list is no amount.
final _amount = RegExp(
  r'^\s*>[ \t]+(?:\*\*)?[-+−]?(?:(?:\p{Sc}|Rp\.?)[ \t]?)?(?!\d{1,9}[.)]\s)\d',
  unicode: true,
);
const _deepest = 3;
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

/// Stands for the end of a text that is not finished, where the caret is while
/// it is written.
const _caret = '\u{E000}';

// A mark that has opened and not closed yet.
final _openMark = RegExp(r'\*\*|`|(?<![\w*])\*(?![\s*])|\*+$');

// What stands in brackets. Code, as it is drawn below, comes first and stays as
// it is.
final _brackets = RegExp(
  r'^[ \t]*```[\s\S]*?(?:^[ \t]*```|(?![\s\S]))|`[^`\n]+`'
  r'|\(((?:[^()\n]|\([^()\n]*\)){1,4000})\)',
  multiLine: true,
);

// Without the comma, the full stop or the bracket after it. Code comes first here
// too.
final _address = RegExp(
  r'`[^`\n]+`'
  r'|https?://(?:(?!,https?://)(?:[^\s()]|\([^\s()]*\)))*'
  r'(?:[^\s(),;.]|\([^\s()]*\))',
);

/// An address in brackets says where something comes from. The list of sources
/// opens the page, so in the text its site is enough. Any other stays as it is.
///
/// Without [sources] the words are still being written and nobody can say yet
/// what is one. Each is taken for one then, so that no line moves at the end.
String citedBySite(String text, Iterable<Source>? sources) {
  if (sources == null) {
    return _short(text, (one) => _site(Uri.tryParse(one)?.host ?? one));
  }
  String plain(String address) {
    final uri = Uri.tryParse(address);
    if (uri == null) return address;
    final path = uri.path.endsWith('/')
        ? uri.path.substring(0, uri.path.length - 1)
        : uri.path;
    return '${_site(uri.host)}$path?${uri.query}';
  }

  final sites = {
    for (final source in sources) plain(source.address): _site(source.site),
  };
  return sites.isEmpty ? text : _short(text, (one) => sites[plain(one)]);
}

String _short(String text, String? Function(String address) siteOf) {
  final out = StringBuffer();
  var at = 0;
  for (final match in _brackets.allMatches(text)) {
    final inside = match[1];
    if (inside == null) continue;
    // There can be brackets inside, such as those of a link.
    final short = _short(
      inside,
      siteOf,
    ).replaceAllMapped(_address, (one) => siteOf(one[0]!) ?? one[0]!);
    if (short == inside) continue;
    final before = text.substring(at, match.start);
    at = match.end;
    // The word before it can be the site already.
    final end = before.endsWith(' ') ? before.length - 1 : before.length;
    final start = before.substring(0, end).lastIndexOf(RegExp(r'[\s|,]')) + 1;
    final word = before.substring(start, end);
    final said = word.replaceAll(RegExp(r'^[*_([]+|[*_\]]+$'), '');
    if (_site(said) == short) {
      out.write(before.substring(0, start));
      out.write(word.replaceAll(RegExp(r'[\[\]]'), ''));
    } else {
      out.write('$before($short)');
    }
  }
  out.write(text.substring(at));
  return out.toString();
}

String _site(String host) => host.startsWith('www.') ? host.substring(4) : host;

class AnswerText extends StatefulWidget {
  const AnswerText(this.source, {super.key}) : finished = true, caret = false;

  /// Words that are no answer yet, drawn fainter than one: with [caret] they
  /// are still coming, without it the person stopped them.
  AnswerText.unfinished(String words, {this.caret = false, super.key})
    : source = '${words.trimRight()}$_caret',
      finished = false;
  final String source;
  final bool finished, caret;

  @override
  State<AnswerText> createState() => _AnswerTextState();

  List<Widget> _blocks(BuildContext context) {
    final c = SandyColors.of(context);
    var style = Theme.of(context).textTheme.bodyLarge!;
    if (!finished) style = style.copyWith(color: c.muted);
    final strong = style.copyWith(fontWeight: FontWeight.w600);
    final mono = style.copyWith(fontFamily: monoFamily, fontSize: 13);
    final lines = source.replaceAll('\r\n', '\n').split('\n');
    var room = _maxCells;
    // One width for every number of the answer, wide enough for the longest.
    final longest = lines.fold('', (longest, line) {
      final mark = _item.firstMatch(line.replaceFirst(_quoted, ''))?[2] ?? '';
      return mark.length > longest.length && mark.startsWith(RegExp(r'\d'))
          ? mark
          : longest;
    });
    var column = 24.0;
    // One digit fits as it is.
    if (longest.length > 2) {
      final painter = TextPainter(
        text: TextSpan(text: longest, style: style),
        textDirection: Directionality.of(context),
        textScaler: MediaQuery.textScalerOf(context),
      )..layout();
      column = math.max(column, painter.width + 6);
      painter.dispose();
    }

    // Not a Text, which would keep a marking of its own beside [_Marking].
    final base = MediaQuery.boldTextOf(context)
        ? const TextStyle(fontWeight: FontWeight.bold)
        : null;
    Widget rich(String words, TextStyle style) => Builder(
      builder: (context) => MouseRegion(
        cursor: SystemMouseCursors.text,
        child: RichText(
          text: TextSpan(
            style: style.merge(base),
            children: _spans(words, mono, caret),
          ),
          textScaler: MediaQuery.textScalerOf(context),
          selectionRegistrar: SelectionContainer.maybeOf(context),
          selectionColor: DefaultSelectionStyle.of(context).selectionColor,
        ),
      ),
    );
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
      child: Text(code.join('\n').replaceAll(_caret, ''), style: mono),
    );

    List<Widget> read(List<String> lines, int depth) {
      final blocks = <Widget>[];
      final paragraph = <String>[];
      void flush() {
        if (paragraph.isEmpty) return;
        blocks.add(rich(paragraph.join('\n'), style));
        paragraph.clear();
      }

      for (var i = 0; i < lines.length; i++) {
        final line = lines[i];
        if (line.trimLeft().startsWith('```')) {
          flush();
          final code = <String>[];
          for (i++; i < lines.length; i++) {
            if (lines[i].trimLeft().startsWith('```')) break;
            code.add(lines[i]);
          }
          blocks.add(plain(code));
        } else if (depth < _deepest && _quoted.hasMatch(line)) {
          final quoted = [line.replaceFirst(_quoted, '')];
          var end = i + 1;
          while (end < lines.length && _quoted.hasMatch(lines[end])) {
            quoted.add(lines[end++].replaceFirst(_quoted, ''));
          }
          final written = lines.sublist(i, end);
          // Marks without a word quote nothing, and before amounts alone they
          // may compare, so they are shown.
          final words = written.any(
            (line) =>
                line.replaceFirst(_quoted, '').trim().isNotEmpty &&
                !_amount.hasMatch(line),
          );
          if (!words) paragraph.addAll(written);
          i = end - 1;
          if (!words) continue;
          flush();
          blocks.add(
            Container(
              key: const ValueKey('quote'),
              padding: const EdgeInsetsDirectional.only(start: 12),
              decoration: BoxDecoration(
                border: BorderDirectional(
                  start: BorderSide(color: c.muted, width: 2),
                ),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  for (final (n, block) in read(quoted, depth + 1).indexed)
                    Padding(
                      padding: EdgeInsets.only(top: n == 0 ? 0 : 8),
                      child: block,
                    ),
                ],
              ),
            ),
          );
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
          if (size > room) {
            blocks.add(plain(lines.sublist(start, i + 1)));
            continue;
          }
          room -= size;
          blocks.add(
            _WideTable(
              Table(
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
                              // Nothing at all cannot be marked, and its column
                              // would be missing where the table is copied.
                              n < row.length && row[n] != '' ? row[n] : ' ',
                              r == 0 ? strong : style,
                            ),
                          ),
                      ],
                    ),
                ],
              ),
            ),
          );
        } else if (_divider.hasMatch(line)) {
          flush();
          blocks.add(
            const Padding(
              padding: EdgeInsets.symmetric(vertical: 8),
              child: Divider(),
            ),
          );
        } else if (_item.firstMatch(line) case final match?) {
          flush();
          final mark = match[2]!;
          final number = RegExp(r'^\d').hasMatch(mark);
          blocks.add(
            Padding(
              padding: EdgeInsetsDirectional.only(
                start: match[1]!.length >= 2 ? 24 : 0,
              ),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  SizedBox(
                    width: number ? column : 24,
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
      return blocks;
    }

    return read(lines, 0);
  }

  static List<InlineSpan> _spans(String words, TextStyle mono, bool caret) {
    final spans = <InlineSpan>[];
    var at = 0;
    final unfinished = words.endsWith(_caret);
    final end = unfinished ? words.length - _caret.length : words.length;
    final line = words.lastIndexOf('\n') + 1;
    // In the last line of a text that goes on, an open mark is left out.
    String between(int from, int to) {
      if (!unfinished || to <= line) return words.substring(from, to);
      final cut = math.max(from, line);
      return words.substring(from, cut) +
          words.substring(cut, to).replaceAll(_openMark, '');
    }

    for (final match in _inline.allMatches(words)) {
      spans.add(TextSpan(text: between(at, match.start)));
      at = match.end;
      spans.add(switch (match) {
        // A link or a picture is its words and, in plain sight, its address.
        _ when match[2] != null => TextSpan(
          text: match[1]!.isEmpty ? match[2] : '${match[1]} (${match[2]})',
        ),
        _ when match[3] != null => TextSpan(
          style: const TextStyle(fontWeight: FontWeight.w600),
          children: _spans(match[3]!, mono, false),
        ),
        _ when match[4] != null => TextSpan(text: match[4], style: mono),
        _ => TextSpan(
          text: match[5],
          style: const TextStyle(fontStyle: FontStyle.italic),
        ),
      });
    }
    spans.add(TextSpan(text: between(at, end)));
    if (unfinished && caret) {
      spans.add(
        const WidgetSpan(
          alignment: PlaceholderAlignment.middle,
          child: TextCaret(),
        ),
      );
    }
    return spans;
  }
}

class _AnswerTextState extends State<AnswerText> {
  final _marking = _Marking();

  @override
  void dispose() {
    _marking.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => SelectionArea(
    child: SelectionContainer(
      delegate: _marking,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          for (final (i, block) in widget._blocks(context).indexed)
            Padding(
              padding: EdgeInsets.only(top: i == 0 ? 0 : 8),
              child: block,
            ),
        ],
      ),
    ),
  );
}

/// A table is as wide as its words. Where that is more than there is room for, a
/// bar under it says that it goes on.
class _WideTable extends StatefulWidget {
  const _WideTable(this.table);
  final Table table;

  @override
  State<_WideTable> createState() => _WideTableState();
}

class _WideTableState extends State<_WideTable> {
  final _across = ScrollController();
  final _marking = _Marking(beside: '\t');

  @override
  void dispose() {
    _across.dispose();
    _marking.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => RawScrollbar(
    controller: _across,
    thumbVisibility: true,
    trackVisibility: true,
    thumbColor: SandyColors.of(context).muted,
    trackColor: SandyColors.of(context).line,
    trackBorderColor: Colors.transparent,
    thickness: 6,
    radius: const Radius.circular(3),
    trackRadius: const Radius.circular(3),
    child: SingleChildScrollView(
      controller: _across,
      scrollDirection: Axis.horizontal,
      // Where the bar is.
      padding: const EdgeInsets.only(bottom: 10),
      child: SelectionContainer(delegate: _marking, child: widget.table),
    ),
  );
}

/// Marked words stay the same ones while others are added or moved. Flutter
/// keeps where on the screen they stood, and would mark what stands there now.
class _Marking extends StaticSelectionContainerDelegate {
  _Marking({this.beside = ' '});

  /// Stands in the copied words between two pieces of one line: a number and
  /// its words, or the cells of a table, which a sheet takes apart at a tab.
  final String beside;

  /// The paragraphs in which the marking starts and ends, and where in them.
  final _edges = <bool, (int, Offset)>{};

  void _note() {
    for (final end in const [false, true]) {
      final at = end ? currentSelectionEndIndex : currentSelectionStartIndex;
      if (at < 0 || _edges.containsKey(end)) continue;
      final marked = selectables[at].value;
      if ((end ? marked.endSelectionPoint : marked.startSelectionPoint)
          case final point?) {
        _edges[end] = (
          at,
          point.localPosition - Offset(0, point.lineHeight / 2),
        );
      }
    }
  }

  /// What stands lower begins a line of its own.
  @override
  SelectedContent? getSelectedContent() {
    final words = StringBuffer();
    Rect? before;
    for (final one in selectables) {
      final marked = one.getSelectedContent()?.plainText ?? '';
      if (marked.isEmpty) continue;
      final place = MatrixUtils.transformRect(
        one.getTransformTo(null),
        one.boundingBoxes.reduce((a, b) => a.expandToInclude(b)),
      );
      if (before != null) {
        words.write(place.top >= before.bottom - 1 ? '\n' : beside);
      }
      words.write(marked == ' ' ? '' : marked);
      before = place;
    }
    return before == null ? null : SelectedContent(plainText: '$words');
  }

  @override
  void remove(Selectable selectable) {
    _note();
    super.remove(selectable);
  }

  @override
  void didChangeSelectables() {
    _note();
    for (final MapEntry(key: end, value: (at, place)) in _edges.entries) {
      if (at >= selectables.length) continue;
      updateLastSelectionEdgeLocation(
        globalSelectionEdgeLocation: MatrixUtils.transformPoint(
          selectables[at].getTransformTo(null),
          place,
        ),
        forEnd: end,
      );
    }
    _edges.clear();
    super.didChangeSelectables();
  }
}
