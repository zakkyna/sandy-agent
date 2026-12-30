/// The page where the person chooses which AI Sandy works with: those in use
/// first, in the order they are asked, and below them all others.
library;

import 'dart:async';
import 'dart:math';

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'draft.dart' show LogoSettings;
import 'guest.dart' show GuestServices;
import 'l10n/app_localizations.dart';
import 'sandy_logo.dart';
import 'theme.dart';

/// What the person calls it, what else they may look for, and the maker's page
/// to get it from.
const _known = <Assistant, ({String name, String also, String page})>{
  Assistant.chatgpt: (
    name: 'ChatGPT',
    also: 'OpenAI Codex GPT',
    page: 'https://developers.openai.com/codex/cli',
  ),
  Assistant.claude: (
    name: 'Claude',
    also: 'Anthropic Claude Code',
    page: 'https://claude.com/product/claude-code',
  ),
  Assistant.gemini: (
    name: 'Gemini',
    also: 'Google Antigravity',
    page: 'https://antigravity.google/',
  ),
  Assistant.copilot: (
    name: 'GitHub Copilot',
    also: 'Microsoft',
    page: 'https://github.com/features/copilot/cli',
  ),
  Assistant.grok: (name: 'Grok', also: 'xAI', page: 'https://x.ai/cli'),
  Assistant.meta: (
    name: 'Meta AI (Muse)',
    also: 'Facebook Llama',
    page: 'https://dev.meta.ai/docs/muse-code',
  ),
  Assistant.deepseek: (
    name: 'DeepSeek',
    also: 'Harness',
    page: 'https://www.deepseek.com/harness/',
  ),
  Assistant.kimi: (
    name: 'Kimi',
    also: 'Moonshot',
    page: 'https://www.kimi.com/code',
  ),
  Assistant.qwen: (
    name: 'Qwen',
    also: 'Alibaba',
    page: 'https://qwen.ai/qwencode',
  ),
  Assistant.cursor: (name: 'Cursor', also: '', page: 'https://cursor.com/cli'),
  Assistant.mistral: (
    name: 'Mistral',
    also: 'Le Chat Vibe',
    page: 'https://mistral.ai/products/vibe',
  ),
  Assistant.goose: (
    name: 'Goose',
    also: 'Block',
    page: 'https://goose-docs.ai/',
  ),
  Assistant.kiro: (
    name: 'Kiro',
    also: 'Amazon AWS',
    page: 'https://kiro.dev/cli/',
  ),
};

String assistantName(Assistant one) => _known[one]!.name;

class AiChoice extends StatefulWidget {
  const AiChoice({
    super.key,
    required this.brain,
    required this.free,
    required this.freeOn,
    required this.first,
    required this.whole,
    required this.pinned,
    required this.logo,
    required this.onChoose,
    required this.onLater,
    required this.onLook,
    required this.onOpen,
    required this.onInstall,
    this.onSignIn,
    this.browse,
  });
  final Brain brain;

  /// The free AI can be had, and whether the person said yes to it before.
  final bool free, freeOn;

  /// Nothing was chosen yet: the yes is also for the terms.
  final bool first;

  /// It fills the window, and is not laid over the chat.
  final bool whole;

  /// There is room to keep the button in view while the list scrolls.
  final bool pinned;
  final LogoSettings logo;

  /// Whether the program took it.
  final Future<bool> Function(List<Assistant> chosen, {required bool free})
  onChoose;
  final VoidCallback onLater, onLook;

  /// Opens the program's own sign-in, or a window that installs it and goes on
  /// to that. Whether it opened.
  final Future<bool> Function(Assistant one) onOpen, onInstall;

  /// Signs in to ChatGPT in the browser, without a program of its own.
  final VoidCallback? onSignIn;
  final Future<void> Function(Uri address)? browse;

  @override
  State<AiChoice> createState() => _AiChoiceState();
}

class _AiChoiceState extends State<AiChoice> {
  /// In the order they are asked. Null until the person changes something:
  /// what is found until then is chosen for them where it costs nothing more.
  List<Assistant>? _order;
  late bool _free = widget.free && (widget.first || widget.freeOn);
  bool _busy = false, _failed = false;

  /// One program takes too long. The others need not wait for it.
  bool _late = false;

  /// The person installs it or signs in to it elsewhere. It is looked for again
  /// when they come back, and used from then on: that is what they did it for.
  Assistant? _signing;

  /// They came back without it.
  Assistant? _missed;
  bool _notOpened = false;
  final _find = TextEditingController();

