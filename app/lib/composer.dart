/// The one editor: plain text with marks and atomic references beside it.
library;

import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'draft.dart';
import 'theme.dart';

/// A choice the host currently permits.
class CatalogEntry {
  const CatalogEntry(this.kind, this.id, this.version, this.label);
  final String kind;
  final String id;
  final String version;
  final String label;
}

typedef RefBuilder = Widget Function(Ref ref, bool selected);

class _Snapshot {
  const _Snapshot(this.value, this.marks, this.refs);
  final TextEditingValue value;
  final List<Mark> marks;
  final List<Ref> refs;

  _Snapshot mapRefs(Ref Function(Ref) map) =>
      _Snapshot(value, marks, [for (final ref in refs) map(ref)]);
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

  List<Mark> _marks = const [];
  List<Ref> _refs = const [];
  final _undo = <_Snapshot>[];
  final _redo = <_Snapshot>[];
  _Edit _lastEdit = _Edit.other;
  int _lastOffset = 0;
  DateTime _lastTime = DateTime(0);

  /// Counts changes to text, marks or references, not to the selection.
  int get version => _version;
  int _version = 0;

  /// The last copy made in this app, so pasting it keeps identity.
  static (String, Content)? _fragment;

  Content get content =>
      Content(text, List.unmodifiable(_marks), List.unmodifiable(_refs));

  _Snapshot get _snapshot => _Snapshot(value, _marks, _refs);

  @override
  set value(TextEditingValue next) {
    if (next.text == value.text) {
      super.value = next;
    } else {
      _userEdit(next);
    }
  }

  /// Replaces everything, as when a stored draft is opened.
  void load(Content content, {int? base, int? extent}) {
    _marks = [...content.marks];
    _refs = [...content.refs];
    _undo.clear();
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
    _version++;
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
  }

  TextSelection get _caret => selection.isValid
      ? selection
      : TextSelection.collapsed(offset: text.length);

  void insertText(String inserted) =>
      _replace(_caret.start, _caret.end, Content(inserted));

  void insertReference(Ref ref) =>
      _replace(_caret.start, _caret.end, Content(placeholder, const [], [ref]));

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

  void toggleMark(String name) {
    final range = _caret;
    if (range.isCollapsed) return;
    final start = range.start;
    final end = range.end;
    final covered = _marks.any(
      (m) => m.name == name && m.start <= start && m.end >= end,
    );
    _undo.add(_snapshot);
    _redo.clear();
    _lastEdit = _Edit.other;
    _marks = mergeMarks([
      for (final m in _marks)
        if (covered && m.name == name) ...[
          m.at(m.start, math.min(m.end, start)),
          m.at(math.max(m.start, end), m.end),
        ] else
          m,
      if (!covered) Mark(name, start, end),
    ]);
    _version++;
    notifyListeners();
  }

