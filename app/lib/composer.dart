/// The one editor: plain text with marks and atomic references beside it.
library;

import 'dart:convert';
import 'dart:math' as math;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'draft.dart';
import 'l10n/app_localizations.dart';
import 'menus.dart';
import 'paste.dart';
import 'ports.dart';
import 'theme.dart';

/// Formats that belong to whole lines.
const lineMarks = {'heading', 'bullet', 'quote', 'code_block'};

/// A choice the host currently permits.
class CatalogEntry {
  const CatalogEntry(
    this.kind,
    this.id,
    this.version,
    this.label, {
    this.target,
  });
  final String? target;
  final String kind;
  final String id;
  final String version;
  final String label;
}

typedef RefBuilder = Widget Function(Ref ref, bool selected);

class _Snapshot {
  const _Snapshot(this.value, this.marks, this.refs, this.files);
  final TextEditingValue value;
  final List<Mark> marks;
  final List<Ref> refs;
  final List<Ref> files;

  _Snapshot mapRefs(Ref Function(Ref) map) => _Snapshot(
    value,
    marks,
    [for (final ref in refs) map(ref)],
    [for (final file in files) map(file)],
  );
}

enum _Edit { typing, deleting, other }

int _count(String text) => placeholder.allMatches(text).length;

/// Keeps marks and references in step with every change to [text], and owns
/// undo so that all of them return together. The platform's composing range is
/// passed through untouched.
class ComposerController extends TextEditingController {
  ComposerController({this.now = DateTime.now});

  final DateTime Function() now;

  /// How one placeholder is drawn.
  RefBuilder? refBuilder;

  /// Stands for a revoked item in copied text.
  String unavailableLabel = '';

  ClipboardPort clipboard = const SystemClipboard();

  /// Files found on the clipboard go here.
  void Function(List<IncomingFile> files)? onPastedFiles;

  /// The text that a paste put at `[start, end)`.
  void Function(int start, int end)? onPasted;

  /// Where a `/` or `@` was just typed, outside composition. Pasted and
  /// inserted text never sets it.
  int? typedTrigger;

  List<Mark> _marks = const [];
  List<Ref> _refs = const [];
  List<Ref> _files = const [];

  /// Line formats chosen on an empty line, for what is typed next.
  final _pending = <String>{};
  final _undo = <_Snapshot>[];
  final _redo = <_Snapshot>[];
  _Edit _lastEdit = _Edit.other;
  int _lastOffset = 0;
  DateTime _lastTime = DateTime(0);

  /// Counts changes to text, marks, references or files, not to the selection.
  int get version => _version;
  int _version = 0;

  /// The last copy made in this app. After a cut, the first paste is a move
  /// and keeps identity.
  static (String, Content, {bool cut})? _fragment;

  Content get content => Content(text, List.unmodifiable(_marks), refs, files);

  List<Ref> get files => List.unmodifiable(_files);
  List<Ref> get refs => List.unmodifiable(_refs);

  /// What is in the draft, or can still be brought back by undo or paste.
  Iterable<Ref> get held => [
    ..._refs,
    ..._files,
    for (final step in [..._undo, ..._redo]) ...[...step.refs, ...step.files],
    ...?_fragment?.$2.refs,
  ];

  bool holds(String handle) => held.any((ref) => ref.handle == handle);
  List<Mark> get marks => _marks;

  _Snapshot get _snapshot => _Snapshot(value, _marks, _refs, _files);

  @override
  set value(TextEditingValue next) {
    typedTrigger = null;
    if (next.text == value.text) {
      if (next.selection != value.selection) _pending.clear();
      super.value = next;
    } else {
      _userEdit(next);
    }
  }

  /// Replaces everything, as when a stored draft is opened.
  void load(Content content, {int? base, int? extent}) {
    _undo.clear();
    _put(content, base: base, extent: extent);
  }

  void _put(Content content, {int? base, int? extent}) {
    _marks = mergeMarks(content.marks);
    _refs = [...content.refs];
    _files = [...content.files];
    _pending.clear();
    _redo.clear();
    _lastEdit = _Edit.other;
    final length = content.text.length;
    _version++;
    super.value = TextEditingValue(
      text: content.text,
      selection: TextSelection(
        baseOffset: (base ?? length).clamp(0, length),
        extentOffset: (extent ?? base ?? length).clamp(0, length),
      ),
    );
    // Marks or items may differ even when the text does not.
    notifyListeners();
  }