  /// A press gave a row another place, so it is seen to go there. After a drag
  /// or a search it is there already.
  bool _slides = false;
  late final AppLifecycleListener _back;

  List<AssistantView> get _all => widget.brain.assistants ?? const [];

  bool get _looking =>
      _all.isEmpty || _all.any((one) => one.state == AssistantState.checking);

  @override
  void initState() {
    super.initState();
    _back = AppLifecycleListener(
      onResume: () {
        if (_signing != null && !_looking) widget.onLook();
      },
    );
  }

  @override
  void dispose() {
    _back.dispose();
    _find.dispose();
    super.dispose();
  }

  @override
  void didUpdateWidget(AiChoice oldWidget) {
    super.didUpdateWidget(oldWidget);
    _slides = false;
    if (_looking) return;
    _late = false;
    if (oldWidget.brain.assistants?.any(
          (one) => one.state == AssistantState.checking,
        ) ??
        false) {
      _missed = _signing;
    }
    for (final one in _all) {
      if (one.assistant != _signing || !_usable(one)) continue;
      _signing = _missed = null;
      if (!_chosen.contains(one.assistant)) {
        _order = [..._chosen, one.assistant];
      }
    }
  }

  Future<void> _open(Assistant one, {required bool install}) async {
    setState(() {
      _signing = one;
      _missed = null;
      _notOpened = false;
    });
    final opened = await (install ? widget.onInstall : widget.onOpen)(one);
    if (!mounted || opened) return;
    final browse = install ? widget.browse : null;
    setState(() {
      // Its maker has no command for it. They get it from the page.
      _signing = _missed = browse == null ? null : one;
      _notOpened = browse == null;
    });
    await browse?.call(Uri.parse(_known[one]!.page));
  }

  bool _usable(AssistantView one) =>
      one.state == AssistantState.ready || one.state == AssistantState.unclear;

  List<Assistant> get _chosen {
    final usable = {
      for (final one in _all)
        if (_usable(one)) one.assistant,
    };
    final order =
        _order ??
        (widget.brain.chosen.isNotEmpty
            ? widget.brain.chosen
            : [
                if (widget.first)
                  for (final one in _all)
                    if (_usable(one) && one.cost == AssistantCost.plan)
                      one.assistant,
              ]);
    return order.where(usable.contains).toList();
  }

  void _press(Assistant one) => setState(() {
    final order = _chosen;
    if (!order.remove(one)) order.add(one);
    _order = order;
    _slides = true;
  });

  /// Only those in use have a turn, so nothing is dropped below them.
  void _drag(int from, int to) {
    final order = _chosen;
    if (from >= order.length || _find.text.isNotEmpty) return;
    final one = order.removeAt(from);
    setState(() {
      _order = order..insert(min(to, order.length), one);
      _slides = false;
    });
  }