  /// Applies permitted choices. They match by identity, never by name, and an
  /// absent or empty list changes nothing.
  void applyCatalog(Iterable<CatalogEntry> entries) {
    _mapRefs((ref) {
      for (final e in entries) {
        if (e.kind == ref.kind &&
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
    Ref map(Ref ref) =>
        ref.id == id && ref.version == version ? ref.revoked() : ref;
    for (final stack in [_undo, _redo]) {
      for (var i = 0; i < stack.length; i++) {
        stack[i] = stack[i].mapRefs(map);
      }
    }
    _fragment = null;
    _mapRefs(map);
  }

  void _mapRefs(Ref Function(Ref) map) {
    final refs = [for (final ref in _refs) map(ref)];
    if (listEquals(refs, _refs)) return;
    var changed = false;
    for (var i = 0; i < refs.length; i++) {
      changed |=
          refs[i].label != _refs[i].label || refs[i].state != _refs[i].state;
    }
    if (!changed) return;
    _refs = refs;
    _version++;
    notifyListeners();
  }

  void _restore(_Snapshot snapshot, TextEditingValue value) {
    _marks = snapshot.marks;
    _refs = snapshot.refs;
    _lastEdit = _Edit.other;
    _version++;
    super.value = value;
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
    var ref = 0;
    final plain = fragment.text.replaceAllMapped(placeholder, (_) {
      final item = fragment.refs[ref++];
      return item.unavailable ? unavailableLabel : item.label;
    });
    _fragment = (plain, fragment);
    await Clipboard.setData(ClipboardData(text: plain));
    if (cut && selection == range) {
      _replace(range.start, range.end, const Content());
    }
  }

  Future<void> paste() async {
    final data = await Clipboard.getData(Clipboard.kTextPlain);
    final plain = data?.text;
    if (plain == null) return;
    final own = _fragment;
    _replace(
      _caret.start,
      _caret.end,
      own != null && own.$1 == plain
          ? own.$2
          : Content(plain.replaceAll(placeholder, '')),
    );
  }

  @override
  TextSpan buildTextSpan({
    required BuildContext context,
    TextStyle? style,
    required bool withComposing,
  }) {
    final c = SandyColors.of(context);
    final composing = withComposing && value.isComposingRangeValid
        ? value.composing
        : TextRange.empty;
    final cuts = <int>{
      0,
      text.length,
      if (composing.isValid) ...[composing.start, composing.end],
      for (final m in _marks) ...[m.start, m.end],
      for (final m in placeholder.allMatches(text)) ...[m.start, m.end],
    }.where((i) => i >= 0 && i <= text.length).toList()..sort();

    final spans = <InlineSpan>[];
    var ref = 0;
    for (var i = 0; i + 1 < cuts.length; i++) {
      final start = cuts[i];
      final run = text.substring(start, cuts[i + 1]);
      if (run == placeholder && ref < _refs.length) {
        final selected =
            selection.isValid &&
            selection.start <= start &&
            selection.end > start;
        spans.add(
          WidgetSpan(
            alignment: PlaceholderAlignment.middle,
            child:
                refBuilder?.call(_refs[ref], selected) ??
                Text(_refs[ref].label),
          ),
        );
        ref++;
        continue;
      }
      final names = {
        for (final m in _marks)
          if (m.start <= start && start < m.end) m.name,
      };
      final code = names.contains('code') || names.contains('codeBlock');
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
                : null,
            fontStyle: names.contains('italic') ? FontStyle.italic : null,
            fontSize: names.contains('heading') ? 17 : null,
            fontFamily: code ? monoFamily : null,
            backgroundColor: code ? c.docket : null,
            color: names.contains('link') ? c.accent : null,
            decoration: underline ? TextDecoration.underline : null,
          ),
        ),
      );
    }
    return TextSpan(style: style, children: spans);
  }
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
  });
  final Ref item;
  final String label;
  final bool selected;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final color = item.unavailable ? c.attention : c.ink;
    // The editor already scales inline widgets with the text.
    return Container(
      constraints: const BoxConstraints(maxWidth: 220),
      margin: const EdgeInsets.symmetric(horizontal: 2),
      padding: const EdgeInsets.symmetric(horizontal: 6),
      decoration: BoxDecoration(
        color: item.unavailable ? c.attentionGround : c.docket,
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
                : item.kind == 'attachment'
                ? Icons.description_outlined
                : Icons.bookmark_outline,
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
    this.tools = const [],
  });

  final ComposerController controller;
  final FocusNode focusNode;
  final ScrollController scrollController;
  final String label;
  final String hint;
  final String sendLabel;

  /// Null while there is nothing that can be sent.
  final VoidCallback? onSend;
  final bool enterAddsLine;
  final Widget? header;
  final List<Widget> tools;

  KeyEventResult _onKey(BuildContext context, KeyEvent event) {
    final keys = HardwareKeyboard.instance;
    final desktop = isDesktop(Theme.of(context).platform);
    final command = keys.isMetaPressed || keys.isControlPressed;
    if (event is KeyDownEvent && command) {
      final mark = switch (event.logicalKey) {
        LogicalKeyboardKey.keyB => 'bold',
        LogicalKeyboardKey.keyI => 'italic',
        _ => null,
      };
      if (mark != null) {
        controller.toggleMark(mark);
        return KeyEventResult.handled;
      }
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
      onSend?.call();
    }
    return KeyEventResult.handled;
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

    return AdaptiveTextSelectionToolbar.buttonItems(
      anchors: editable.contextMenuAnchors,
      buttonItems: [
        for (final item in editable.contextMenuButtonItems)
          item.copyWith(onPressed: own(item)),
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
            key: const Key('composer'),
            controller: controller,
            focusNode: focusNode,
            scrollController: scrollController,
            autofocus: true,
            selectAllOnFocus: false,
            minLines: 2,
            maxLines: null,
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

    return ListenableBuilder(
      listenable: focusNode,
      builder: (context, child) => AnimatedContainer(
        duration: MediaQuery.disableAnimationsOf(context)
            ? Duration.zero
            : motionDuration,
        curve: motionCurve,
        decoration: BoxDecoration(
          color: c.raised,
          borderRadius: BorderRadius.circular(16),
          border: Border.all(
            color: focusNode.hasFocus ? c.accent : c.line,
            width: 1.5,
          ),
        ),
        child: child,
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ?header,
          Flexible(child: field),
          Padding(
            padding: const EdgeInsets.all(8),
            child: Row(
              children: [
                ...tools,
                const SizedBox(width: 8),
                Expanded(
                  child: Align(
                    alignment: AlignmentDirectional.centerEnd,
                    child: FilledButton(
                      key: const Key('send'),
                      style: FilledButton.styleFrom(
                        minimumSize: Size(64, target),
                        disabledBackgroundColor: c.docket,
                        disabledForegroundColor: c.muted,
                      ),
                      onPressed: onSend,
                      child: Text(sendLabel),
                    ),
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
