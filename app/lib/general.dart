/// General: write a request at once, in either language.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:math' as math;
import 'dart:ui';

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'catalog.dart';
import 'client.dart';
import 'composer.dart';
import 'draft.dart';
import 'files.dart';
import 'l10n/app_localizations.dart';
import 'paste.dart';
import 'picker.dart';
import 'ports.dart';
import 'theme.dart';
import 'welcome.dart';

/// Hands over a frozen request. A null reply means no host took it.
typedef SendHandler = Future<HostReply?> Function(Map<String, Object?> frozen);

/// Longest wait between a keystroke and its save.
const saveDelay = Duration(milliseconds: 400);

enum _Notice { preserved, updateNeeded, refused }

const _wideAt = 900.0;

/// Where the composer's text starts inside its box: the border and padding.
const _textInset = 17.5;

class GeneralScreen extends StatefulWidget {
  const GeneralScreen({
    super.key,
    required this.store,
    required this.settings,
    required this.onLanguage,
    this.host,
    this.onSend,
    this.ports = const Ports(),
  });
  final Ports ports;
  final DraftStore store;
  final Settings settings;

  /// Null returns to the device language.
  final ValueChanged<String?> onLanguage;
  final HostClient? host;
  final SendHandler? onSend;

  @override
  State<GeneralScreen> createState() => GeneralScreenState();
}

