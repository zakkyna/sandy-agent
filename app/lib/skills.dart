/// The page that brings the skills and plugins of the other AI programs on this
/// computer into Sandy. All of them are chosen at first; one press takes them along.
library;

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'l10n/app_localizations.dart';
import 'draft.dart' show LogoSettings;
import 'sandy_logo.dart';
import 'theme.dart';

/// As many as fit on the screen need no search.
const _few = 8;

class SkillsPage extends StatefulWidget {
  const SkillsPage({
    super.key,
    required this.skills,
    required this.first,
    required this.logo,
    required this.onKeep,
    required this.onDone,
  });

  /// Null while Sandy looks for them.
  final List<Skill>? skills;

  /// Right after the AI was chosen, where it can also be left for later.
  final bool first;
  final LogoSettings logo;

  /// Sandy has these from now on and no others. Null when it did not work.
  final Future<List<Skill>?> Function(List<Skill> chosen) onKeep;
  final VoidCallback onDone;

  @override
  State<SkillsPage> createState() => _SkillsPageState();
}

class _SkillsPageState extends State<SkillsPage> {
  /// Null until the person changed it.
  Set<String>? _changed;
  final _find = TextEditingController();

  /// The kinds the person opened or closed: true for plugins.
  final _open = <bool, bool>{};
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _find.dispose();
    super.dispose();
  }

  Set<String> get _before => {
    for (final one in widget.skills ?? const <Skill>[])
      if (one.kept || (widget.first && one.canCome)) one.id,
  };

  Set<String> get _chosen => _changed ?? _before;

  void _set(Iterable<String> ids, bool chosen) => setState(() {
    _error = null;
    _changed = chosen ? {..._chosen, ...ids} : _chosen.difference(ids.toSet());
  });

  Future<void> _keep() async {
    final t = AppLocalizations.of(context);
    final chosen = [
      for (final one in widget.skills!)
        if (_chosen.contains(one.id)) one,
    ];
    setState(() {
      _busy = true;
      _error = null;
    });
    final now = await widget.onKeep(chosen);
    if (!mounted) return;
    final kept = {
      for (final one in now ?? const <Skill>[])
        if (one.kept) one.id,
    };
    final missing = [
      for (final one in chosen)
        if (!kept.contains(one.id)) one.name,
    ];
    if (now != null && missing.isEmpty) return widget.onDone();
    setState(() {
      _busy = false;
      _error = now == null
          ? t.answerNotSaved
          : t.skillMissing(missing.join(', '));
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final all = widget.skills;
    if (all == null || _busy) {
      return _wait(context, all == null ? t.skillLooking : t.skillBusy);
    }
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final chosen = _chosen, words = _find.text.trim().toLowerCase();
    final shown = [
      for (final one in all)
        if ('${one.name} ${one.about}'.toLowerCase().contains(words)) one,
    ];
    final rows = <Widget>[
      for (final plugins in [true, false])
        ..._group(t, plugins, [
          for (final one in shown)
            if (one.isPlugin == plugins) one,
        ]),
    ];
    final ofPlugins = [
      for (final one in all)
        if (one.isPlugin && chosen.contains(one.id)) one,
    ].length;
    final changed =
        widget.first ||
        chosen.length != _before.length ||
        !chosen.containsAll(_before);
    OutlineInputBorder edge(Color color) => OutlineInputBorder(
      borderRadius: BorderRadius.circular(12),
      borderSide: BorderSide(color: color),
    );
    return Column(
      key: const Key('skills'),
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // Already large, so it need not double as well.
        MediaQuery.withClampedTextScaling(
          maxScaleFactor: 1.4,
          child: Semantics(
            header: true,
            child: Text(
              t.skillBring,
              style: text.headlineSmall!.copyWith(height: 1.15),
            ),
          ),
        ),
        const SizedBox(height: 8),
        Text(
          all.isEmpty ? t.skillNone : t.skillWhy,
          style: text.bodyLarge!.copyWith(color: c.ink2),
        ),
        const SizedBox(height: 16),
        if (all.length > _few) ...[
          TextField(
            key: const Key('skill-find'),
            controller: _find,
            onChanged: (_) => setState(() {}),
            decoration: InputDecoration(
              prefixIcon: const Icon(Icons.search, size: 20),
              hintText: t.skillFind,
              isDense: true,
              enabledBorder: edge(c.line),
              focusedBorder: edge(c.accent),
              suffixIcon: _find.text.isEmpty
                  ? null
                  : IconButton(
                      key: const Key('skill-find-clear'),
                      tooltip: t.findClear,
                      onPressed: () => setState(_find.clear),
                      icon: const Icon(Icons.close, size: 20),
                    ),
            ),
          ),
          const SizedBox(height: 12),
        ],
        if (all.isNotEmpty)
          Flexible(
            child: Material(
              color: c.surface,
              clipBehavior: Clip.antiAlias,
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(14),
                side: BorderSide(color: c.line),
              ),
              child: shown.isEmpty
                  ? Padding(
                      padding: const EdgeInsets.all(16),
                      child: Text(
                        t.skillNoMatch,
                        style: text.bodyMedium!.copyWith(color: c.ink2),
                      ),
                    )
                  : ListView.separated(
                      shrinkWrap: true,
                      itemCount: rows.length,
                      separatorBuilder: (_, _) =>
                          Divider(height: 1, color: c.line),
                      itemBuilder: (_, at) => rows[at],
                    ),
            ),
          ),
        if (_error != null) ...[
          const SizedBox(height: 12),
          Semantics(
            liveRegion: true,
            child: Text(
              _error!,
              key: const Key('skill-error'),
              style: text.bodyMedium!.copyWith(color: c.error),
            ),
          ),
        ],
        const SizedBox(height: 16),
        Row(
          children: [
            if (changed && all.isNotEmpty) ...[
              TextButton(
                key: const Key('skill-skip'),
                onPressed: widget.onDone,
                child: Text(widget.first ? t.memorySkip : t.cancel),
              ),
              const SizedBox(width: 8),
            ],
            Expanded(
              child: changed && all.isNotEmpty
                  ? FilledButton(
                      key: const Key('skill-keep'),
                      onPressed: widget.first && chosen.isEmpty ? null : _keep,
                      child: Text(
                        widget.first
                            ? _take(t, ofPlugins, chosen.length - ofPlugins)
                            : t.memoryKeep,
                        textAlign: TextAlign.center,
                      ),
                    )
                  : FilledButton(
                      key: const Key('skill-done'),
                      onPressed: widget.onDone,
                      child: Text(t.memoryClose),
                    ),
            ),
          ],
        ),
      ],
    );
  }

  String _take(AppLocalizations t, int plugins, int skills) => plugins == 0
      ? t.skillTake(skills)
      : skills == 0
      ? t.pluginTake(plugins)
      : t.bothTake(t.pluginCount(plugins), t.skillCount(skills));

  /// The line for all of one kind, and those of it when it is open. With both kinds
  /// they are closed at first, so that both can be seen.
  List<Widget> _group(AppLocalizations t, bool plugins, List<Skill> shown) {
    if (shown.isEmpty) return const [];
    final both = {for (final one in widget.skills!) one.isPlugin}.length == 2;
    final open = _find.text.trim().isNotEmpty || (_open[plugins] ?? !both);
    final chosen = _chosen;
    final can = [
      for (final one in shown)
        if (one.canCome) one.id,
    ];
    final count = can.where(chosen.contains).length;
    return [
      _Group(
        kind: plugins ? 'plugin' : 'skill',
        name: plugins ? t.pluginAll : t.skillAll,
        count: count,
        holds: shown.map((one) => one.name).join(', '),
        open: open,
        chosen: count == 0
            ? false
            : count == can.length
            ? true
            : null,
        onChosen: can.isEmpty ? null : () => _set(can, count < can.length),
        onOpen: () => setState(() => _open[plugins] = !open),
      ),
      if (open)
        for (final one in shown)
          _Row(
            key: Key(one.id),
            name: one.name,
            about: one.tooBig
                ? t.skillTooBig
                : !one.canCome
                ? t.pluginEmpty
                : one.isPlugin
                ? [
                    if (one.holds != 0) t.skillCount(one.holds!),
                    if (one.services.isNotEmpty)
                      one.services.map(serviceName).join(', ')
                    else if (one.connects)
                      t.pluginAlone,
                  ].join(', ')
                : one.about,
            chosen: chosen.contains(one.id),
            onPressed: one.canCome
                ? () => _set([one.id], !chosen.contains(one.id))
                : null,
          ),
    ];
  }

  Widget _wait(BuildContext context, String line) {
    final moving = Semantics(
      key: const Key('skill-wait'),
      liveRegion: true,
      label: line,
      excludeSemantics: true,
      child: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            SandyLogo(size: 168, settings: widget.logo, looking: true),
            const SizedBox(height: 28),
            Text(
              line,
              textAlign: TextAlign.center,
              style: Theme.of(context).textTheme.titleLarge,
            ),
          ],
        ),
      ),
    );
    return widget.first ? Center(child: moving) : moving;
  }
}