  void _userEdit(TextEditingValue next) {
    final old = value;
    final before = old.text;
    var after = next.text;
    final shorter = math.min(before.length, after.length);

    // The new caret sits at the end of the change, which decides between equal
    // neighbours such as two placeholders.
    final maxSuffix = next.selection.isValid
        ? after.length - next.selection.end
        : shorter;
    var suffix = 0;
    while (suffix < math.min(shorter, maxSuffix) &&
        before.codeUnitAt(before.length - 1 - suffix) ==
            after.codeUnitAt(after.length - 1 - suffix)) {
      suffix++;
    }
    var start = 0;
    while (start < shorter - suffix &&
        before.codeUnitAt(start) == after.codeUnitAt(start)) {
      start++;
    }
    final end = before.length - suffix;
    final removed = before.substring(start, end);
    var inserted = after.substring(start, after.length - suffix);

    // The first backspace over an item only selects it.
    if (removed == placeholder &&
        inserted.isEmpty &&
        old.composing.isCollapsed &&
        old.selection.isCollapsed &&
        old.selection.end == end &&
        next.selection == TextSelection.collapsed(offset: start)) {
      super.value = old.copyWith(
        selection: TextSelection(baseOffset: start, extentOffset: end),
      );
      return;
    }

    final had = _count(removed);
    var has = _count(inserted);
    if (has > had) {
      // A platform undo (shake on iOS) brings items back as bare characters.
      for (final snapshot in _undo.reversed) {
        if (snapshot.value.text == after) {
          _restore(snapshot, next);
          return;
        }
      }
      // Otherwise a pasted object character names no item: drop it.
      var seen = 0;
      final kept = inserted.replaceAllMapped(
        placeholder,
        (m) => seen++ < had ? placeholder : '',
      );
      final dropped = inserted.length - kept.length;
      inserted = kept;
      has = had;
      after = before.replaceRange(start, end, inserted);
      int shift(int offset) => math.max(0, math.min(offset - dropped, offset));
      next = TextEditingValue(
        text: after,
        selection: TextSelection(
          baseOffset: math.min(shift(next.selection.baseOffset), after.length),
          extentOffset: math.min(
            shift(next.selection.extentOffset),
            after.length,
          ),
        ),
      );
    }

    _remember(old, start, removed, inserted);
    _splice(start, end, inserted);
    if (has < had) {
      final first = _count(before.substring(0, start));
      _refs = [..._refs]..removeRange(first + has, first + had);
    }
    if (_pending.isNotEmpty && inserted.isNotEmpty) {
      _marks = mergeMarks([
        ..._marks,
        for (final name in _pending) Mark(name, start, start + inserted.length),
      ]);
      _pending.clear();
    }
    _version++;
    final composing = next.composing;
    if ((inserted == '/' || inserted == '@') &&
        (composing.isCollapsed ||
            composing.start > start ||
            composing.end <= start)) {
      typedTrigger = start;
    }
    super.value = next;
  }

  /// Starts a new undo group unless this change continues the last one.
  void _remember(
    TextEditingValue old,
    int start,
    String removed,
    String inserted,
  ) {
    final kind = removed.isEmpty && inserted.length <= 2 && inserted != '\n'
        ? _Edit.typing
        : inserted.isEmpty && removed.length <= 2
        ? _Edit.deleting
        : _Edit.other;
    final at = now();
    final continues =
        kind != _Edit.other &&
        kind == _lastEdit &&
        inserted != ' ' &&
        removed != placeholder &&
        (kind == _Edit.typing ? start : start + removed.length) ==
            _lastOffset &&
        at.difference(_lastTime) < const Duration(seconds: 1);
    // While composing, everything belongs to the group that began it.
    if (old.composing.isCollapsed && !continues) _undo.add(_snapshot);
    if (_undo.length > 200) _undo.removeAt(0);
    _redo.clear();
    _lastEdit = kind;
    _lastOffset = start + inserted.length;
    _lastTime = at;
  }

  /// Moves marks across the replacement of `[start, end)` with [inserted].
  void _splice(int start, int end, String inserted) {
    final length = inserted.length;
    final delta = length - (end - start);
    final newline = inserted.indexOf('\n');
    final moved = <Mark>[];
    for (final m in _marks) {
      int from;
      int to;
      if (start == end) {
        // Typing at the end of a format continues it; at its start does not.
        from = m.start >= start ? m.start + length : m.start;
        to = m.end >= start ? m.end + length : m.end;
        if (m.name == 'heading' && m.end == start && newline >= 0) {
          to = start + newline;
        }
      } else if (m.start <= start && m.end >= end) {
        from = m.start;
        to = m.end + delta;
      } else {
        from = m.start <= start
            ? m.start
            : m.start >= end
            ? m.start + delta
            : start + length;
        to = m.end <= start
            ? m.end
            : m.end >= end
            ? m.end + delta
            : start + length;
      }
      moved.add(m.at(from, to));
    }
    _marks = mergeMarks(moved);
  }

  /// Replaces `[start, end)` with a fragment as one undo step.
  void _replace(int start, int end, Content fragment) {
    _undo.add(_snapshot);
    _redo.clear();
    _lastEdit = _Edit.other;
    _splice(start, end, fragment.text);
    _marks = mergeMarks([
      ..._marks,
      for (final m in fragment.marks) m.at(m.start + start, m.end + start),
    ]);
    final first = _count(text.substring(0, start));
    _refs = [..._refs]
      ..replaceRange(
        first,
        first + _count(text.substring(start, end)),
        fragment.refs,
      );
    _version++;
    super.value = TextEditingValue(
      text: text.replaceRange(start, end, fragment.text),
      selection: TextSelection.collapsed(offset: start + fragment.text.length),
    );
    // One item in the place of another leaves the text as it was.
    notifyListeners();
  }