class GeneralScreenState extends State<GeneralScreen>
    with WidgetsBindingObserver {
  final composer = ComposerController();
  final _focus = FocusNode(debugLabel: 'composer');
  final _scroll = ScrollController();
  final _composerKey = GlobalKey();
  final _menu = MenuController();
  final _plus = MenuController();
  final _format = MenuController();
  final _portal = OverlayPortalController();
  final _transcript = TextEditingController();
  final _subscriptions = <StreamSubscription<Object?>>[];
  final _fileNodes = <String, FocusNode>{};
  Timer? _timer;

  final picker = Picker();
  CatalogSnapshot? _catalog;

  /// The caret's place on screen, for the suggestion list.
  Rect? _anchor;

  /// The draft version that Send is waiting to hand over once files are ready.
  int? _held;

  /// A long paste that could be folded, valid for one draft version.
  ({int start, int end, int version})? _offer;
  ({Ref file, int index})? _removedFile;
  ({Map<String, Object?> request, int index})? _removedRequest;
  final _selected = <String, String>{};
  CaptureState? _capture;
  bool _suggestionDismissed = false;

  /// Files on their way to the computer.
  final _copying = <String>{};

  /// The request whose less common actions are shown.
  String? _moreFor;
  bool _expanded = false;
  int _seenNews = 0;

  late DraftScope scope;
  late ComposerDraft _draft;
  List<Map<String, Object?>> _pending = [];
  int _seenVersion = 0;
  bool _opening = false;
  TextSelection _seenSelection = const TextSelection.collapsed(offset: -1);
  bool _dirty = false;
  bool _saveFailed = false;
  bool _sending = false;
  _Notice? _notice;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    final reply = widget.settings.replies['general'] as Map?;
    _open(DraftScope(replyId: reply?['id'] as String?));
    _pending = widget.store.outbox();
    composer
      ..clipboard = widget.ports.clipboard
      ..onPastedFiles = ingest
      ..onPasted = _offerFold
      ..addListener(_changed);
    _scroll.addListener(_scrolled);
    _focus.addListener(_focused);
    final ports = widget.ports;
    _subscriptions.addAll([
      ?widget.host?.updates.listen(receive),
      ?ports.catalog?.watch().listen((snapshot) {
        setState(() => _catalog = snapshot);
        _syncPicker();
      }),
      ?ports.transfer?.updates.listen(_transferred),
      ?ports.files?.drops.listen(ingest),
      ?ports.capture?.states.listen(_captured),
    ]);
  }

  void _open(DraftScope next) {
    scope = next;
    final loaded = widget.store.load(next);
    if (loaded.preserved != null) _notice = _Notice.preserved;
    final stored = loaded.draft;
    final sent = stored != null && widget.store.alreadySent(stored);
    _draft = stored == null || sent ? _newDraft() : stored;
    // Replaces the file a stopped process left behind.
    if (sent) _touch();
    _load(
      _draft.content,
      base: _draft.selectionBase,
      extent: _draft.selectionExtent,
    );
    if (_draft.scrollOffset > 0) _restoreScroll(_draft.scrollOffset);
  }

  /// Focusing the field scrolls to the caret a few frames after it opens, so
  /// the stored position is applied after that and cancels it.
  void _restoreScroll(double offset, [int frames = 2]) {
    final binding = WidgetsBinding.instance;
    binding.addPostFrameCallback((_) {
      if (!mounted) return;
      if (frames > 0) return _restoreScroll(offset, frames - 1);
      if (_scroll.hasClients) {
        _scroll.jumpTo(offset.clamp(0, _scroll.position.maxScrollExtent));
      }
    });
    binding.scheduleFrame();
  }

  /// Shows a stored or empty draft, which is not an edit.
  void _load(Content content, {int? base, int? extent}) {
    _opening = true;
    composer.load(content, base: base, extent: extent);
    _opening = false;
    _seenVersion = composer.version;
    _seenSelection = composer.selection;
    _seenNews = composer.news;
    // What belonged to the previous draft goes with it.
    _held = null;
    _offer = null;
    _removedFile = null;
    _suggestionDismissed = false;
    picker.close();
  }

  ComposerDraft _newDraft() => ComposerDraft(
    draftId: newId(),
    device: widget.settings.deviceId,
    workspace: scope.workspace,
    channelId: scope.channel,
    replyTo: scope.replyId == null
        ? null
        : {'kind': 'reply', 'id': scope.replyId},
  );

  /// The draft as it is on screen.
  ComposerDraft snapshot() {
    _draft
      ..content = composer.content
      ..selectionBase = composer.selection.baseOffset
      ..selectionExtent = composer.selection.extentOffset
      ..saveStatus = _saveFailed ? 'notSaved' : 'saved';
    if (_scroll.hasClients) _draft.scrollOffset = _scroll.offset;
    return _draft;
  }

  void _changed() {
    if (_opening) return;
    final edited = composer.version != _seenVersion;
    final news = composer.news != _seenNews;
    if (!edited && !news && composer.selection == _seenSelection) return;
    _seenSelection = composer.selection;
    _seenNews = composer.news;
    if (edited) {
      _seenVersion = composer.version;
      _stopRemovedCopies();
      _draft.revision = '${int.parse(_draft.revision) + 1}';
      // A changed request is not the one that was sent.
      _held = null;
      if (_offer?.version != composer.version) _offer = null;
      if (composer.text.isNotEmpty) _suggestionDismissed = true;
    }
    if (edited || news) setState(() {});
    _syncPicker();
    _touch();
  }

  void _scrolled() {
    if (picker.isOpen) _placePicker();
    _touch();
  }

  void _focused() {
    if (!_focus.hasFocus && picker.isOpen) _closePicker();
  }

  void _touch() {
    _dirty = true;
    // Not restarted by later keys, so steady typing still saves.
    _timer ??= Timer(saveDelay, flush);
  }

  /// Writes the draft now if it changed.
  void flush() {
    final saved = _save();
    if (saved != null && saved == _saveFailed && mounted) {
      setState(() => _saveFailed = !saved);
    }
  }

  /// Null when there was nothing to write.
  bool? _save() {
    _timer?.cancel();
    _timer = null;
    if (!_dirty) return null;
    final draft = snapshot()..saveStatus = 'saved';
    final saved = widget.store.save(scope, draft);
    _dirty = !saved;
    return saved;
  }

  /// Switches to the draft that answers [id], or back to the channel's own.
  /// Stays here when the current draft cannot be saved: the screen would hold
  /// its only copy.
  void setReplyTarget(String? id, [String excerpt = '']) {
    flush();
    if (_dirty) return;
    final replies = widget.settings.replies;
    if (id == null) {
      replies.remove(scope.channel);
    } else {
      replies[scope.channel] = {'id': id, 'excerpt': excerpt};
    }
    widget.store.saveSettings(widget.settings);
    setState(() => _open(DraftScope(replyId: id)));
  }

  /// Takes a host update. It never touches what is being written.
  void receive(HostReply reply) {
    final notice = switch (reply) {
      UpdateNeededReply() ||
      RefusedReply(code: 'upgrade_required') => _Notice.updateNeeded,
      RefusedReply() => _Notice.refused,
      OverviewReply() => null,
    };
    if (notice != null && mounted) setState(() => _notice = notice);
  }

  /// Nothing written and nothing attached.
  bool get _blank =>
      composer.content.isEmpty &&
      composer.text.isEmpty &&
      composer.files.isEmpty;

  bool get _canSend =>
      !_sending &&
      // Already waiting: the next step is in the notice above.
      _held != composer.version &&
      !composer.content.isEmpty &&
      !_blocked;

  bool get _blocked =>
      [...composer.refs, ...composer.files].any((ref) => ref.unavailable);

  /// Attached items that the computer does not have yet.
  List<Ref> get _waiting => [
    for (final ref in [...composer.files, ...composer.refs])
      if (ref.handle != null && !ref.ready) ref,
  ];

  Future<void> send() async {
    if (!_canSend) return;
    _closePicker();
    _focus.requestFocus();
    final waiting = _waiting;
    if (waiting.isNotEmpty) {
      // Nothing is sent with a file missing. Send is the permission to copy
      // them, and the request goes once they are all there.
      setState(() => _held = composer.version);
      for (final ref in waiting) {
        if (ref.state == 'attached') _start(ref);
      }
      return;
    }
    final content = composer.content;
    final local = {
      'parts': content.parts(),
      if (content.files.isNotEmpty)
        'files': [for (final file in content.files) file.toPart()],
    };
    final frozen = snapshot().freeze(
      commandId: newId(),
      // No host has granted any authority yet.
      authorityGeneration: '0',
      clientMessageId: newId(),
    );
    final sentVersion = composer.version;
    final sentScope = scope.key;
    _touch();
    flush();
    setState(() => _sending = true);
    final reply = await widget.onSend?.call(frozen);
    if (!mounted) return;
    setState(() => _sending = false);
    if (reply case RefusedReply() || UpdateNeededReply()) {
      receive(reply!);
      return;
    }
    if (!widget.store.addToOutbox({...frozen, 'local': local})) {
      // The draft is the only copy left, so it stays.
      setState(() => _saveFailed = true);
      return;
    }
    setState(() {
      _pending = widget.store.outbox();
      if (composer.version == sentVersion && scope.key == sentScope) {
        _draft = _newDraft();
        _load(const Content());
        _touch();
      }
    });
    flush();
  }

  // Pickers.

  String get _language => Localizations.localeOf(context).languageCode;

  void _syncPicker() {
    final typed = composer.typedTrigger;
    composer.typedTrigger = null;
    if (typed != null &&
        composer.selection.isCollapsed &&
        composer.selection.end == typed + 1 &&
        opensPicker(composer.content, typed)) {
      picker.open(typed, composer.text[typed]);
    }
    if (!picker.isOpen) {
      if (_portal.isShowing) _closePicker();
      return;
    }
    final query = picker.query(composer.text, composer.selection);
    // Without an index or a file there is nothing to suggest.
    if (query == null ||
        (widget.ports.catalog == null && composer.files.isEmpty)) {
      return _closePicker();
    }
    picker.show(
      picker.results(
        query,
        _catalog ?? const CatalogSnapshot(),
        composer.files,
        _language,
      ),
    );
    if (picker.items.isEmpty && query.contains(' ') && _catalog != null) {
      return _closePicker();
    }
    setState(() {});
    WidgetsBinding.instance.addPostFrameCallback((_) => _placePicker());
    WidgetsBinding.instance.scheduleFrame();
  }

  void _closePicker() {
    picker.close();
    if (_portal.isShowing) _portal.hide();
    _anchor = null;
  }

  static RenderEditable? _editableIn(RenderObject? from) {
    if (from is RenderEditable) return from;
    RenderEditable? found;
    from?.visitChildren((child) => found ??= _editableIn(child));
    return found;
  }

  void _placePicker() {
    if (!mounted || !picker.isOpen) return;
    final editable = _editableIn(
      _composerKey.currentContext?.findRenderObject(),
    );
    if (editable == null || picker.start! > composer.text.length) return;
    final caret = editable.getLocalRectForCaret(
      TextPosition(offset: picker.start!),
    );
    final anchor = editable.localToGlobal(caret.topLeft) & caret.size;
    if (!_portal.isShowing) _portal.show();
    if (anchor != _anchor) setState(() => _anchor = anchor);
  }

  KeyEventResult _pickerKey(KeyEvent event) {
    // A menu opened from the toolbar leaves focus here, so Escape arrives here.
    if (event.logicalKey == LogicalKeyboardKey.escape) {
      for (final menu in [_plus, _format, _menu]) {
        if (!menu.isOpen) continue;
        if (event is KeyDownEvent) menu.close();
        return KeyEventResult.handled;
      }
      if (_expanded && !picker.isOpen) {
        if (event is KeyDownEvent) _toggleExpanded();
        return KeyEventResult.handled;
      }
    }
    if (!picker.isOpen || event is KeyUpEvent) return KeyEventResult.ignored;
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.arrowDown ||
        key == LogicalKeyboardKey.arrowUp) {
      setState(() => picker.move(key == LogicalKeyboardKey.arrowDown ? 1 : -1));
    } else if (key == LogicalKeyboardKey.escape) {
      setState(_closePicker);
    } else if (key == LogicalKeyboardKey.tab) {
      setState(_closePicker);
      return KeyEventResult.ignored;
    } else if ((key == LogicalKeyboardKey.enter ||
            key == LogicalKeyboardKey.numpadEnter) &&
        picker.highlighted != null) {
      // Accepting never sends, and a held key does nothing more.
      if (event is KeyDownEvent) _choose(picker.highlighted!);
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  void _choose(CatalogItem item) {
    final start = picker.start!;
    final end = composer.selection.end;
    if (item.command == 'skills' || item.children.isNotEmpty) {
      picker.within = item.command == 'skills' ? 'skill' : item.id;
      if (end > start + 1) {
        composer.replaceRange(start + 1, end, const Content());
      }
      _syncPicker();
      return;
    }
    setState(_closePicker);
    _insert(item, start, end);
    _focus.requestFocus();
  }

  /// The one way a choice enters the request, typed or touched.
  void _insert(CatalogItem item, int start, int end) {
    if (item.target == 'file') {
      composer.placeFile(item.id, start, end);
      return;
    }
    var label = item.name(_language);
    for (final action in actions) {
      if (action.children.any((c) => c.key == item.key)) {
        label = '${action.name(_language)} $label';
      }
    }
    composer.replaceRange(
      start,
      end,
      Content(placeholder, const [], [
        Ref.reference(item.target, item.id, item.version, label),
      ]),
    );
  }

  List<MenuAction> _menuCommands(VoidCallback close) {
    final t = AppLocalizations.of(context);
    final capture = widget.ports.capture;
    MenuAction command(
      String id,
      IconData icon,
      String label,
      VoidCallback? run, [
      String? detail,
    ]) => MenuAction(
      id,
      icon,
      label,
      run == null
          ? null
          : () {
              close();
              run();
            },
      detail: detail,
    );

    final files = widget.ports.files;
    return [
      command(
        'files',
        Icons.attach_file,
        t.chooseFiles,
        files == null ? null : browse,
        files == null ? t.attachUnavailable : null,
      ),
      if (capture != null) ...[
        command(
          'dictate',
          Icons.mic_none,
          t.dictate,
          () => capture.start(CaptureKind.dictation),
        ),
        command(
          'voice',
          Icons.graphic_eq,
          t.liveVoice,
          () => capture.start(CaptureKind.voice),
        ),
        command(
          'screen',
          Icons.screenshot_monitor_outlined,
          t.screenCapture,
          () => capture.start(CaptureKind.screen),
        ),
      ],
    ];
  }

  Widget _choiceMenu(VoidCallback close) => ChoiceMenu(
    snapshot: _catalog ?? const CatalogSnapshot(),
    files: composer.files,
    language: _language,
    commands: _menuCommands(close),
    onChoose: (item) {
      close();
      final at = composer.selection.isValid
          ? composer.selection
          : TextSelection.collapsed(offset: composer.text.length);
      _insert(item, at.start, at.end);
      _focus.requestFocus();
    },
  );

  Future<void> _openSheet() async {
    final c = SandyColors.of(context);
    await showModalBottomSheet<void>(
      context: context,
      isScrollControlled: true,
      useSafeArea: true,
      constraints: BoxConstraints(
        maxHeight: MediaQuery.sizeOf(context).height * .8,
      ),
      backgroundColor: c.raised,
      showDragHandle: true,
      sheetAnimationStyle: MediaQuery.disableAnimationsOf(context)
          ? AnimationStyle.noAnimation
          : null,
      builder: (sheet) => Padding(
        padding: EdgeInsets.only(bottom: MediaQuery.viewInsetsOf(sheet).bottom),
        child: _choiceMenu(() => Navigator.of(sheet).pop()),
      ),
    );
    // The caret was never moved, so typing continues where it was.
    if (mounted) _focus.requestFocus();
  }

  // Files.

  Ref _ref(IncomingFile file) => Ref(
    kind: 'attachment',
    id: newId(),
    version: '1',
    label: file.name,
    size: file.size,
    handle: file.handle,
  );

  /// The one way files arrive, from a picker, a drop, a paste or a capture.
  void ingest(List<IncomingFile> files) {
    final seen = <String>{};
    composer.addFiles([
      for (final file in files)
        if (seen.add(file.handle)) _ref(file),
    ]);
  }

  Future<void> browse() async {
    final files = await widget.ports.files?.browse();
    if (files != null && mounted) ingest(files);
    if (mounted) _focus.requestFocus();
  }

  void _start(Ref ref) {
    _copying.add(ref.id);
    widget.ports.transfer?.start(
      ref.id,
      IncomingFile(ref.label, ref.size ?? 0, ref.handle!),
    );
  }

  void _stopCopy(String id) {
    _copying.remove(id);
    widget.ports.transfer?.cancel(id);
    // Undo history too: a file that comes back still has to be copied.
    composer.updateItem(
      id,
      (ref) => ref.state == 'transferring' ? ref.moved('attached') : ref,
    );
  }

  /// A file that left the request stops copying, however it was removed.
  void _stopRemovedCopies() {
    final here = {
      for (final ref in [...composer.files, ...composer.refs]) ref.id,
    };
    _copying.difference(here).forEach(_stopCopy);
  }

  void _transferred(TransferUpdate update) {
    if (update.state != 'transferring') _copying.remove(update.itemId);
    composer.updateItem(
      update.itemId,
      (ref) => ref.moved(
        update.state,
        progress: update.progress,
        digest: update.digest,
        detail: update.detail,
      ),
    );
    if (_held == composer.version && _waiting.isEmpty) {
      setState(() => _held = null);
      send();
    }
  }

  void _removeFile(String id) {
    final file = [
      ...composer.files,
      ...composer.refs,
    ].where((f) => f.id == id).firstOrNull;
    if (file == null) return;
    final index = composer.files.indexOf(file);
    composer.removeFile(id);
    setState(() => _removedFile = (file: file, index: index));
  }

  void _restoreFile() {
    final removed = _removedFile;
    if (removed == null) return;
    _removedFile = null;
    // A copy that was cancelled starts over.
    final file = removed.file.state == 'transferring'
        ? removed.file.moved('attached')
        : removed.file;
    composer.addFiles([file]);
    // One that stood in the sentence comes back beside it.
    if (removed.index >= 0) composer.moveFile(file.id, removed.index);
  }

  Future<void> _replaceFile(String id) async {
    final picked = await widget.ports.files?.browse();
    if (picked == null || picked.isEmpty || !mounted) return;
    composer.replaceFile(id, _ref(picked.first));
  }

  void _moveFile(String id, int to) {
    composer.moveFile(id, to);
    // Focus follows the row it was on.
    WidgetsBinding.instance.addPostFrameCallback(
      (_) => _fileNodes[id]?.requestFocus(),
    );
    WidgetsBinding.instance.scheduleFrame();
  }

  // Paste, capture, suggestion.

  void _offerFold(int start, int end) {
    if (!isLongPaste(composer.text.substring(start, end))) return;
    setState(
      () => _offer = (start: start, end: end, version: composer.version),
    );
  }

  void _captured(CaptureState state) {
    if (state.files.isNotEmpty) ingest(state.files);
    _transcript.text = state.transcript;
    setState(() {
      _capture =
          state.phase == CapturePhase.idle ||
              (state.phase == CapturePhase.finished && state.transcript.isEmpty)
          ? null
          : state;
    });
  }

  String? get _suggestion =>
      widget.settings.suggestions &&
          !_suggestionDismissed &&
          composer.text.isEmpty &&
          composer.files.isEmpty
      ? widget.ports.suggester?.suggest(_language)
      : null;

  void _takeSuggestion() {
    final suggestion = _suggestion;
    if (suggestion == null) return;
    composer.insertText(suggestion);
    _focus.requestFocus();
  }

  // Formatting.

  Future<void> _editLink() async {
    final at = composer.selection.isValid
        ? composer.selection
        : TextSelection.collapsed(offset: composer.text.length);
    final url = await showDialog<String>(
      context: context,
      builder: (context) => const _LinkDialog(),
    );
    if (!mounted) return;
    if (url != null) composer.setLink(at.start, at.end, url);
    _focus.requestFocus();
  }

  void _toggleExpanded() {
    setState(() => _expanded = !_expanded);
    _focus.requestFocus();
  }

  // Requests saved here.

  /// The text of a saved request, with its labels.
  static String _textOf(Map<String, Object?> request) => [
    for (final part
        in (request['local'] as Map?)?['parts'] as List? ??
            request['parts'] as List? ??
            const [])
      if (part case {'kind': 'text', 'text': final String run})
        run
      else if (part case {'kind': 'paste', 'parts': final List<Object?> fold})
        Content.fromParts(fold).text
      else if (part case {'name': final String name})
        name
      else if (part case {'label': final String label})
        label,
  ].join();

  bool _removeRequest(int index) {
    final request = _pending[index];
    if (!widget.store.removeFromOutbox(index)) {
      setState(() => _saveFailed = true);
      return false;
    }
    setState(() {
      _pending = widget.store.outbox();
      _removedRequest = (request: request, index: index);
    });
    return true;
  }

  void _restoreRequest() {
    final removed = _removedRequest;
    if (removed == null ||
        !widget.store.returnToOutbox(removed.request, removed.index)) {
      return;
    }
    setState(() {
      _pending = widget.store.outbox();
      _removedRequest = null;
    });
  }

  /// Puts a saved request back into the editor, after what is already there.
  /// It leaves the list only once the draft holding it is saved.
  void _editRequest(int index) {
    final request = _pending[index];
    final local = request['local'] as Map?;
    final Content content;
    try {
      content = Content.fromParts(
        (local?['parts'] ?? request['parts'])! as List,
        local?['files'] as List?,
      );
    } catch (_) {
      return;
    }
    final gap = composer.text.isEmpty ? '' : '\n';
    final at = composer.text.length;
    composer.replaceRange(
      at,
      at,
      Content('$gap${content.text}', [
        for (final m in content.marks)
          m.at(m.start + gap.length, m.end + gap.length),
      ], content.refs),
    );
    composer.addFiles(content.files);
    _touch();
    flush();
    if (!_dirty) {
      _removeRequest(index);
      setState(() => _removedRequest = null);
    }
    _focus.requestFocus();
  }

  void _quote(Map<String, Object?> request) {
    final selected = _selected['${request['clientMessageId']}'] ?? '';
    final quoted = (selected.isEmpty ? _textOf(request) : selected)
        .replaceAll(placeholder, '')
        .trim();
    if (quoted.isEmpty) return;
    final gap = composer.text.isEmpty || composer.text.endsWith('\n')
        ? ''
        : '\n';
    final at = composer.text.length;
    composer.replaceRange(
      at,
      at,
      Content('$gap$quoted\n', [
        Mark('quote', gap.length, gap.length + quoted.length),
      ]),
    );
    _focus.requestFocus();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state != AppLifecycleState.resumed) flush();
  }

  @override
  Future<AppExitResponse> didRequestAppExit() async {
    flush();
    return AppExitResponse.exit;
  }

  @override
  void deactivate() {
    // Leaving the tree: nothing may be rebuilt from here.
    _save();
    super.deactivate();
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _timer?.cancel();
    for (final subscription in _subscriptions) {
      subscription.cancel();
    }
    for (final node in _fileNodes.values) {
      node.dispose();
    }
    _transcript.dispose();
    composer.dispose();
    _focus.dispose();
    _scroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final theme = Theme.of(context);
    composer
      ..unavailableLabel = t.unavailableItem
      ..refBuilder = (ref, selected) => RefChip(
        ref,
        label: ref.unavailable ? t.unavailableItem : ref.label,
        icon: ref.kind == 'paste'
            ? Icons.notes
            : ref.kind == 'reference'
            ? targetIcon(ref.target)
            : Icons.description_outlined,
        selected: selected,
      );

    return Scaffold(
      body: SafeArea(
        child: LayoutBuilder(
          builder: (context, constraints) {
            final wide = constraints.maxWidth >= _wideAt;
            final main =
                _pending.isEmpty && _removedRequest == null && !_expanded
                ? LayoutBuilder(builder: _welcome)
                : Padding(
                    padding: EdgeInsets.fromLTRB(
                      wide ? 32 : 12,
                      0,
                      wide ? 32 : 12,
                      wide ? 24 : 12,
                    ),
                    child: Align(
                      alignment: const Alignment(-.5, 0),
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(maxWidth: 720),
                        child: LayoutBuilder(builder: _conversation),
                      ),
                    ),
                  );
            if (wide) {
              return Row(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  _rail(context),
                  Expanded(child: main),
                ],
              );
            }
            return Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                // Capped so large text cannot push the editor off screen.
                MediaQuery.withClampedTextScaling(
                  maxScaleFactor: 1.4,
                  child: Container(
                    padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
                    decoration: BoxDecoration(
                      border: Border(bottom: BorderSide(color: c.line)),
                    ),
                    child: Row(
                      children: [
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Semantics(
                                header: true,
                                child: Text(
                                  t.general,
                                  style: theme.textTheme.titleMedium,
                                ),
                              ),
                              // Gives its room to the editor under a keyboard.
                              if (constraints.maxHeight > 500)
                                Text(
                                  t.hostNotConnected,
                                  style: theme.textTheme.bodySmall!.copyWith(
                                    color: c.muted,
                                  ),
                                ),
                            ],
                          ),
                        ),
                        _languageMenu(context),
                      ],
                    ),
                  ),
                ),
                Expanded(child: main),
              ],
            );
          },
        ),
      ),
    );
  }

  Widget _rail(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    return Container(
      width: 240,
      decoration: BoxDecoration(
        color: c.surface,
        border: BorderDirectional(end: BorderSide(color: c.line)),
      ),
      padding: const EdgeInsets.all(12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 8, 12, 16),
            child: Text(t.appName, style: text.titleMedium),
          ),
          Semantics(
            selected: true,
            header: true,
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
              decoration: BoxDecoration(
                color: c.docket,
                borderRadius: BorderRadius.circular(10),
              ),
              child: Row(
                children: [
                  Icon(Icons.chat_bubble_outline, size: 20, color: c.ink2),
                  const SizedBox(width: 10),
                  Expanded(child: Text(t.general, style: text.labelLarge)),
                ],
              ),
            ),
          ),
          const Spacer(),
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: _languageMenu(context, labelled: true),
          ),
          Padding(
            padding: const EdgeInsets.all(12),
            child: Text(
              t.hostNotConnected,
              style: text.bodySmall!.copyWith(color: c.muted),
            ),
          ),
        ],
      ),
    );
  }

  Widget _conversation(BuildContext context, BoxConstraints constraints) {
    final notice = _noticeView(context);

    final scale = MediaQuery.textScalerOf(context);
    final composerBox = _composerBox(context, constraints);
    final extras = _extras(context);
    Widget scrolling(List<Widget> slivers, {bool shrink = false}) =>
        CustomScrollView(
          key: const Key('extras'),
          shrinkWrap: shrink,
          slivers: slivers,
        );
    Widget box(Widget child) => SliverToBoxAdapter(child: child);

    if (_expanded) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ?notice,
          const SizedBox(height: 12),
          if (extras.isNotEmpty)
            ConstrainedBox(
              constraints: BoxConstraints(
                maxHeight: constraints.maxHeight * .3,
              ),
              child: scrolling(extras, shrink: true),
            ),
          Expanded(child: composerBox),
        ],
      );
    }

    final history = [
      ?notice,
      if (_removedRequest != null) _removedLine(context),
    ];
    if (constraints.maxHeight < scale.scale(320)) {
      // Too short to dock: everything scrolls, starting at the editor.
      return CustomScrollView(
        reverse: true,
        slivers: [
          box(composerBox),
          const SliverToBoxAdapter(child: SizedBox(height: 12)),
          ...extras.reversed,
          for (var i = _pending.length - 1; i >= 0; i--)
            box(_pendingView(context, i)),
          for (final line in history) box(line),
        ],
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Expanded(
          child: ListView(
            // Reversed: the first child sits nearest the composer.
            reverse: true,
            padding: const EdgeInsets.symmetric(vertical: 12),
            children: [
              ...history,
              for (var i = _pending.length - 1; i >= 0; i--)
                _pendingView(context, i),
            ],
          ),
        ),
        if (extras.isNotEmpty || _suggestion != null)
          ConstrainedBox(
            constraints: BoxConstraints(maxHeight: constraints.maxHeight * .4),
            child: scrolling([
              ...extras,
              if (_suggestion case final suggestion?)
                box(_suggestionView(context, suggestion)),
            ], shrink: true),
          ),
        composerBox,
      ],
    );
  }

  /// What stands beside the editor: a held Send, a long paste, capture and the
  /// attached files. Each is a sliver.
  List<Widget> _extras(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final files = composer.files;
    final transfer = widget.ports.transfer;
    final computer = transfer?.computer ?? '';
    final muted = text.bodySmall!.copyWith(color: c.muted);

    Widget line(Widget label, List<Widget> actions, {Key? key}) => Padding(
      key: key,
      padding: const EdgeInsetsDirectional.fromSTEB(_textInset, 4, 4, 4),
      child: Wrap(
        alignment: WrapAlignment.spaceBetween,
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 8,
        children: [
          label,
          Wrap(children: actions),
        ],
      ),
    );
    Widget action(String key, String label, VoidCallback run) =>
        TextButton(key: Key(key), onPressed: run, child: Text(label));

    final offer = _offer;
    final removed = _removedFile;
    final folded = [
      for (final ref in composer.refs)
        if (ref.fold != null) ref,
    ];
    final widgets = <Widget>[
      if (_held != null) _heldView(context),
      if (offer != null)
        line(
          Text(
            t.longPaste(
              formatSize(
                utf8
                    .encode(composer.text.substring(offer.start, offer.end))
                    .length,
                _language,
              ),
              _firstLine(composer.text.substring(offer.start, offer.end)),
            ),
            style: text.bodyMedium,
          ),
          [
            action('fold', t.attachAsText, () {
              composer.fold(offer.start, offer.end);
              _focus.requestFocus();
            }),
            action(
              'keep-text',
              t.keepAsText,
              () => setState(() => _offer = null),
            ),
          ],
          key: const Key('long-paste'),
        ),
      for (final ref in folded)
        line(
          Text(
            '${ref.label}, ${formatSize(ref.size ?? 0, _language)}',
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: text.bodyMedium,
          ),
          [
            action('unfold-${ref.id}', t.showAsText, () {
              composer.unfold(ref.id);
              _focus.requestFocus();
            }),
          ],
        ),
      if (_capture != null) _captureView(context),
      if (files.isNotEmpty)
        Padding(
          padding: const EdgeInsetsDirectional.fromSTEB(_textInset, 8, 4, 4),
          child: Text(
            [
              t.fileCount(files.length),
              if (transfer != null) t.filesGoTo(computer),
            ].join('. '),
            style: muted,
          ),
        ),
    ];

    return [
      for (final widget in widgets) SliverToBoxAdapter(child: widget),
      if (files.isNotEmpty)
        SliverReorderableList(
          itemCount: files.length,
          onReorderItem: (from, to) => _moveFile(files[from].id, to),
          itemBuilder: (context, i) {
            final file = files[i];
            return FileRow(
              key: ValueKey(file.id),
              file: file,
              index: i,
              count: files.length,
              computer: computer,
              focusNode: _fileNodes[file.id] ??= FocusNode(
                debugLabel: 'file ${file.id}',
              ),
              onMove: (to) => _moveFile(file.id, to),
              onRemove: () => _removeFile(file.id),
              onRetry: () => _start(file),
              onReplace: widget.ports.files == null
                  ? null
                  : () => _replaceFile(file.id),
            );
          },
        ),
      if (removed != null)
        SliverToBoxAdapter(
          child: line(Text(t.removedFile(removed.file.label), style: muted), [
            action('undo-remove', t.undo, _restoreFile),
          ]),
        ),
    ];
  }

  static String _firstLine(String text) => text
      .split('\n')
      .map((l) => l.replaceAll(placeholder, '').trim())
      .firstWhere((l) => l.isNotEmpty, orElse: () => '')
      .characters
      .take(60)
      .toString();

  Widget _heldView(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final waiting = _waiting;
    final failed = waiting.where((r) => r.state == 'failed').toList();
    final working = [
      for (final r in waiting)
        if (r.state != 'failed') r.label,
    ];
    final style = text.bodyMedium!.copyWith(color: c.attention);
    final button = TextButton.styleFrom(
      foregroundColor: c.attention,
      padding: const EdgeInsets.symmetric(horizontal: 8),
    );
    // A phone has room for one item's buttons; the rows carry the rest.
    final shown = MediaQuery.sizeOf(context).width < _wideAt ? 1 : 2;

    return Semantics(
      key: const Key('held'),
      container: true,
      liveRegion: true,
      child: Container(
        margin: const EdgeInsets.only(top: 8),
        padding: const EdgeInsetsDirectional.fromSTEB(12, 8, 8, 4),
        decoration: BoxDecoration(
          color: c.attentionGround,
          borderRadius: BorderRadius.circular(10),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              t.heldTitle,
              style: style.copyWith(fontWeight: FontWeight.w600),
            ),
            if (working.isNotEmpty)
              Text(t.heldWaiting(working.join(', ')), style: style),
            for (final ref in failed.take(shown))
              Wrap(
                crossAxisAlignment: WrapCrossAlignment.center,
                spacing: 4,
                children: [
                  Text(
                    t.heldFailed(ref.label, failureReason(t, ref.detail)),
                    style: style,
                  ),
                  if (canRetry(ref))
                    TextButton(
                      key: Key('held-retry-${ref.id}'),
                      style: button,
                      onPressed: () => _start(ref),
                      child: Text(t.retry),
                    ),
                  if (widget.ports.files != null)
                    TextButton(
                      key: Key('held-replace-${ref.id}'),
                      style: button,
                      onPressed: () => _replaceFile(ref.id),
                      child: Text(t.replace),
                    ),
                  TextButton(
                    key: Key('held-remove-${ref.id}'),
                    style: button,
                    onPressed: () => _removeFile(ref.id),
                    child: Text(t.remove),
                  ),
                ],
              ),
            if (failed.length > shown)
              Text(t.heldMore(failed.length - shown), style: style),
            Wrap(
              crossAxisAlignment: WrapCrossAlignment.center,
              spacing: 8,
              children: [
                Text(
                  failed.isEmpty
                      ? t.heldHint
                      : failed.every(canRetry)
                      ? t.heldPressRetry
                      : t.heldPressReplace,
                  style: text.bodySmall,
                ),
                TextButton(
                  key: const Key('held-cancel'),
                  style: button,
                  onPressed: () {
                    for (final ref in _waiting) {
                      if (ref.state == 'transferring') _stopCopy(ref.id);
                    }
                    setState(() => _held = null);
                    _focus.requestFocus();
                  },
                  child: Text(t.cancel),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }

  Widget _captureView(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final state = _capture!;
    final capture = widget.ports.capture!;
    final kind = switch (state.kind) {
      CaptureKind.dictation => t.dictate,
      CaptureKind.voice => t.liveVoice,
      CaptureKind.screen => t.screenCapture,
    };
    Widget action(String key, String label, VoidCallback run) =>
        TextButton(key: Key(key), onPressed: run, child: Text(label));
    void dismiss() {
      setState(() => _capture = null);
      _focus.requestFocus();
    }

    final (String status, List<Widget> actions) = switch (state.phase) {
      CapturePhase.recording => (
        '$kind: ${t.recording}',
        [
          action('capture-pause', t.pause, capture.pause),
          action('capture-finish', t.finish, capture.finish),
          action('capture-cancel', t.cancel, capture.cancel),
        ],
      ),
      CapturePhase.paused => (
        '$kind: ${t.paused}',
        [
          action('capture-resume', t.resume, capture.resume),
          action('capture-finish', t.finish, capture.finish),
          action('capture-cancel', t.cancel, capture.cancel),
        ],
      ),
      CapturePhase.cancelled => (
        t.captureCancelled,
        [action('capture-dismiss', t.dismiss, dismiss)],
      ),
      CapturePhase.denied => (
        state.kind == CaptureKind.screen ? t.screenDenied : t.microphoneDenied,
        [action('capture-dismiss', t.dismiss, dismiss)],
      ),
      CapturePhase.finished => (
        t.transcript,
        [
          action('capture-insert', t.insert, () {
            composer.insertText(_transcript.text);
            dismiss();
          }),
          action('capture-discard', t.discard, dismiss),
        ],
      ),
      CapturePhase.idle => ('', const <Widget>[]),
    };

    return Padding(
      key: const Key('capture'),
      padding: const EdgeInsetsDirectional.fromSTEB(_textInset, 8, 4, 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(
            liveRegion: true,
            child: Text(
              status,
              style: text.bodyMedium!.copyWith(color: c.ink2),
            ),
          ),
          if (state.phase == CapturePhase.finished)
            TextField(
              key: const Key('transcript'),
              controller: _transcript,
              maxLines: null,
              style: text.bodyLarge,
            ),
          Wrap(spacing: 4, children: actions),
        ],
      ),
    );
  }

  Widget _suggestionView(BuildContext context, String suggestion) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final platform = Theme.of(context).platform;
    return Padding(
      key: const Key('suggestion'),
      padding: const EdgeInsetsDirectional.fromSTEB(0, 4, 0, 4),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: const EdgeInsetsDirectional.only(start: _textInset),
            child: Text(
              [
                t.suggestion,
                if (isDesktop(platform))
                  t.suggestionKey(
                    platform == TargetPlatform.macOS ? 'Cmd+J' : 'Ctrl+J',
                  ),
              ].join('. '),
              style: text.bodySmall!.copyWith(color: c.muted),
            ),
          ),
          TextButton(
            key: const Key('take-suggestion'),
            onPressed: _takeSuggestion,
            style: TextButton.styleFrom(
              foregroundColor: c.ink2,
              alignment: AlignmentDirectional.centerStart,
              padding: const EdgeInsetsDirectional.fromSTEB(
                _textInset,
                8,
                8,
                8,
              ),
              visualDensity: VisualDensity.standard,
            ),
            child: Text(suggestion),
          ),
        ],
      ),
    );
  }

  Widget _suggestionList(BuildContext context) {
    final anchor = _anchor;
    final overlay = Overlay.of(context).context.findRenderObject();
    if (anchor == null || overlay is! RenderBox || !picker.isOpen) {
      return const SizedBox.shrink();
    }
    final media = MediaQuery.of(context);
    final caret = overlay.globalToLocal(anchor.topLeft) & anchor.size;
    final bottom = overlay.size.height - media.viewInsets.bottom;
    final below = bottom - caret.bottom - 12;
    final above = caret.top - media.padding.top - 12;
    final down = below >= 240 || below >= above;
    final width = math.min(340.0, overlay.size.width - 16);
    return Positioned(
      left: math.max(
        8,
        math.min(caret.left - 16, overlay.size.width - width - 8),
      ),
      top: down ? caret.bottom + 4 : null,
      bottom: down ? null : overlay.size.height - caret.top + 4,
      width: width,
      child: TextFieldTapRegion(
        child: ConstrainedBox(
          constraints: BoxConstraints(
            maxHeight: math.max(96, math.min(320, down ? below : above)),
          ),
          child: SuggestionPanel(
            picker: picker,
            loading: _catalog == null && widget.ports.catalog != null,
            language: _language,
            onChoose: _choose,
          ),
        ),
      ),
    );
  }

  /// Nothing asked yet. The question and the editor come first, and everything
  /// scrolls together when large text or a keyboard leaves little room.
  Widget _welcome(BuildContext context, BoxConstraints constraints) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final wide = constraints.maxWidth >= 640;
    final inset = wide
        ? math.max(40.0, (constraints.maxWidth - 720) * .3)
        : 16.0;
    final width = math.min(720.0, constraints.maxWidth - inset * 2);
    final notice = _noticeView(context);
    final beside = [
      ..._extras(context),
      if (_suggestion case final suggestion?)
        SliverToBoxAdapter(child: _suggestionView(context, suggestion)),
    ];
    return CustomScrollView(
      slivers: [
        SliverToBoxAdapter(
          child: Align(
            alignment: Alignment.topLeft,
            child: Container(
              width: width + inset * 2,
              padding: EdgeInsets.fromLTRB(
                inset,
                (constraints.maxHeight * .11).clamp(16, 96),
                inset,
                0,
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  // Already large, so it need not double as well.
                  MediaQuery.withClampedTextScaling(
                    maxScaleFactor: 1.4,
                    child: Semantics(
                      header: true,
                      child: Text(
                        t.emptyPrompt,
                        style: wide ? text.displaySmall : text.headlineMedium,
                      ),
                    ),
                  ),
                  const SizedBox(height: 8),
                  Text(
                    t.emptyHelp,
                    style: (wide ? text.titleMedium! : text.bodyLarge!)
                        .copyWith(color: c.ink2, fontWeight: FontWeight.w400),
                  ),
                  ?notice,
                  SizedBox(height: wide ? 28 : 20),
                  _composerBox(
                    context,
                    constraints,
                    // What follows a long text stays in view.
                    share: beside.isEmpty ? .6 : .45,
                  ),
                ],
              ),
            ),
          ),
        ),
        for (final sliver in beside)
          SliverPadding(
            padding: EdgeInsets.only(
              left: inset,
              right: constraints.maxWidth - width - inset,
            ),
            sliver: sliver,
          ),
        SliverFillRemaining(
          hasScrollBody: false,
          child: Counter(
            inset: inset,
            // The composer lies across the edge unless something follows it.
            overlap: beside.isEmpty ? 40 : -16,
            writing: !_blank,
            onExample: (example) {
              composer.insertText(example);
              _focus.requestFocus();
            },
          ),
        ),
      ],
    );
  }

  /// The editor with its save warning. It keeps its place in the tree while its
  /// surroundings change.
  Widget _composerBox(
    BuildContext context,
    BoxConstraints constraints, {
    double share = .7,
  }) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final scale = MediaQuery.textScalerOf(context);
    return Column(
      key: _composerKey,
      mainAxisSize: _expanded ? MainAxisSize.max : MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // One tree in every mode, so growing keeps an active composition.
        Flexible(
          fit: _expanded ? FlexFit.tight : FlexFit.loose,
          child: ConstrainedBox(
            // Its own buttons must still fit when large text meets a keyboard.
            constraints: BoxConstraints(
              maxHeight: _expanded
                  ? double.infinity
                  : math.max(constraints.maxHeight * share, scale.scale(220)),
            ),
            child: OverlayPortal(
              controller: _portal,
              overlayChildBuilder: _suggestionList,
              child: _composerView(context),
            ),
          ),
        ),
        if (_saveFailed)
          Container(
            margin: const EdgeInsets.only(top: 4),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
            decoration: BoxDecoration(
              color: c.attentionGround,
              borderRadius: BorderRadius.circular(10),
            ),
            child: Semantics(
              liveRegion: true,
              child: Text(
                t.notSaved,
                style: Theme.of(context).textTheme.bodySmall!
                    .copyWith(color: c.attention),
              ),
            ),
          ),
      ],
    );
  }

  /// A composer control: with its word on a wide layout, named for reading and
  /// on long press on a phone.
  Widget _tool(
    BuildContext context,
    String key,
    IconData icon,
    String word,
    VoidCallback onPressed, {
    String? tooltip,
    bool alwaysNamed = false,
  }) {
    // Large text needs the room of the word for Send.
    final named =
        alwaysNamed && MediaQuery.textScalerOf(context).scale(1) < 1.4;
    if (MediaQuery.sizeOf(context).width < _wideAt && !named) {
      return IconButton(
        key: Key(key),
        tooltip: tooltip ?? word,
        icon: Icon(icon),
        onPressed: onPressed,
      );
    }
    return TextButton.icon(
      key: Key(key),
      style: TextButton.styleFrom(
        foregroundColor: SandyColors.of(context).ink2,
        minimumSize: Size(40, isDesktop(Theme.of(context).platform) ? 40 : 48),
        padding: const EdgeInsets.symmetric(horizontal: 8),
        visualDensity: VisualDensity.standard,
        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
      ),
      icon: Icon(icon, size: 20),
      label: Text(word),
      onPressed: onPressed,
    );
  }

  Widget _composerView(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final reply = widget.settings.replies[scope.channel] as Map?;
    final blocked = _blocked;
    final quiet = text.bodySmall!.copyWith(color: c.ink2);
    final desktop = isDesktop(Theme.of(context).platform);
    final capture = widget.ports.capture;
    final idle = composer.content.isEmpty && composer.text.isEmpty;
    final long =
        composer.text.contains('\n') || composer.text.length > 80 || _expanded;

    return Composer(
      controller: composer,
      focusNode: _focus,
      scrollController: _scroll,
      label: t.composerLabel,
      hint: t.composerHint,
      sendLabel: t.send,
      onSend: _canSend ? send : null,
      enterAddsLine: widget.settings.enterAddsLine,
      expanded: _expanded,
      intercept: _pickerKey,
      onLink: _editLink,
      onExpand: _toggleExpanded,
      onAttach: widget.ports.files == null ? null : browse,
      onSuggestion: _takeSuggestion,
      // While there is nothing to send, its place offers talking.
      primary: capture == null || !idle
          ? null
          : MediaQuery.sizeOf(context).width < _wideAt
          ? IconButton.filled(
              key: const Key('voice'),
              tooltip: t.liveVoice,
              style: IconButton.styleFrom(
                backgroundColor: c.accent,
                foregroundColor: c.onAccent,
              ),
              icon: const Icon(Icons.graphic_eq),
              onPressed: () => capture.start(CaptureKind.voice),
            )
          : FilledButton.icon(
              key: const Key('voice'),
              style: FilledButton.styleFrom(
                minimumSize: const Size(64, 40),
                visualDensity: VisualDensity.standard,
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
              ),
              icon: const Icon(Icons.graphic_eq, size: 20),
              label: Text(t.liveVoice),
              onPressed: () => capture.start(CaptureKind.voice),
            ),
      header: scope.replyId == null && !blocked
          ? null
          : Padding(
              padding: const EdgeInsets.fromLTRB(16, 8, 8, 0),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  if (scope.replyId != null)
                    Row(
                      children: [
                        Expanded(
                          child: Text(
                            t.replyingTo('${reply?['excerpt'] ?? ''}'),
                            style: quiet,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                        _tool(
                          context,
                          'cancel-reply',
                          Icons.close,
                          t.cancel,
                          () {
                            setReplyTarget(null);
                            _focus.requestFocus();
                          },
                          tooltip: t.cancelReply,
                        ),
                      ],
                    ),
                  if (blocked)
                    Text(
                      t.removeUnavailable,
                      style: quiet.copyWith(color: c.attention),
                    ),
                ],
              ),
            ),
      tools: [
        _plusButton(context, desktop),
        if (capture != null && idle)
          _tool(
            context,
            'mic',
            Icons.mic_none,
            t.dictate,
            () => capture.start(CaptureKind.dictation),
          ),
        if (composer.text.isNotEmpty) _formatButton(context),
        if (long)
          _tool(
            context,
            'expand',
            _expanded ? Icons.close_fullscreen : Icons.open_in_full,
            _expanded ? t.smallEditor : t.fullEditor,
            _toggleExpanded,
          ),
      ],
    );
  }

  Widget _plusButton(BuildContext context, bool desktop) {
    final t = AppLocalizations.of(context);
    Widget button(VoidCallback onPressed) => _tool(
      context,
      'add',
      Icons.add,
      t.addShort,
      onPressed,
      tooltip: t.attach,
      alwaysNamed: true,
    );
    if (!desktop) return button(_openSheet);
    return RawMenuAnchor(
      controller: _plus,
      onClose: () {
        if (mounted) _focus.requestFocus();
      },
      overlayBuilder: (context, info) => _menuPanel(
        context,
        info,
        CallbackShortcuts(
          bindings: {
            const SingleActivator(LogicalKeyboardKey.escape): _plus.close,
          },
          child: _choiceMenu(_plus.close),
        ),
      ),
      child: TextFieldTapRegion(
        child: button(() => _plus.isOpen ? _plus.close() : _plus.open()),
      ),
    );
  }

  Widget _formatButton(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final platform = Theme.of(context).platform;
    final command = platform == TargetPlatform.macOS ? 'Cmd' : 'Ctrl';
    Widget item(
      String key,
      IconData icon,
      String label,
      String shortcut,
      VoidCallback run, [
      bool on = false,
    ]) => MenuItemButton(
      key: Key('format-$key'),
      requestFocusOnHover: false,
      leadingIcon: Icon(icon, size: 20),
      trailingIcon: Icon(
        Icons.check,
        size: 20,
        color: on ? null : Colors.transparent,
      ),
      onPressed: () {
        _format.close();
        run();
      },
      child: SizedBox(
        width: 160,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(label),
            if (isDesktop(platform))
              Text(
                shortcut,
                style: Theme.of(context).textTheme.bodySmall!
                    .copyWith(color: c.muted),
              ),
          ],
        ),
      ),
    );
    Widget mark(String name, IconData icon, String label, String shortcut) =>
        item(
          name,
          icon,
          label,
          shortcut,
          () => composer.toggleMark(name),
          composer.hasMark(name),
        );

    return RawMenuAnchor(
      controller: _format,
      overlayBuilder: (context, info) => _menuPanel(
        context,
        info,
        SingleChildScrollView(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              mark('bold', Icons.format_bold, t.bold, '$command+B'),
              mark('italic', Icons.format_italic, t.italic, '$command+I'),
              mark('code', Icons.code, t.code, '$command+E'),
              mark(
                'code_block',
                Icons.data_object,
                t.codeBlock,
                '$command+Shift+C',
              ),
              mark('quote', Icons.format_quote, t.quote, '$command+Shift+9'),
              mark('heading', Icons.title, t.heading, '$command+Shift+H'),
              mark(
                'bullet',
                Icons.format_list_bulleted,
                t.list,
                '$command+Shift+8',
              ),
              item('link', Icons.link, t.link, '$command+K', _editLink),
            ],
          ),
        ),
      ),
      child: TextFieldTapRegion(
        child: _tool(
          context,
          'format',
          Icons.text_format,
          t.format,
          () => _format.isOpen ? _format.close() : _format.open(),
        ),
      ),
    );
  }

  Widget _languageMenu(BuildContext context, {bool labelled = false}) {
    final t = AppLocalizations.of(context);
    final platform = Theme.of(context).platform;
    final chosen = widget.settings.language;

    // Menu buttons do not wrap their label by themselves.
    final labelWidth =
        math.min(300.0, MediaQuery.sizeOf(context).width - 16) - 80;
    Widget wrapping(Widget label) => SizedBox(width: labelWidth, child: label);

    Widget item(String key, String? code, String label) => MenuItemButton(
      key: Key(key),
      // Hovering must not pull focus out of an active composition.
      requestFocusOnHover: false,
      trailingIcon: Icon(
        Icons.check,
        size: 20,
        color: chosen == code ? null : Colors.transparent,
      ),
      onPressed: () {
        _menu.close();
        widget.onLanguage(code);
      },
      child: wrapping(Text(label)),
    );

    final menu = [
      item('lang-device', null, t.useDeviceLanguage),
      // Each language is named in itself.
      item('lang-en', 'en', 'English'),
      item('lang-id', 'id', 'Bahasa Indonesia'),
      if (widget.ports.suggester != null)
        CheckboxMenuButton(
          key: const Key('lang-suggestions'),
          value: widget.settings.suggestions,
          onChanged: (value) {
            _menu.close();
            setState(() => widget.settings.suggestions = value!);
            widget.store.saveSettings(widget.settings);
          },
          child: wrapping(Text(t.suggestions)),
        ),
      if (isDesktop(platform)) ...[
        const Divider(),
        CheckboxMenuButton(
          key: const Key('lang-enter'),
          value: widget.settings.enterAddsLine,
          onChanged: (value) {
            _menu.close();
            setState(() => widget.settings.enterAddsLine = value!);
            widget.store.saveSettings(widget.settings);
          },
          child: wrapping(
            Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(t.enterAddsLine),
                Text(
                  t.enterAddsLineHint(
                    platform == TargetPlatform.macOS
                        ? 'Cmd+Enter'
                        : 'Ctrl+Enter',
                  ),
                  style: Theme.of(context).textTheme.bodySmall,
                ),
              ],
            ),
          ),
        ),
      ],
    ];

    void toggle() => _menu.isOpen ? _menu.close() : _menu.open();

    // Not MenuAnchor: it moves focus into the menu as it opens, which would
    // end an active composition just to change the language of the controls.
    return RawMenuAnchor(
      controller: _menu,
      overlayBuilder: (context, info) => _menuPanel(
        context,
        info,
        SingleChildScrollView(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: menu,
          ),
        ),
      ),
      child: TextFieldTapRegion(
        child: labelled
            ? TextButton.icon(
                key: const Key('language'),
                style: TextButton.styleFrom(
                  foregroundColor: SandyColors.of(context).ink2,
                ),
                icon: const Icon(Icons.language, size: 20),
                label: Text(t.language),
                onPressed: toggle,
              )
            : IconButton(
                key: const Key('language'),
                tooltip: t.language,
                icon: const Icon(Icons.language),
                onPressed: toggle,
              ),
      ),
    );
  }

  /// Opens towards the middle of the screen and stays on it.
  Widget _menuPanel(
    BuildContext context,
    RawMenuOverlayInfo info,
    Widget content,
  ) {
    final c = SandyColors.of(context);
    final width = math.min(300.0, info.overlaySize.width - 16);
    final below = info.anchorRect.center.dy < info.overlaySize.height / 2;
    final room = below
        ? info.overlaySize.height - info.anchorRect.bottom
        : info.anchorRect.top;
    return Positioned(
      left: math.max(
        8,
        math.min(info.anchorRect.left, info.overlaySize.width - width - 8),
      ),
      top: below ? info.anchorRect.bottom + 4 : null,
      bottom: below ? null : info.overlaySize.height - info.anchorRect.top + 4,
      width: width,
      child: TapRegion(
        groupId: info.tapRegionGroupId,
        child: TextFieldTapRegion(
          child: ConstrainedBox(
            constraints: BoxConstraints(
              maxHeight: math.max(48, math.min(520, room - 12)),
            ),
            child: Material(
              color: c.raised,
              elevation: 2,
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(10),
                side: BorderSide(color: c.line),
              ),
              child: content,
            ),
          ),
        ),
      ),
    );
  }

  Widget? _noticeView(BuildContext context) {
    final notice = _notice;
    if (notice == null) return null;
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final message = switch (notice) {
      _Notice.preserved => t.preservedDraft,
      _Notice.updateNeeded => t.updateNeeded,
      _Notice.refused => t.refused,
    };
    return Semantics(
      liveRegion: true,
      container: true,
      child: Container(
        margin: const EdgeInsets.only(top: 8),
        padding: const EdgeInsetsDirectional.fromSTEB(12, 4, 4, 4),
        decoration: BoxDecoration(
          color: c.attentionGround,
          borderRadius: BorderRadius.circular(10),
        ),
        child: Row(
          children: [
            Expanded(
              child: Padding(
                padding: const EdgeInsets.symmetric(vertical: 8),
                child: Text(
                  message,
                  style: Theme.of(context).textTheme.bodyMedium!
                      .copyWith(color: c.attention),
                ),
              ),
            ),
            IconButton(
              tooltip: t.dismiss,
              color: c.attention,
              icon: const Icon(Icons.close),
              onPressed: () => setState(() => _notice = null),
            ),
          ],
        ),
      ),
    );
  }

  Widget _removedLine(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    return Padding(
      padding: const EdgeInsets.only(top: 4),
      child: Row(
        mainAxisAlignment: MainAxisAlignment.end,
        children: [
          Text(
            t.removedRequest,
            style: Theme.of(context).textTheme.bodySmall!
                .copyWith(color: c.muted),
          ),
          TextButton(
            key: const Key('undo-request'),
            onPressed: _restoreRequest,
            child: Text(t.undo),
          ),
        ],
      ),
    );
  }

  Widget _pendingView(BuildContext context, int index) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final request = _pending[index];
    final id = request['clientMessageId'] as String?;
    final files = (request['local'] as Map?)?['files'] as List? ?? const [];
    final preview = [
      _textOf(request),
      for (final file in files)
        if (file case {'name': final String name}) name,
    ].where((s) => s.isNotEmpty).join('\n');
    Widget action(String key, String label, VoidCallback run) => TextButton(
      key: Key('$key-$index'),
      onPressed: run,
      style: TextButton.styleFrom(foregroundColor: c.ink2),
      child: Text(label, style: text.bodySmall),
    );

    return Align(
      alignment: AlignmentDirectional.centerEnd,
      child: Padding(
        padding: const EdgeInsets.only(top: 12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.end,
          children: [
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
              decoration: BoxDecoration(
                color: c.surface,
                border: Border.all(color: c.line),
                borderRadius: BorderRadius.circular(10),
              ),
              child: SelectableText(
                preview,
                style: text.bodyLarge,
                onSelectionChanged: (selection, _) => _selected['$id'] =
                    selection.isValid ? selection.textInside(preview) : '',
              ),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(4, 4, 4, 0),
              child: Text(
                t.savedNotSent,
                style: text.bodySmall!.copyWith(color: c.muted),
              ),
            ),
            if (id != null)
              Wrap(
                alignment: WrapAlignment.end,
                children: [
                  if (_moreFor == id) ...[
                    action('reply', t.reply, () {
                      setReplyTarget(id, _firstLine(_textOf(request)));
                      _focus.requestFocus();
                    }),
                    action('quote', t.quoteMessage, () => _quote(request)),
                  ],
                  action('edit', t.edit, () => _editRequest(index)),
                  action('remove', t.remove, () => _removeRequest(index)),
                  if (_moreFor != id)
                    action('more', t.more, () => setState(() => _moreFor = id)),
                ],
              ),
          ],
        ),
      ),
    );
  }
}

/// Asks for the address of a link.
class _LinkDialog extends StatefulWidget {
  const _LinkDialog();

  @override
  State<_LinkDialog> createState() => _LinkDialogState();
}

class _LinkDialogState extends State<_LinkDialog> {
  final _url = TextEditingController();
  bool _bad = false;

  @override
  void dispose() {
    _url.dispose();
    super.dispose();
  }

  void _submit() {
    if (safeUrl(_url.text) == null) {
      setState(() => _bad = true);
    } else {
      Navigator.of(context).pop(_url.text);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    return AlertDialog(
      content: TextField(
        key: const Key('link-url'),
        controller: _url,
        autofocus: true,
        keyboardType: TextInputType.url,
        onSubmitted: (_) => _submit(),
        decoration: InputDecoration(
          labelText: t.linkAddress,
          errorText: _bad ? t.badLink : null,
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: Text(t.cancel),
        ),
        TextButton(
          key: const Key('link-add'),
          onPressed: _submit,
          child: Text(t.addLink),
        ),
      ],
    );
  }
}