  /// With the free one alone, what they write goes to nobody they know.
  Future<bool> _askFree() async =>
      await showDialog<bool>(
        context: context,
        builder: (context) {
          final t = AppLocalizations.of(context);
          return AlertDialog(
            key: const Key('ai-free-ask'),
            scrollable: true,
            title: Text(t.aiFree),
            content: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 380),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(t.aiFreeTold),
                  const SizedBox(height: 12),
                  Text(t.guestAdult),
                  const SizedBox(height: 8),
                  TextButton(
                    key: const Key('ai-free-who'),
                    style: TextButton.styleFrom(padding: EdgeInsets.zero),
                    onPressed: () => _showServices(context),
                    child: Text(t.aiServices),
                  ),
                ],
              ),
            ),
            actions: [
              TextButton(
                key: const Key('ai-free-no'),
                onPressed: () => Navigator.of(context).pop(false),
                child: Text(t.cancel),
              ),
              FilledButton(
                key: const Key('ai-free-yes'),
                onPressed: () => Navigator.of(context).pop(true),
                child: Text(t.guestAgree),
              ),
            ],
          );
        },
      ) ??
      false;

  Future<void> _showServices(BuildContext context) => showDialog<void>(
    context: context,
    builder: (_) => GuestServices(widget.browse),
  );

  Future<void> _agree() async {
    if (_chosen.isEmpty && !await _askFree()) return;
    if (!mounted) return;
    setState(() {
      _busy = true;
      _failed = false;
    });
    final took = await widget.onChoose(_chosen, free: _free);
    if (!mounted) return;
    setState(() {
      _busy = false;
      _failed = !took;
    });
  }

  @override
  Widget build(BuildContext context) {
    final looking = _looking;
    if (looking && !_late) {
      final search = _Search(
        logo: widget.logo,
        onLate: () => setState(() => _late = true),
      );
      return widget.whole
          ? Center(child: search)
          : Padding(
              padding: const EdgeInsets.symmetric(vertical: 48),
              child: search,
            );
    }
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final chosen = _chosen;
    final small = text.bodySmall!;
    final found = {
      for (final one in _all)
        if (one.state != AssistantState.missing || _inBrowser(one)) one,
    };
    // Null is the free one, which only stands in for the others. What is not in
    // use keeps its place, with those that are not here yet at the end.
    final order = <AssistantView?>[
      for (final it in chosen) _all.firstWhere((one) => one.assistant == it),
      if (widget.free && _free) null,
      for (final one in found)
        if (!chosen.contains(one.assistant)) one,
      if (widget.free && !_free) null,
      for (final one in _all)
        if (!found.contains(one)) one,
    ];
    final words = _find.text.trim().toLowerCase();
    final rows = [
      for (final one in order)
        if (_names(t, one).toLowerCase().contains(words)) one,
    ];
    OutlineInputBorder edge(Color color) => OutlineInputBorder(
      borderRadius: BorderRadius.circular(10),
      borderSide: BorderSide(color: color),
    );
    final list = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // Already large, so it need not double as well.
        MediaQuery.withClampedTextScaling(
          maxScaleFactor: 1.4,
          child: Semantics(
            header: true,
            child: Text(
              t.aiTitle,
              style: text.headlineSmall!.copyWith(height: 1.15),
            ),
          ),
        ),
        const SizedBox(height: 8),
        Text(t.aiWhat, style: text.bodyLarge!.copyWith(color: c.ink2)),
        const SizedBox(height: 16),
        Row(
          children: [
            Expanded(
              child: TextField(
                key: const Key('ai-find'),
                controller: _find,
                onChanged: (_) => setState(() => _slides = false),
                decoration: InputDecoration(
                  prefixIcon: const Icon(Icons.search, size: 20),
                  hintText: t.aiFind,
                  isDense: true,
                  enabledBorder: edge(c.line),
                  focusedBorder: edge(c.accent),
                  suffixIcon: _find.text.isEmpty
                      ? null
                      : IconButton(
                          key: const Key('ai-find-clear'),
                          tooltip: t.findClear,
                          onPressed: () => setState(() {
                            _find.clear();
                            _slides = false;
                          }),
                          icon: const Icon(Icons.close, size: 20),
                        ),
                ),
              ),
            ),
            const SizedBox(width: 8),
            if (widget.pinned)
              TextButton.icon(
                key: const Key('ai-look'),
                onPressed: looking ? null : widget.onLook,
                icon: const Icon(Icons.refresh, size: 20),
                label: Text(t.aiLook),
              )
            else
              IconButton(
                key: const Key('ai-look'),
                tooltip: t.aiLook,
                onPressed: looking ? null : widget.onLook,
                icon: const Icon(Icons.refresh, size: 20),
              ),
          ],
        ),
        const SizedBox(height: 12),
        if (rows.isEmpty)
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 8, 12, 8),
            child: Text(
              t.aiNoMatch,
              style: text.bodyMedium!.copyWith(color: c.muted),
            ),
          )
        else
          Material(
            color: c.surface,
            clipBehavior: Clip.antiAlias,
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(14),
              side: BorderSide(color: c.line),
            ),
            child: ReorderableListView(
              shrinkWrap: true,
              physics: const NeverScrollableScrollPhysics(),
              buildDefaultDragHandles: false,
              onReorderItem: _drag,
              proxyDecorator: (row, _, _) => Material(
                elevation: 6,
                color: c.surface,
                borderRadius: BorderRadius.circular(10),
                child: row,
              ),
              children: [
                for (final (index, one) in rows.indexed)
                  _Slide(
                    key: ValueKey(one?.assistant),
                    at: index,
                    slides: _slides,
                    child: Material(
                      color: c.surface,
                      shape: index == 0
                          ? null
                          : Border(top: BorderSide(color: c.line)),
                      child: _row(
                        t,
                        one,
                        chosen,
                        at: words.isEmpty && chosen.length > 1 ? index : null,
                      ),
                    ),
                  ),
              ],
            ),
          ),
        const SizedBox(height: 4),
        if (_free && chosen.isNotEmpty)
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: TextButton(
              key: const Key('guest-services'),
              onPressed: () => _showServices(context),
              child: Text(t.aiServices),
            ),
          ),
      ],
    );
    final yes = FilledButton(
      key: const Key('guest-agree'),
      onPressed: _busy || (chosen.isEmpty && !_free) ? null : _agree,
      child: Text(
        widget.first ? t.aiNext : t.aiUse,
        textAlign: TextAlign.center,
      ),
    );
    final later = TextButton(
      key: const Key('guest-later'),
      onPressed: widget.onLater,
      child: Text(widget.first ? t.guestLater : t.cancel),
    );
    final foot = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SizedBox(height: 12),
        if (_failed || _notOpened)
          Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: Text(
              _failed ? t.aiFailed : t.aiNotOpened,
              style: small.copyWith(color: c.error),
            ),
          ),
        if (widget.pinned)
          Row(
            children: [
              later,
              const SizedBox(width: 8),
              Expanded(child: yes),
            ],
          )
        else ...[
          yes,
          const SizedBox(height: 4),
          later,
        ],
      ],
    );
    return Column(
      key: const Key('ai-choice'),
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: widget.pinned
          ? [Flexible(child: SingleChildScrollView(child: list)), foot]
          : [
              Flexible(
                child: SingleChildScrollView(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [list, foot],
                  ),
                ),
              ),
            ],
    );
  }

  /// ChatGPT needs no program: the person signs in to it in the browser.
  bool _inBrowser(AssistantView one) =>
      one.assistant == Assistant.chatgpt && widget.onSignIn != null;

  String _names(AppLocalizations t, AssistantView? one) => one == null
      ? t.aiFree
      : '${assistantName(one.assistant)} ${_known[one.assistant]!.also}';

  /// [at] is its place in the list when it can be dragged to another.
  Widget _row(
    AppLocalizations t,
    AssistantView? one,
    List<Assistant> chosen, {
    required int? at,
  }) {
    if (one == null) {
      return _Row(
        key: const Key('ai-free'),
        number: _free ? chosen.length + 1 : null,
        name: t.aiFree,
        about: chosen.isEmpty ? t.aiFreeAbout : t.aiFreeSpare,
        onPressed: () => setState(() {
          _free = !_free;
          _slides = true;
        }),
      );
    }
    final it = one.assistant;
    final name = assistantName(it);
    final browser = _inBrowser(one);
    final missing = one.state == AssistantState.missing && !browser;
    final turn = chosen.indexOf(it);
    final row = _Row(
      key: Key('ai-${it.name}'),
      number: turn < 0 ? null : turn + 1,
      name: name,
      about: switch (one.state) {
        AssistantState.checking => t.aiChecking,
        AssistantState.unclear => t.aiUnclear,
        AssistantState.missing when browser => t.aiBrowser,
        AssistantState.missing =>
          _signing == it && _missed != it ? t.aiInstalling : t.aiNotInstalled,
        AssistantState.signedOut =>
          _signing == it ? t.aiSigningIn : t.aiSignedOut,
        AssistantState.ready => switch (one.cost) {
          AssistantCost.plan => t.aiPlan,
          AssistantCost.perUse => t.aiPerUse,
          AssistantCost.unstated => t.aiAccount,
        },
      },
      warns:
          one.state == AssistantState.ready && one.cost == AssistantCost.perUse,
      onPressed: _usable(one) ? () => _press(it) : null,
      below: missing && _missed == it && widget.browse != null
          ? TextButton(
              key: Key('ai-page-${it.name}'),
              style: TextButton.styleFrom(padding: EdgeInsets.zero),
              onPressed: () => widget.browse!(Uri.parse(_known[it]!.page)),
              child: Text(t.aiPage),
            )
          : null,
      trailing: missing
          ? TextButton(
              key: Key('ai-get-${it.name}'),
              onPressed: () => _open(it, install: true),
              child: Text(t.aiGet, semanticsLabel: '${t.aiGet} $name'),
            )
          : one.state == AssistantState.signedOut || browser && turn < 0
          ? TextButton(
              key: Key('ai-sign-in-${it.name}'),
              onPressed: browser
                  ? widget.onSignIn
                  : () => _open(it, install: false),
              child: Text(t.aiSignIn, semanticsLabel: '${t.aiSignIn} $name'),
            )
          : turn >= 0 && at != null
          ? Tooltip(
              message: t.aiDrag,
              child: MouseRegion(
                cursor: SystemMouseCursors.grab,
                child: Padding(
                  padding: const EdgeInsets.all(8),
                  child: Icon(
                    Icons.drag_indicator,
                    key: Key('ai-drag-${it.name}'),
                    size: 20,
                    color: SandyColors.of(context).muted,
                  ),
                ),
              ),
            )
          : null,
    );
    return turn >= 0 && at != null
        ? ReorderableDragStartListener(index: at, child: row)
        : row;
  }
}

