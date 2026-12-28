/// The page where the person chooses which AI Sandy works with: the programs
/// found on this computer, in the order they are asked, and the free one.
library;

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'draft.dart' show LogoSettings;
import 'guest.dart' show GuestServices;
import 'l10n/app_localizations.dart';
import 'sandy_logo.dart';
import 'theme.dart';

/// What the person calls it, and the maker's page to get it from.
const _known = <Assistant, ({String name, String page})>{
  Assistant.chatgpt: (
    name: 'ChatGPT',
    page: 'https://developers.openai.com/codex/cli',
  ),
  Assistant.claude: (
    name: 'Claude',
    page: 'https://claude.com/product/claude-code',
  ),
  Assistant.gemini: (name: 'Gemini', page: 'https://antigravity.google/'),
  Assistant.copilot: (
    name: 'GitHub Copilot',
    page: 'https://github.com/features/copilot/cli',
  ),
  Assistant.grok: (name: 'Grok', page: 'https://x.ai/cli'),
  Assistant.meta: (
    name: 'Meta AI (Muse)',
    page: 'https://dev.meta.ai/docs/muse-code',
  ),
  Assistant.deepseek: (name: 'DeepSeek', page: 'https://www.deepseek.com/'),
  Assistant.kimi: (name: 'Kimi', page: 'https://www.kimi.com/code'),
  Assistant.qwen: (name: 'Qwen', page: 'https://qwen.ai/qwencode'),
  Assistant.cursor: (name: 'Cursor', page: 'https://cursor.com/cli'),
  Assistant.mistral: (
    name: 'Mistral',
    page: 'https://mistral.ai/products/vibe',
  ),
  Assistant.goose: (name: 'Goose', page: 'https://goose-docs.ai/'),
  Assistant.kiro: (name: 'Kiro', page: 'https://kiro.dev/cli/'),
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

  /// Opens the program's own sign-in. Whether it opened.
  final Future<bool> Function(Assistant one) onOpen;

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
  bool _more = false, _busy = false, _failed = false;

  /// One program takes too long. The others need not wait for it.
  bool _late = false;

  /// The person signs in to it elsewhere. It is looked for again when they come
  /// back, and used from then on: that is what they signed in for.
  Assistant? _signing;
  bool _notOpened = false;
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
    super.dispose();
  }

  @override
  void didUpdateWidget(AiChoice oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_looking) return;
    _late = false;
    for (final one in _all) {
      if (one.assistant != _signing || !_usable(one)) continue;
      _signing = null;
      if (!_chosen.contains(one.assistant)) {
        _order = [..._chosen, one.assistant];
      }
    }
  }

  Future<void> _signIn(Assistant one) async {
    setState(() {
      _signing = one;
      _notOpened = false;
    });
    final opened = await widget.onOpen(one);
    if (!mounted || opened) return;
    setState(() {
      _signing = null;
      _notOpened = true;
    });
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
  });

  Future<void> _agree() async {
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
    final here = [
      for (final one in _all)
        if (one.state != AssistantState.missing ||
            (one.assistant == Assistant.chatgpt && widget.onSignIn != null))
          one,
    ];
    final away = [
      for (final one in _all)
        if (!here.contains(one)) one,
    ];
    final small = text.bodySmall!;
    final rows = [
      for (final one in here) _found(context, one, chosen),
      if (widget.free)
        _Row(
          key: const Key('ai-free'),
          number: _free ? chosen.length + 1 : null,
          name: t.aiFree,
          about: chosen.isEmpty ? t.aiFreeAbout : t.aiFreeSpare,
          onPressed: () => setState(() => _free = !_free),
        ),
    ];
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
        const SizedBox(height: 8),
        Row(
          children: [
            Expanded(
              child: Text(
                looking
                    ? t.aiLooking
                    : _all.any((one) => one.state != AssistantState.missing)
                    ? t.aiFound
                    : t.aiNone,
                style: small.copyWith(color: c.muted),
              ),
            ),
            // Keeps its room, so that nothing moves when it comes.
            Visibility.maintain(
              visible: !looking,
              child: TextButton(
                key: const Key('ai-look'),
                onPressed: widget.onLook,
                child: Text(t.aiLook),
              ),
            ),
          ],
        ),
        Material(
          color: c.surface,
          clipBehavior: Clip.antiAlias,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(14),
            side: BorderSide(color: c.line),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              for (final (index, row) in rows.indexed) ...[
                if (index > 0) Divider(height: 1, thickness: 1, color: c.line),
                row,
              ],
            ],
          ),
        ),
        const SizedBox(height: 4),
        if (away.isNotEmpty && !looking)
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: TextButton.icon(
              key: const Key('ai-more'),
              onPressed: () => setState(() => _more = !_more),
              icon: Icon(_more ? Icons.expand_less : Icons.expand_more),
              label: Text(t.aiMissing(away.length)),
            ),
          ),
        if (_more && !looking)
          for (final one in away)
            Padding(
              padding: const EdgeInsets.only(left: 12),
              child: Row(
                children: [
                  Expanded(child: Text(assistantName(one.assistant))),
                  if (widget.browse case final browse?)
                    TextButton(
                      key: Key('ai-get-${one.assistant.name}'),
                      onPressed: () =>
                          browse(Uri.parse(_known[one.assistant]!.page)),
                      child: Text(
                        t.aiGet,
                        semanticsLabel:
                            '${t.aiGet} ${assistantName(one.assistant)}',
                      ),
                    ),
                ],
              ),
            ),
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 8, 12, 8),
          child: Text(t.guestAsks, style: small.copyWith(color: c.ink2)),
        ),
        if (_free)
          Align(
            alignment: AlignmentDirectional.centerStart,
            child: TextButton(
              key: const Key('guest-services'),
              onPressed: () => showDialog<void>(
                context: context,
                builder: (_) => GuestServices(widget.browse),
              ),
              child: Text(t.aiServices),
            ),
          ),
      ],
    );
    final yes = FilledButton(
      key: const Key('guest-agree'),
      onPressed: _busy || (chosen.isEmpty && !_free) ? null : _agree,
      child: Text(
        widget.first ? t.guestAgree : t.aiUse,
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
        Text(
          '${_free ? t.aiLeavesFree : t.aiLeaves} ${t.guestAdult}',
          style: small.copyWith(color: c.ink2),
        ),
        const SizedBox(height: 12),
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

  Widget _found(
    BuildContext context,
    AssistantView one,
    List<Assistant> chosen,
  ) {
    final t = AppLocalizations.of(context);
    final name = assistantName(one.assistant);
    final browser = one.assistant == Assistant.chatgpt ? widget.onSignIn : null;
    final signedOut =
        one.state == AssistantState.signedOut ||
        one.state == AssistantState.missing;
    final at = chosen.indexOf(one.assistant);
    return _Row(
      key: Key('ai-${one.assistant.name}'),
      number: at < 0 ? null : at + 1,
      name: name,
      about: switch (one.state) {
        AssistantState.checking => t.aiChecking,
        AssistantState.unclear => t.aiUnclear,
        AssistantState.missing => t.aiBrowser,
        AssistantState.signedOut =>
          _signing == one.assistant ? t.aiSigningIn : t.aiSignedOut,
        AssistantState.ready => switch (one.cost) {
          AssistantCost.plan => t.aiPlan,
          AssistantCost.perUse => t.aiPerUse,
          AssistantCost.unstated => t.aiAccount,
        },
      },
      warns:
          one.state == AssistantState.ready && one.cost == AssistantCost.perUse,
      onPressed: _usable(one) ? () => _press(one.assistant) : null,
      trailing: !signedOut
          ? null
          : TextButton(
              key: Key('ai-sign-in-${one.assistant.name}'),
              onPressed: browser ?? () => _signIn(one.assistant),
              child: Text(t.aiSignIn, semanticsLabel: '${t.aiSignIn} $name'),
            ),
    );
  }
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
  });
  final int? number;
  final String name, about;
  final bool warns;
  final VoidCallback? onPressed;
  final Widget? trailing;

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