  TextSelection get _caret => selection.isValid
      ? selection
      : TextSelection.collapsed(offset: text.length);

  void insertText(String inserted) =>
      _replace(_caret.start, _caret.end, Content(inserted));

  void insertReference(Ref ref) =>
      _replace(_caret.start, _caret.end, Content(placeholder, const [], [ref]));

  /// Replaces `[start, end)` as one undo step.
  void replaceRange(int start, int end, Content fragment) =>
      _replace(start, end, fragment);

  /// One undo step that changes only marks or files.
  void _change(void Function() apply) {
    _undo.add(_snapshot);
    _redo.clear();
    _lastEdit = _Edit.other;
    apply();
    _version++;
    notifyListeners();
  }

  /// The file a change is about stays behind the attached ones. A file that is
  /// chosen again keeps its place, in the list or in the sentence, as it is now.
  void addFiles(List<Ref> chosen) {
    if (chosen.isEmpty) return;
    final added = {for (final f in chosen) f.handle ?? f.id: f};
    Ref now(Ref f) => added.remove(f.handle) ?? f;
    bool about(Ref f) => f.target == 'result';
    _change(() {
      _refs = [..._refs.map(now)];
      final there = [..._files.map(now)];
      _files = [
        ...there.where((f) => !about(f)),
        ...added.values,
        ...there.where(about),
      ];
    });
  }

  /// Where the item [id] stands in the sentence, if it does.
  int? _placeOf(String id) {
    final index = _refs.indexWhere((r) => r.id == id);
    return index < 0
        ? null
        : placeholder.allMatches(text).elementAt(index).start;
  }

  /// Takes the file [id] away, from the list or from the sentence.
  void removeFile(String id) {
    final at = _placeOf(id);
    if (at != null) return _replace(at, at + 1, const Content());
    _change(
      () => _files = [
        for (final f in _files)
          if (f.id != id) f,
      ],
    );
  }

  /// Puts [next] in the place of the file [id].
  void replaceFile(String id, Ref next) {
    final at = _placeOf(id);
    if (at != null) {
      return _replace(at, at + 1, Content(placeholder, const [], [next]));
    }
    _change(() => _files = [for (final f in _files) f.id == id ? next : f]);
  }

  /// Moves a file so that it ends up at [index].
  void moveFile(String id, int index) {
    final from = _files.indexWhere((f) => f.id == id);
    final to = index.clamp(0, _files.length - 1);
    if (from < 0 || from == to) return;
    _change(() {
      final next = [..._files];
      next.insert(to, next.removeAt(from));
      _files = next;
    });
  }

  /// Names an attached file at `[start, end)` of the sentence instead of beside
  /// it, so it is still sent exactly once.
  void placeFile(String id, int start, int end) {
    final file = _files.where((f) => f.id == id).firstOrNull;
    if (file == null) return;
    _replace(start, end, Content(placeholder, const [], [file]));
    _files = [
      for (final f in _files)
        if (f.id != id) f,
    ];
    notifyListeners();
  }

  /// Folds `[start, end)` into one label that keeps the exact text and marks.
  /// Only for words: a file must stay where the person can see it.
  void fold(int start, int end) {
    final fragment = _slice(start, end);
    final line = fragment.text
        .split('\n')
        .map((l) => l.replaceAll(placeholder, '').trim())
        .firstWhere((l) => l.isNotEmpty, orElse: () => '');
    final ref = Ref(
      kind: 'paste',
      id: newId(),
      version: '1',
      label: line.characters.take(60).toString(),
      size: utf8.encode(fragment.text).length,
      fold: fragment,
    );
    _replace(start, end, Content(placeholder, const [], [ref]));
  }

  /// Puts a folded paste back as text, where its label stands.
  void unfold(String id) {
    final matches = placeholder.allMatches(text).toList();
    for (var i = 0; i < _refs.length; i++) {
      final fragment = _refs[i].id == id ? _refs[i].fold : null;
      if (fragment == null) continue;
      _replace(matches[i].start, matches[i].end, fragment);
      return;
    }
  }

  /// The whole lines that the selection touches, without the last line break.
  (int, int) get _lines {
    final range = _caret;
    final start = range.start == 0
        ? 0
        : text.lastIndexOf('\n', range.start - 1) + 1;
    final from = range.end > range.start ? range.end - 1 : range.end;
    final next = text.indexOf('\n', math.max(from, start));
    return (start, next < 0 ? text.length : next);
  }

  bool hasMark(String name) {
    final (start, end) = lineMarks.contains(name)
        ? _lines
        : (_caret.start, _caret.end);
    return _pending.contains(name) ||
        (end > start &&
            _marks.any(
              (m) => m.name == name && m.start <= start && m.end >= end,
            ));
  }

