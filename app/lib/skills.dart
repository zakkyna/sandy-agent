/// The page that brings the skills of the other AI programs on this computer into
/// Sandy. All of them are chosen at first; one press takes them along.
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
  final Future<List<Skill>?> Function(List<String> names) onKeep;
  final VoidCallback onDone;

  @override
  State<SkillsPage> createState() => _SkillsPageState();
}

class _SkillsPageState extends State<SkillsPage> {
  /// Null until the person changed it.
  Set<String>? _changed;
  final _find = TextEditingController();
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _find.dispose();
    super.dispose();
  }

  Set<String> get _before => {
    for (final one in widget.skills ?? const <Skill>[])
      if (one.kept || (widget.first && !one.tooBig)) one.name,
  };

  Set<String> get _chosen => _changed ?? _before;

  void _set(Iterable<String> names, bool chosen) => setState(() {
    _error = null;
    _changed = chosen
        ? {..._chosen, ...names}
        : _chosen.difference(names.toSet());
  });

  Future<void> _keep() async {
    final t = AppLocalizations.of(context);
    final chosen = _chosen;
    setState(() {
      _busy = true;
      _error = null;
    });
    final now = await widget.onKeep(chosen.toList());
    if (!mounted) return;
    final kept = {
      for (final one in now ?? const <Skill>[])
        if (one.kept) one.name,
    };
    final missing = chosen.difference(kept);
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
    final can = [
      for (final one in shown)
        if (!one.tooBig) one.name,
    ];
    final count = can.where(chosen.contains).length;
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
                      itemCount: shown.length + 1,
                      separatorBuilder: (_, _) =>
                          Divider(height: 1, color: c.line),
                      itemBuilder: (context, at) => at == 0
                          ? _Row(
                              key: const Key('skill-all'),
                              name: t.skillAll,
                              about: null,
                              chosen: count == 0
                                  ? false
                                  : count == can.length
                                  ? true
                                  : null,
                              onPressed: can.isEmpty
                                  ? null
                                  : () => _set(can, count < can.length),
                            )
                          : _one(t, shown[at - 1], chosen),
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
                            ? t.skillTake(chosen.length)
                            : t.memoryKeep,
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

  Widget _one(AppLocalizations t, Skill one, Set<String> chosen) => _Row(
    key: Key('skill-${one.name}'),
    name: one.name,
    about: one.tooBig ? t.skillTooBig : one.about,
    chosen: chosen.contains(one.name),
    onPressed: one.tooBig
        ? null
        : () => _set([one.name], !chosen.contains(one.name)),
  );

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

/// One skill, or all of them. The whole row is the box to tick.
class _Row extends StatelessWidget {
  const _Row({
    super.key,
    required this.name,
    required this.about,
    required this.chosen,
    required this.onPressed,
  });
  final String name;
  final String? about;

  /// Null when only some of them are.
  final bool? chosen;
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
            padding: const EdgeInsets.fromLTRB(4, 8, 16, 8),
            child: Row(
              children: [
                Checkbox(
                  value: chosen,
                  tristate: chosen == null,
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
                      if (about != null)
                        Text(
                          about!,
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
