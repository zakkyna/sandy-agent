/// General: write a request at once, in either language.
library;

import 'dart:async';
import 'dart:math' as math;
import 'dart:ui';

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'composer.dart';
import 'draft.dart';
import 'l10n/app_localizations.dart';
import 'theme.dart';
import 'welcome.dart';

/// Hands over a frozen request. A null reply means no host took it.
typedef SendHandler = Future<HostReply?> Function(Map<String, Object?> frozen);

/// Longest wait between a keystroke and its save.
const saveDelay = Duration(milliseconds: 400);

enum _Notice { preserved, updateNeeded, refused, attachUnavailable }

const _wideAt = 900.0;

class GeneralScreen extends StatefulWidget {
  const GeneralScreen({
    super.key,
    required this.store,
    required this.settings,
    required this.onLanguage,
    this.host,
    this.onSend,
  });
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
  StreamSubscription<HostReply>? _updates;
  Timer? _timer;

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
    composer.addListener(_changed);
    _scroll.addListener(_touch);
    _updates = widget.host?.updates.listen(receive);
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
    if (!edited && composer.selection == _seenSelection) return;
    _seenSelection = composer.selection;
    if (edited) {
      _seenVersion = composer.version;
      _draft.revision = '${int.parse(_draft.revision) + 1}';
      setState(() {
        if (_notice == _Notice.attachUnavailable) _notice = null;
      });
    }
    _touch();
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
      ControlReply() => null,
      InputReply() || ResultReply() || ArtifactReply() => null,
    };
    if (notice != null && mounted) setState(() => _notice = notice);
  }

  bool get _canSend =>
      !_sending &&
      !composer.content.isEmpty &&
      !composer.content.refs.any((ref) => ref.unavailable);

  Future<void> send() async {
    if (!_canSend) return;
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
    if (!widget.store.addToOutbox(frozen)) {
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
    _updates?.cancel();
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
        selected: selected,
      );

    return Scaffold(
      body: SafeArea(
        child: LayoutBuilder(
          builder: (context, constraints) {
            final wide = constraints.maxWidth >= _wideAt;
            final main = _pending.isEmpty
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

    if (constraints.maxHeight < scale.scale(320)) {
      // Too short to dock: everything scrolls, starting at the editor.
      return SingleChildScrollView(
        reverse: true,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            ?notice,
            for (final request in _pending) _pendingView(context, request),
            const SizedBox(height: 12),
            composerBox,
          ],
        ),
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
              ?notice,
              for (final request in _pending.reversed)
                _pendingView(context, request),
            ],
          ),
        ),
        composerBox,
      ],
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
    const overlap = 40.0;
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
                  _composerBox(context, constraints),
                ],
              ),
            ),
          ),
        ),
        SliverFillRemaining(
          hasScrollBody: false,
          child: Counter(
            inset: inset,
            overlap: overlap,
            writing: !composer.content.isEmpty,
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
  Widget _composerBox(BuildContext context, BoxConstraints constraints) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final scale = MediaQuery.textScalerOf(context);
    return Column(
      key: _composerKey,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        ConstrainedBox(
          // Its own buttons must still fit when large text meets a keyboard.
          constraints: BoxConstraints(
            maxHeight: math.max(constraints.maxHeight * .7, scale.scale(220)),
          ),
          child: _composerView(context),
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

  Widget _composerView(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final reply = widget.settings.replies[scope.channel] as Map?;
    final blocked = composer.content.refs.any((ref) => ref.unavailable);
    final quiet = text.bodySmall!.copyWith(color: c.ink2);
    void attach() => setState(() => _notice = _Notice.attachUnavailable);

    return Composer(
      controller: composer,
      focusNode: _focus,
      scrollController: _scroll,
      label: t.composerLabel,
      hint: t.composerHint,
      sendLabel: t.send,
      onSend: _canSend ? send : null,
      enterAddsLine: widget.settings.enterAddsLine,
      header: scope.replyId == null && !blocked
          ? null
          : Padding(
              padding: const EdgeInsets.fromLTRB(16, 10, 16, 0),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  if (scope.replyId != null)
                    Text(
                      t.replyingTo('${reply?['excerpt'] ?? ''}'),
                      style: quiet,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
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
        // The word goes when large text needs its room for Send.
        if (MediaQuery.textScalerOf(context).scale(1) <= 1.3)
          TextButton.icon(
            key: const Key('add'),
            style: TextButton.styleFrom(foregroundColor: c.ink2),
            icon: const Icon(Icons.add, size: 20),
            label: Text(t.attach),
            onPressed: attach,
          )
        else
          IconButton(
            key: const Key('add'),
            tooltip: t.attach,
            icon: const Icon(Icons.add),
            onPressed: attach,
          ),
      ],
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
      overlayBuilder: (context, info) => _menuPanel(context, info, menu),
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
    List<Widget> items,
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
            constraints: BoxConstraints(maxHeight: math.max(48, room - 12)),
            child: Material(
              color: c.raised,
              elevation: 2,
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(10),
                side: BorderSide(color: c.line),
              ),
              child: SingleChildScrollView(
                padding: const EdgeInsets.symmetric(vertical: 4),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: items,
                ),
              ),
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
      _Notice.attachUnavailable => t.attachUnavailable,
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

  Widget _pendingView(BuildContext context, Map<String, Object?> request) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final preview = [
      for (final part in request['parts'] as List? ?? const [])
        if (part case {'kind': 'text', 'text': final String run})
          run
        else if (part case {'name': final String name})
          name
        else if (part case {'label': final String label})
          label,
    ].join();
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
              child: Text(preview, style: text.bodyLarge),
            ),
            Padding(
              padding: const EdgeInsets.fromLTRB(4, 4, 4, 0),
              child: Text(
                t.savedNotSent,
                style: text.bodySmall!.copyWith(color: c.muted),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