  /// Turns a format on or off for the selection, or for its lines.
  void toggleMark(String name) {
    final (start, end) = lineMarks.contains(name)
        ? _lines
        : (_caret.start, _caret.end);
    if (start >= end) {
      if (lineMarks.contains(name)) {
        if (!_pending.remove(name)) _pending.add(name);
        notifyListeners();
      }
      return;
    }
    final covered = _marks.any(
      (m) => m.name == name && m.start <= start && m.end >= end,
    );
    _change(
      () => _marks = mergeMarks([
        for (final m in _marks)
          if (covered && m.name == name) ...[
            m.at(m.start, math.min(m.end, start)),
            m.at(math.max(m.start, end), m.end),
          ] else
            m,
        if (!covered) Mark(name, start, end),
      ]),
    );
  }

  /// Links the selection, or inserts the address when nothing is selected.
  /// Returns false for an address that is not a web or mail link.
  bool setLink(int start, int end, String url) {
    final safe = safeUrl(url);
    if (safe == null) return false;
    if (start == end) {
      _replace(
        start,
        end,
        Content(safe, [
          Mark('link', 0, safe.length, {'url': safe}),
        ]),
      );
    } else {
      _change(
        () => _marks = mergeMarks([
          for (final m in _marks)
            if (m.name == 'link') ...[
              m.at(m.start, math.min(m.end, start)),
              m.at(math.max(m.start, end), m.end),
            ] else
              m,
          Mark('link', start, end, {'url': safe}),
        ]),
      );
    }
    return true;
  }

  Content _slice(int start, int end) {
    final first = _count(text.substring(0, start));
    return Content(text.substring(start, end), [
      for (final m in _marks)
        if (m.start < end && m.end > start)
          m.at(math.max(m.start, start) - start, math.min(m.end, end) - start),
    ], _refs.sublist(first, first + _count(text.substring(start, end))));
  }

  /// Moves the item at [index] to the text offset [offset].
  void moveReference(int index, int offset) {
    final matches = placeholder.allMatches(text).toList();
    final from = matches[index].start;
    final group = _undo.length + 1;
    final fragment = _slice(from, from + 1);
    _replace(from, from + 1, const Content());
    final to = (offset > from ? offset - 1 : offset).clamp(0, text.length);
    _replace(to, to, fragment);
    _undo.length = group;
  }

  static bool _same(Ref a, Ref b) =>
      a.kind == b.kind &&
      a.target == b.target &&
      a.id == b.id &&
      a.version == b.version;

  /// Puts [next] in the place of every reference with the identity of [old].
  void swapReference(Ref old, Ref next) =>
      _change(() => _refs = [for (final r in _refs) _same(r, old) ? next : r]);

  /// Takes every reference with the identity of [ref] out of the sentence, as
  /// one undo step.
  void removeReference(Ref ref) {
    final places = [
      for (final (i, match) in placeholder.allMatches(text).indexed)
        if (_same(_refs[i], ref)) match.start,
    ];
    final group = _undo.length + 1;
    for (final at in places.reversed) {
      _replace(at, at + 1, const Content());
    }
    if (places.isNotEmpty) _undo.length = group;
  }

  /// Applies permitted choices. They match by identity, never by name, and an
  /// absent or empty list changes nothing.
  void applyCatalog(Iterable<CatalogEntry> entries) {
    _mapEverywhere((ref) {
      for (final e in entries) {
        if (e.kind == ref.kind &&
            (e.target == null || e.target == ref.target) &&
            e.id == ref.id &&
            e.version == ref.version &&
            !ref.unavailable) {
          return ref.renamed(e.label);
        }
      }
      return ref;
    });
  }

  /// Marks an item unavailable and forgets its details everywhere, undo and
  /// clipboard included.
  void revoke(String id, String version) {
    _fragment = null;
    _mapEverywhere(
      (ref) => ref.id == id && ref.version == version ? ref.revoked() : ref,
    );
  }

  /// Changes items in the draft and in every step that could bring them back.
  void _mapEverywhere(Ref Function(Ref) map) {
    for (final stack in [_undo, _redo]) {
      for (var i = 0; i < stack.length; i++) {
        stack[i] = stack[i].mapRefs(map);
      }
    }
    var changed = false;
    List<Ref> apply(List<Ref> from) {
      final next = [for (final ref in from) map(ref)];
      for (var i = 0; i < next.length; i++) {
        changed |=
            next[i].label != from[i].label || next[i].state != from[i].state;
      }
      return next;
    }

    final refs = apply(_refs);
    final files = apply(_files);
    if (!changed) return;
    _refs = refs;
    _files = files;
    _version++;
    notifyListeners();
  }

  void _restore(_Snapshot snapshot, TextEditingValue value) {
    _marks = snapshot.marks;
    _refs = snapshot.refs;
    _files = snapshot.files;
    _lastEdit = _Edit.other;
    _version++;
    super.value = value;
    // Items may differ even when the text does not.
    notifyListeners();
  }

  void _step(List<_Snapshot> from, List<_Snapshot> to) {
    // Never pull text out from under an input method.
    if (from.isEmpty || !value.composing.isCollapsed) return;
    to.add(_snapshot);
    final snapshot = from.removeLast();
    _restore(snapshot, snapshot.value.copyWith(composing: TextRange.empty));
  }

  void undo() => _step(_undo, _redo);
  void redo() => _step(_redo, _undo);