/// A row that goes to its new place instead of being there at once.
class _Slide extends StatefulWidget {
  const _Slide({
    super.key,
    required this.at,
    required this.slides,
    required this.child,
  });
  final int at;
  final bool slides;
  final Widget child;

  @override
  State<_Slide> createState() => _SlideState();
}

class _SlideState extends State<_Slide> with SingleTickerProviderStateMixin {
  late final _way = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 280),
    value: 1,
  );
  late final _curve = CurvedAnimation(parent: _way, curve: Curves.easeOutCubic);

  /// In heights of a row, which are all but the same.
  double _from = 0;

  @override
  void didUpdateWidget(_Slide oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.at == widget.at) return;
    if (widget.slides && !MediaQuery.disableAnimationsOf(context)) {
      _from = (oldWidget.at - widget.at).toDouble();
      _way.forward(from: 0);
    } else {
      _way.value = 1;
    }
  }

  @override
  void dispose() {
    _curve.dispose();
    _way.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => SlideTransition(
    position: Tween(begin: Offset(0, _from), end: Offset.zero).animate(_curve),
    child: widget.child,
  );
}

/// Sandy looks around until it is known which AI is on this computer.
class _Search extends StatefulWidget {
  const _Search({required this.logo, required this.onLate});
  final LogoSettings logo;
  final VoidCallback onLate;