/// All of one kind: the box is for all of them, the rest shows them.
class _Group extends StatelessWidget {
  const _Group({
    required this.kind,
    required this.name,
    required this.count,
    required this.holds,
    required this.open,
    required this.chosen,
    required this.onChosen,
    required this.onOpen,
  });
  final String kind, name, holds;
  final int count;
  final bool open;

  /// Null when only some of them are.
  final bool? chosen;
  final VoidCallback? onChosen;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    return Padding(
      padding: const EdgeInsets.only(left: 4),
      child: Row(
        children: [
          Checkbox(
            key: Key('$kind-all'),
            semanticLabel: name,
            value: chosen,
            tristate: chosen == null,
            onChanged: onChosen == null ? null : (_) => onChosen!(),
          ),
          Expanded(
            child: Semantics(
              button: true,
              expanded: open,
              child: InkWell(
                key: Key('$kind-open'),
                onTap: onOpen,
                child: ConstrainedBox(
                  constraints: const BoxConstraints(minHeight: 64),
                  child: Padding(
                    padding: const EdgeInsets.fromLTRB(4, 8, 16, 8),
                    child: Row(
                      children: [
                        Expanded(
                          child: Column(
                            mainAxisSize: MainAxisSize.min,
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(name, style: text.titleMedium),
                              if (!open)
                                Text(
                                  holds,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: text.bodySmall!.copyWith(
                                    color: c.muted,
                                  ),
                                ),
                            ],
                          ),
                        ),
                        const SizedBox(width: 12),
                        Text(
                          '$count',
                          style: text.titleMedium!.copyWith(color: c.ink2),
                        ),
                        const SizedBox(width: 8),
                        Icon(
                          open ? Icons.expand_less : Icons.expand_more,
                          size: 20,
                          color: c.ink2,
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// One of them. The whole row is the box to tick.
class _Row extends StatelessWidget {
  const _Row({
    super.key,
    required this.name,
    required this.about,
    required this.chosen,
    required this.onPressed,
  });
  final String name;
  final String about;
  final bool chosen;
  final VoidCallback? onPressed;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final can = onPressed != null;
    return MergeSemantics(
      child: InkWell(
        onTap: onPressed,
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 56),
          child: Padding(
            padding: const EdgeInsets.fromLTRB(28, 8, 16, 8),
            child: Row(
              children: [
                Checkbox(
                  value: chosen,
                  onChanged: can ? (_) => onPressed!() : null,
                ),
                const SizedBox(width: 4),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(
                        name,
                        style: text.labelLarge!.copyWith(
                          color: can ? c.ink : c.ink2,
                        ),
                      ),
                      Text(
                        about,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: text.bodySmall!.copyWith(color: c.muted),
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