  Future<void> copy({bool cut = false}) async {
    final range = selection;
    if (!range.isValid || range.isCollapsed) return;
    final fragment = _slice(range.start, range.end);
    final plain = fragment.spelled((item) => item.plain(unavailableLabel)).text;
    _fragment = (plain, fragment, cut: false);
    await Clipboard.setData(ClipboardData(text: plain));
    if (cut && selection == range) {
      _replace(range.start, range.end, const Content());
      _fragment = (plain, fragment, cut: true);
    }
  }

  /// A pasted file or folded text is an item of its own. One being [moved]
  /// keeps its identity, unless the request already has it.
  Content _distinct(Content pasted, {required bool moved}) {
    final from = _count(text.substring(0, _caret.start));
    final to = _count(text.substring(0, _caret.end));
    final here = {
      for (final ref in [..._files, ..._refs.take(from), ..._refs.skip(to)])
        ref.id,
    };
    return Content(pasted.text, pasted.marks, [
      for (final ref in pasted.refs)
        (ref.handle != null || ref.fold != null) && !(moved && here.add(ref.id))
            ? ref.again()
            : ref,
    ]);
  }

  /// [plain] drops the formatting of what was copied elsewhere.
  Future<void> paste({bool plain = false}) async {
    final data = await clipboard.read();
    if (data == null) return;
    if (data.files.isNotEmpty) onPastedFiles?.call(data.files);
    final html = plain ? null : data.html;
    final text = data.text;
    final own = _fragment;
    final Content fragment;
    var moved = false;
    if (!plain && own != null && own.$1 == text) {
      fragment = own.$2;
      moved = own.cut;
      _fragment = (own.$1, own.$2, cut: false);
    } else if (html != null) {
      fragment = htmlToContent(html);
    } else if (text != null) {
      fragment = Content(
        text.replaceAll('\r\n', '\n').replaceAll(placeholder, ''),
      );
    } else {
      return;
    }
    if (fragment.text.isEmpty) return;
    final start = _caret.start;
    _replace(start, _caret.end, _distinct(fragment, moved: moved));
    onPasted?.call(start, start + fragment.text.length);
  }

  @override
  TextSpan buildTextSpan({
    required BuildContext context,
    TextStyle? style,
    required bool withComposing,
  }) {
    return markedText(
      text,
      _marks,
      SandyColors.of(context),
      style: style,
      composing: withComposing && value.isComposingRangeValid
          ? value.composing
          : TextRange.empty,
      itemAt: (index, start) {
        if (index >= _refs.length) return null;
        final selected =
            selection.isValid &&
            selection.start <= start &&
            selection.end > start;
        return WidgetSpan(
          alignment: PlaceholderAlignment.middle,
          child:
              refBuilder?.call(_refs[index], selected) ??
              Text(_refs[index].label),
        );
      },
    );
  }
}

/// How text with marks looks, in the editor and in a saved request. [itemAt]
/// draws the nth placeholder, which stands at `start`.
TextSpan markedText(
  String text,
  List<Mark> marks,
  SandyColors c, {
  TextStyle? style,
  TextRange composing = TextRange.empty,
  InlineSpan? Function(int index, int start)? itemAt,
}) {
  final cuts = <int>{
    0,
    text.length,
    if (composing.isValid) ...[composing.start, composing.end],
    for (final m in marks) ...[m.start, m.end],
    for (final m in placeholder.allMatches(text)) ...[m.start, m.end],
  }.where((i) => i >= 0 && i <= text.length).toList()..sort();

  final spans = <InlineSpan>[];
  var ref = 0;
  for (var i = 0; i + 1 < cuts.length; i++) {
    final start = cuts[i];
    final run = text.substring(start, cuts[i + 1]);
    if (run == placeholder) {
      final item = itemAt?.call(ref, start);
      if (item != null) {
        spans.add(item);
        ref++;
        continue;
      }
    }
    final here = [
      for (final m in marks)
        if (m.start <= start && start < m.end) m,
    ];
    final names = {for (final m in here) m.name};
    final code = names.contains('code') || names.contains('code_block');
    final quote = names.contains('quote');
    final label = names.contains('item');
    final gone = here.any((m) => m.extra['unavailable'] == true);
    final underline =
        names.contains('link') ||
        (composing.isValid &&
            start >= composing.start &&
            start < composing.end);
    spans.add(
      TextSpan(
        text: run,
        style: TextStyle(
          fontWeight: names.contains('bold') || names.contains('heading')
              ? FontWeight.w600
              : label
              ? FontWeight.w500
              : null,
          fontStyle: names.contains('italic') ? FontStyle.italic : null,
          fontSize: names.contains('heading') ? 17 : null,
          fontFamily: code ? monoFamily : null,
          backgroundColor: gone
              ? c.attentionGround
              : code || label
              ? c.docket
              : null,
          color: gone
              ? c.attention
              : names.contains('link')
              ? c.accent
              : quote
              ? c.ink2
              : null,
          decoration: underline ? TextDecoration.underline : null,
        ),
      ),
    );
  }
  return TextSpan(style: style, children: spans);
}