  @override
  State<_Search> createState() => _SearchState();
}

class _SearchState extends State<_Search> {
  late final Timer _late, _next;
  int _line = 0;

  @override
  void initState() {
    super.initState();
    _late = Timer(const Duration(seconds: 25), widget.onLate);
    _next = Timer.periodic(
      const Duration(milliseconds: 2800),
      (_) => setState(() => _line++),
    );
  }

  @override
  void dispose() {
    _late.cancel();
    _next.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final still = MediaQuery.disableAnimationsOf(context);
    final lines = [t.aiSearch1, t.aiSearch2, t.aiSearch3, t.aiSearch4];
    final line = still ? 0 : _line % lines.length;
    return SingleChildScrollView(
      key: const Key('ai-search'),
      child: Semantics(
        liveRegion: true,
        label: '${t.aiLooking}. ${t.aiWait}',
        excludeSemantics: true,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            SandyLogo(size: 168, settings: widget.logo, looking: true),
            const SizedBox(height: 28),
            AnimatedSwitcher(
              duration: const Duration(milliseconds: 320),
              child: Text(
                lines[line],
                key: ValueKey(line),
                textAlign: TextAlign.center,
                style: text.titleLarge,
              ),
            ),
            const SizedBox(height: 8),
            Text(
              t.aiWait,
              textAlign: TextAlign.center,
              style: text.bodyMedium!.copyWith(color: c.muted),
            ),
          ],
        ),
      ),
    );
  }
}

/// One AI. Its number is its turn; a press gives or takes it.
class _Row extends StatelessWidget {
  const _Row({
    super.key,
    required this.number,
    required this.name,
    required this.about,
    required this.onPressed,
    this.warns = false,
    this.trailing,
    this.below,
  });
  final int? number;
  final String name, about;
  final bool warns;
  final VoidCallback? onPressed;
  final Widget? trailing, below;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final can = onPressed != null;
    final row = Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
      child: Row(
        children: [
          Ink(
            width: 28,
            height: 28,
            decoration: BoxDecoration(
              color: number == null ? null : c.accent,
              borderRadius: BorderRadius.circular(8),
              border: number == null
                  ? Border.all(color: can ? c.muted : c.line, width: 1.5)
                  : null,
            ),
            child: number == null
                ? null
                : Center(
                    child: MediaQuery.withNoTextScaling(
                      child: Text(
                        '$number',
                        style: text.labelLarge!.copyWith(color: c.onAccent),
                      ),
                    ),
                  ),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  name,
                  style: text.labelLarge!.copyWith(color: can ? c.ink : c.ink2),
                ),
                Text(
                  about,
                  style: text.bodySmall!.copyWith(
                    color: warns ? c.attention : c.muted,
                  ),
                ),
                ?below,
              ],
            ),
          ),
          ?trailing,
        ],
      ),
    );
    if (!can) return row;
    return MergeSemantics(
      child: Semantics(
        checked: number != null,
        child: InkWell(onTap: onPressed, child: row),
      ),
    );
  }
}