/// Draws the bullets and quote bars of [content] beside the text in [child].
class Gutter extends StatelessWidget {
  const Gutter({
    super.key,
    required this.content,
    this.repaint,
    required this.child,
  });
  final Content Function() content;

  /// Tells when to draw again between builds.
  final Listenable? repaint;
  final Widget child;

  @override
  Widget build(BuildContext context) => Builder(
    builder: (field) => CustomPaint(
      foregroundPainter: _Gutter(
        content,
        field,
        SandyColors.of(context).ink2,
        repaint,
      ),
      child: child,
    ),
  );
}

/// Draws what belongs beside a line: its bullet or its quote bar.
class _Gutter extends CustomPainter {
  _Gutter(this.content, this.field, this.color, Listenable? repaint)
    : super(repaint: repaint);
  final Content Function() content;
  final BuildContext field;
  final Color color;

  static RenderEditable? _find(RenderObject? from) {
    if (from is RenderEditable) return from;
    RenderEditable? found;
    from?.visitChildren((child) => found ??= _find(child));
    return found;
  }

  @override
  void paint(Canvas canvas, Size size) {
    final drawn = content();
    final marks = [
      for (final m in drawn.marks)
        if (m.name == 'bullet' || m.name == 'quote') m,
    ];
    if (marks.isEmpty) return;
    final box = field.findRenderObject();
    final editable = _find(box);
    if (box is! RenderBox || editable == null) return;
    final text = drawn.text;
    final paint = Paint()..color = color;
    canvas.clipRect(Offset.zero & size);
    var line = 0;
    while (line <= text.length) {
      for (final m in marks) {
        if (m.start <= line && line < m.end) {
          final caret = editable.getLocalRectForCaret(
            TextPosition(offset: line),
          );
          final at = box.globalToLocal(editable.localToGlobal(caret.topLeft));
          if (m.name == 'bullet') {
            canvas.drawCircle(at + Offset(-7, caret.height / 2), 2.5, paint);
          } else {
            canvas.drawRect(
              Rect.fromLTWH(at.dx - 9, at.dy, 2, caret.height),
              paint,
            );
          }
        }
      }
      final next = text.indexOf('\n', line);
      if (next < 0) break;
      line = next + 1;
    }
  }

  @override
  bool shouldRepaint(_Gutter old) => true;
}

bool isDesktop(TargetPlatform platform) => const {
  TargetPlatform.macOS,
  TargetPlatform.linux,
  TargetPlatform.windows,
}.contains(platform);

/// The inline label for one attachment or reference.
class RefChip extends StatelessWidget {
  const RefChip(
    this.item, {
    super.key,
    required this.label,
    this.selected = false,
    this.icon,
    this.attention = false,
  });
  final IconData? icon;

  /// The person has to decide about it.
  final bool attention;
  final Ref item;
  final String label;
  final bool selected;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final marked = attention || item.unavailable;
    final color = marked ? c.attention : c.ink;
    // The editor already scales inline widgets with the text.
    return Container(
      constraints: const BoxConstraints(maxWidth: 220),
      margin: const EdgeInsets.symmetric(horizontal: 2),
      padding: const EdgeInsets.symmetric(horizontal: 6),
      decoration: BoxDecoration(
        color: marked ? c.attentionGround : c.docket,
        borderRadius: BorderRadius.circular(4),
        border: Border.all(
          color: selected ? c.accent : Colors.transparent,
          width: 1.5,
        ),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(
            item.unavailable
                ? Icons.block_outlined
                : icon ?? Icons.description_outlined,
            size: 14,
            color: color,
          ),
          const SizedBox(width: 4),
          Flexible(
            child: Text(
              label,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              textScaler: TextScaler.noScaling,
              style: Theme.of(context).textTheme.bodyMedium!.copyWith(
                color: color,
                fontWeight: FontWeight.w500,
                height: 1.3,
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// The text area, its own buttons below it and the send action.
class Composer extends StatelessWidget {
  const Composer({
    super.key,
    required this.controller,
    required this.focusNode,
    required this.scrollController,
    required this.label,
    required this.hint,
    required this.sendLabel,
    required this.onSend,
    required this.enterAddsLine,
    this.header,
    this.sheets,
    this.rise = 0,
    this.cover,
    this.tools = const [],
    this.end = const [],
    this.expanded = false,
    this.intercept,
    this.onLink,
    this.onExpand,
    this.onAttach,
    this.onSuggestion,
  });

  /// Fills the height it is given.
  final bool expanded;

  /// Sees keys first, for an open suggestion list.
  final KeyEventResult Function(KeyEvent event)? intercept;
  final VoidCallback? onLink;
  final VoidCallback? onExpand;
  final VoidCallback? onAttach;

  /// Takes the suggestion, if one is shown.
  final VoidCallback? onSuggestion;

  final ComposerController controller;
  final FocusNode focusNode;
  final ScrollController scrollController;
  final String label;
  final String hint;
  final String sendLabel;

  /// Always there to press: it says itself why nothing left.
  final VoidCallback onSend;
  final bool enterAddsLine;
  final Widget? header;

  /// Stands in the upper edge of the box and reaches [rise] above it.
  final Widget? sheets;
  final double rise;

  /// Takes the place of the text and its buttons. Both are kept behind it.
  final Widget? cover;

  /// At the start of the bar, and at its end before Send.
  final List<Widget> tools, end;

  /// Large letters on a phone leave no [room] for the tools beside Send.
  static bool twoRows(BuildContext context, double room) =>
      room < MediaQuery.textScalerOf(context).scale(300);

  KeyEventResult _onKey(BuildContext context, KeyEvent event) {
    final keys = HardwareKeyboard.instance;
    final desktop = isDesktop(Theme.of(context).platform);
    final command = keys.isMetaPressed || keys.isControlPressed;
    // While composing, keys belong to the input method.
    if (controller.value.composing.isCollapsed) {
      final taken = intercept?.call(event);
      if (taken == KeyEventResult.handled) return taken!;
    }
    if (event is KeyDownEvent && command && _shortcut(event.logicalKey)) {
      return KeyEventResult.handled;
    }
    final enter =
        event.logicalKey == LogicalKeyboardKey.enter ||
        event.logicalKey == LogicalKeyboardKey.numpadEnter;
    // On touch keyboards Return stays a newline. During composition Enter
    // belongs to the input method.
    if (!enter ||
        !desktop ||
        event is KeyUpEvent ||
        !controller.value.composing.isCollapsed) {
      return KeyEventResult.ignored;
    }
    final newline = !command && (keys.isShiftPressed || enterAddsLine);
    if (newline) {
      controller.insertText('\n');
    } else if (event is KeyDownEvent) {
      onSend();
    }
    return KeyEventResult.handled;
  }

  bool _shortcut(LogicalKeyboardKey key) {
    final shift = HardwareKeyboard.instance.isShiftPressed;
    void Function()? mark(String name) =>
        () => controller.toggleMark(name);
    final run = switch (key) {
      LogicalKeyboardKey.keyB when !shift => mark('bold'),
      LogicalKeyboardKey.keyI when !shift => mark('italic'),
      LogicalKeyboardKey.keyE when !shift => mark('code'),
      LogicalKeyboardKey.keyC when shift => mark('code_block'),
      LogicalKeyboardKey.keyH when shift => mark('heading'),
      // Shift changes what a digit key is called on some layouts.
      LogicalKeyboardKey.digit8 ||
      LogicalKeyboardKey.asterisk when shift => mark('bullet'),
      LogicalKeyboardKey.digit9 ||
      LogicalKeyboardKey.parenthesisLeft when shift => mark('quote'),
      LogicalKeyboardKey.keyK when !shift => onLink,
      LogicalKeyboardKey.keyE when shift => onExpand,
      LogicalKeyboardKey.keyA when shift => onAttach,
      LogicalKeyboardKey.keyV when shift => () => controller.paste(plain: true),
      LogicalKeyboardKey.keyJ when !shift => onSuggestion,
      _ => null,
    };
    run?.call();
    return run != null;
  }

  Widget _contextMenu(BuildContext context, EditableTextState editable) {
    VoidCallback? own(ContextMenuButtonItem item) {
      final action = switch (item.type) {
        ContextMenuButtonType.copy => () => controller.copy(),
        ContextMenuButtonType.cut => () => controller.copy(cut: true),
        ContextMenuButtonType.paste => controller.paste,
        _ => null,
      };
      if (action == null) return item.onPressed;
      return () {
        editable.hideToolbar();
        action();
      };
    }

    final t = AppLocalizations.of(context);
    final items = editable.contextMenuButtonItems;
    return AdaptiveTextSelectionToolbar.buttonItems(
      anchors: editable.contextMenuAnchors,
      buttonItems: [
        for (final item in items) item.copyWith(onPressed: own(item)),
        if (items.any((i) => i.type == ContextMenuButtonType.paste))
          ContextMenuButtonItem(
            label: t.pastePlain,
            onPressed: () {
              editable.hideToolbar();
              controller.paste(plain: true);
            },
          ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final c = SandyColors.of(context);
    final desktop = isDesktop(theme.platform);
    final target = desktop ? 40.0 : 48.0;
    final field = Actions(
      actions: {
        UndoTextIntent: CallbackAction<UndoTextIntent>(
          onInvoke: (_) => controller.undo(),
        ),
        RedoTextIntent: CallbackAction<RedoTextIntent>(
          onInvoke: (_) => controller.redo(),
        ),
        CopySelectionTextIntent: CallbackAction<CopySelectionTextIntent>(
          onInvoke: (intent) => controller.copy(cut: intent.collapseSelection),
        ),
        PasteTextIntent: CallbackAction<PasteTextIntent>(
          onInvoke: (_) => controller.paste(),
        ),
      },
      child: Focus(
        canRequestFocus: false,
        skipTraversal: true,
        onKeyEvent: (_, event) => _onKey(context, event),
        child: Semantics(
          label: label,
          child: TextField(
            // With the cursor what stands below it is seen, where Send is.
            scrollPadding: EdgeInsets.fromLTRB(
              20,
              20,
              20,
              MediaQuery.textScalerOf(context).scale(80),
            ),
            key: const Key('composer'),
            controller: controller,
            focusNode: focusNode,
            scrollController: scrollController,
            autofocus: true,
            selectAllOnFocus: false,
            expands: expanded,
            minLines: expanded ? null : 2,
            maxLines: null,
            textAlignVertical: TextAlignVertical.top,
            keyboardType: TextInputType.multiline,
            textInputAction: TextInputAction.newline,
            textCapitalization: TextCapitalization.sentences,
            contextMenuBuilder: _contextMenu,
            style: theme.textTheme.bodyLarge,
            decoration: InputDecoration(
              hintText: hint,
              hintStyle: theme.textTheme.bodyLarge!.copyWith(color: c.muted),
              hintMaxLines: 3,
              border: InputBorder.none,
              isCollapsed: true,
              contentPadding: const EdgeInsets.fromLTRB(16, 14, 16, 4),
            ),
          ),
        ),
      ),
    );

    // Bullets and quote bars are drawn in the margin, beside the text.
    final decorated = Gutter(
      content: () => controller.content,
      repaint: Listenable.merge([controller, scrollController]),
      child: field,
    );

    final editor = Column(
      mainAxisSize: expanded ? MainAxisSize.max : MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // The buttons are laid out first, on one line or two. What explains
        // then gives way before the text does.
        Flexible(
          fit: expanded ? FlexFit.tight : FlexFit.loose,
          child: LayoutBuilder(
            builder: (context, room) => Column(
              mainAxisSize: expanded ? MainAxisSize.max : MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (header case final header?)
                  ConstrainedBox(
                    constraints: BoxConstraints(
                      maxHeight: math.max(
                        0,
                        room.maxHeight -
                            MediaQuery.textScalerOf(context).scale(48),
                      ),
                    ),
                    child: SingleChildScrollView(child: header),
                  ),
                Flexible(
                  fit: expanded ? FlexFit.tight : FlexFit.loose,
                  child: decorated,
                ),
              ],
            ),
          ),
        ),
        Padding(
          padding: const EdgeInsets.all(8),
          child: IconButtonTheme(
            data: IconButtonThemeData(
              style: theme.iconButtonTheme.style!.copyWith(
                minimumSize: WidgetStatePropertyAll(Size.square(target)),
                visualDensity: VisualDensity.standard,
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
            ),
            child: BoxBar(
              child: LayoutBuilder(
                key: const Key('toolbar'),
                builder: (context, room) {
                  final start = Wrap(
                    spacing: 4,
                    runSpacing: 4,
                    children: tools,
                  );
                  final last = Row(
                    mainAxisSize: MainAxisSize.min,
                    spacing: 8,
                    children: [
                      ...end,
                      // A long word in large text wraps rather than overflow.
                      Flexible(
                        child: FilledButton(
                          key: const Key('send'),
                          style: FilledButton.styleFrom(
                            minimumSize: Size(64, target),
                            padding: const EdgeInsets.symmetric(
                              horizontal: 20,
                              vertical: 8,
                            ),
                            visualDensity: VisualDensity.standard,
                            tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                          ),
                          onPressed: onSend,
                          child: Text(sendLabel),
                        ),
                      ),
                    ],
                  );
                  if (twoRows(context, room.maxWidth)) {
                    return Column(
                      spacing: 4,
                      children: [
                        Align(
                          alignment: AlignmentDirectional.centerStart,
                          child: start,
                        ),
                        Align(
                          alignment: AlignmentDirectional.centerEnd,
                          child: last,
                        ),
                      ],
                    );
                  }
                  return Row(
                    children: [
                      Expanded(child: start),
                      const SizedBox(width: 4),
                      last,
                    ],
                  );
                },
              ),
            ),
          ),
        ),
      ],
    );

    // Its own buttons are part of the editor: tapping one keeps focus.
    return TextFieldTapRegion(
      child: Stack(
        children: [
          Positioned.fill(
            top: rise,
            child: ListenableBuilder(
              listenable: focusNode,
              builder: (context, _) => AnimatedContainer(
                duration: MediaQuery.disableAnimationsOf(context)
                    ? Duration.zero
                    : motionDuration,
                curve: motionCurve,
                decoration: BoxDecoration(
                  color: c.raised,
                  borderRadius: BorderRadius.circular(16),
                  border: Border.all(
                    color: focusNode.hasFocus || cover != null
                        ? c.accent
                        : c.line,
                    width: 1.5,
                  ),
                ),
              ),
            ),
          ),
          Padding(
            // Inside the border.
            padding: const EdgeInsets.all(1.5),
            child: Column(
              mainAxisSize: expanded ? MainAxisSize.max : MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                // Always one child, so that the editor stays the same one.
                sheets ?? const SizedBox.shrink(),
                Flexible(
                  fit: expanded ? FlexFit.tight : FlexFit.loose,
                  child: Stack(
                    fit: StackFit.passthrough,
                    children: [
                      Offstage(
                        offstage: cover != null,
                        child: ExcludeFocus(
                          excluding: cover != null,
                          child: editor,
                        ),
                      ),
                      ?cover,
                    ],
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
