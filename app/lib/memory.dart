/// The page that brings what another assistant knows of the person into Sandy. One
/// press asks the programs on this computer. What the site of an assistant knows is
/// closed to them: its answer is pasted here. Above it stands what Sandy noted by
/// itself.
library;

import 'package:flutter/services.dart' show Clipboard, ClipboardData;
import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'l10n/app_localizations.dart';
import 'draft.dart' show LogoSettings;
import 'ports.dart' show ClipboardPort;
import 'sandy_logo.dart';
import 'theme.dart';

/// As many characters as the program takes, counted as it counts them.
const _most = 8000;

String _name(AppLocalizations t, MemorySource source) => switch (source) {
  MemorySource.chatgpt || MemorySource.chatgptApp => 'ChatGPT',
  MemorySource.claude || MemorySource.claudeApp => 'Claude',
  MemorySource.gemini || MemorySource.geminiApp => 'Gemini',
  MemorySource.other || MemorySource.chat => t.memoryOther,
};

/// Where the person asks it. The request is pasted there: Claude's page did not
/// take it from the address when tried on 28 December 2026.
Uri? _page(MemorySource source) => switch (source) {
  MemorySource.chatgpt => Uri.https('chatgpt.com', '/'),
  MemorySource.claude => Uri.https('claude.ai', '/new'),
  MemorySource.gemini => Uri.https('gemini.google.com', '/app'),
  _ => null,
};

/// With the corners of the filled ones.
final _edged = OutlinedButton.styleFrom(
  shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
);

class MemoryPage extends StatefulWidget {
  const MemoryPage({
    super.key,
    required this.kept,
    required this.first,
    required this.apps,
    required this.chosen,
    required this.recalls,
    required this.logo,
    required this.onAsk,
    required this.clipboard,
    required this.onKeep,
    required this.onForget,
    required this.onDone,
    this.browse,
  });

  /// What Sandy remembers now.
  final List<Memory> kept;

  /// Right after the AI was chosen, where it can also be left for later.
  final bool first;

  /// Those whose program is here and may answer.
  final List<MemorySource> apps;

  /// The AIs that Sandy uses, which are marked from the start.
  final List<Assistant> chosen;
  final List<Recall> recalls;
  final LogoSettings logo;

  /// Has the program of the source answer. Whether it was asked.
  final Future<bool> Function(MemorySource source, String ask) onAsk;
  final ClipboardPort clipboard;

  /// Whether the program took it. Empty words forget it.
  final Future<bool> Function(MemorySource source, String text) onKeep;

  /// Whether Sandy forgot the note with this id.
  final Future<bool> Function(String id) onForget;
  final VoidCallback onDone;
  final Future<void> Function(Uri address)? browse;

  @override
  State<MemoryPage> createState() => _MemoryPageState();
}

class _MemoryPageState extends State<MemoryPage> {
  /// The one whose words are open.
  MemorySource? _from;
  final _words = TextEditingController();
  bool _busy = false;
  String? _error;

  /// The message for the others: whether it is copied, and shown whole.
  bool _copied = false, _whole = false;

  /// Those to import, once the person changed what is marked from the start.
  Set<MemorySource>? _picked;

  /// Whether the sites are shown under the programs.
  bool _sites = false;

  /// The one whose answer is not copied yet.
  MemorySource? _missing;

  /// The last answer that was pasted, and whose it is.
  (MemorySource, String)? _last;

  @override
  void dispose() {
    _words.dispose();
    super.dispose();
  }

  String? _keptOf(MemorySource source) =>
      widget.kept.where((one) => one.source == source).firstOrNull?.text;

  /// What was tried is not marked again by itself.
  Set<MemorySource> get _marked =>
      _picked ??
      {
        for (final source in widget.apps)
          if (widget.chosen.contains(MemorySource.apps[source]) &&
              _keptOf(source) == null &&
              !widget.recalls.any((one) => one.source == source))
            source,
      };

  Future<void> _import() async {
    final t = AppLocalizations.of(context);
    final marked = _marked;
    setState(() {
      _busy = true;
      _error = null;
    });
    final asked = await Future.wait([
      for (final source in marked) widget.onAsk(source, t.memoryRequest),
    ]);
    if (!mounted) return;
    setState(() {
      _busy = false;
      _picked = null;
      if (asked.contains(false)) _error = t.memoryFailed;
    });
  }

  Future<void> _copy() async {
    final request = AppLocalizations.of(context).memoryRequest;
    await Clipboard.setData(ClipboardData(text: request));
    if (mounted) setState(() => _copied = true);
  }

  Future<void> _ask(MemorySource source) async {
    await _copy();
    final page = _page(source);
    if (page != null) await widget.browse?.call(page);
  }

  void _open(MemorySource source, String text, [String? error]) => setState(() {
    _from = source;
    _missing = null;
    _error = error;
    _words.text = text;
  });

  /// Pastes what [source] answered, from the list or on its own page.
  Future<void> _paste(MemorySource source) async {
    final t = AppLocalizations.of(context);
    final from = _from;
    final text = (await widget.clipboard.read())?.text?.trim() ?? '';
    if (!mounted || _from != from) return;
    // What Sandy itself put there, or the answer of another one, is still there.
    final old =
        text == t.memoryRequest.trim() ||
        _last != null && _last!.$1 != source && _last!.$2 == text;
    if (old && from == null) {
      setState(() => _missing = source);
    } else if (old || text.isEmpty) {
      // It can also be typed there, should Sandy not be let at the clipboard.
      _open(source, '', t.memoryNothing);
    } else {
      _last = (source, text);
      _open(source, text);
    }
  }

  Future<void> _keep(String text) async {
    final t = AppLocalizations.of(context);
    setState(() {
      _busy = true;
      _error = null;
    });
    final kept = await widget.onKeep(_from!, text);
    if (!mounted) return;
    setState(() {
      _busy = false;
      if (kept) {
        _from = null;
      } else {
        _error = t.answerNotSaved;
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final from = _from;
    final asked = [
      for (final one in widget.recalls)
        if (one.state == RecallState.working) one.source,
    ];
    return Column(
      key: const Key('memory'),
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: from != null
          ? _one(context, from)
          : asked.isNotEmpty
          ? _wait(context, asked)
          : _list(context),
    );
  }

  /// While they answer. It goes on when the person does.
  List<Widget> _wait(BuildContext context, List<MemorySource> asked) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final line = t.memoryAsking(
      asked.map((source) => _name(t, source)).join(', '),
    );
    final moving = Semantics(
      key: const Key('memory-wait'),
      liveRegion: true,
      label: '$line. ${t.aiWait}',
      excludeSemantics: true,
      child: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            SandyLogo(size: 168, settings: widget.logo, looking: true),
            const SizedBox(height: 28),
            Text(line, textAlign: TextAlign.center, style: text.titleLarge),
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
    return [
      if (widget.first)
        Expanded(child: Center(child: moving))
      else
        Flexible(child: moving),
      const SizedBox(height: 16),
      TextButton(
        key: const Key('memory-done'),
        onPressed: widget.onDone,
        child: Text(widget.first ? t.memoryLater : t.memoryClose),
      ),
    ];
  }

  Widget _heading(BuildContext context, String title, String about) {
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // Already large, so it need not double as well.
        MediaQuery.withClampedTextScaling(
          maxScaleFactor: 1.4,
          child: Semantics(
            header: true,
            child: Text(
              title,
              style: text.headlineSmall!.copyWith(height: 1.15),
            ),
          ),
        ),
        const SizedBox(height: 8),
        Text(about, style: text.bodyLarge!.copyWith(color: c.ink2)),
        const SizedBox(height: 16),
      ],
    );
  }

  List<Widget> _list(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final any = widget.kept.isNotEmpty;
    final notes = widget.kept.where((one) => one.id != null).toList();
    // One that was removed since still has what it told.
    final apps = [
      for (final source in MemorySource.apps.keys)
        if (widget.apps.contains(source) || _keptOf(source) != null) source,
    ];
    final told = apps.any((source) => _keptOf(source) != null);
    final marked = _marked;
    return [
      Flexible(
        child: SingleChildScrollView(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              if (notes.isNotEmpty) ...[
                _heading(context, t.memoryTitle, t.memoryNotes),
                for (final note in notes)
                  MemoryNote(
                    key: ValueKey(note.id),
                    note: note,
                    onForget: widget.onForget,
                    inList: true,
                  ),
                const SizedBox(height: 32),
              ],
              if (apps.isEmpty)
                _heading(context, t.memoryBring, t.memorySitesWhy)
              else ...[
                if (told)
                  _heading(context, t.memoryDone, t.memoryDoneWhy)
                else
                  _heading(context, t.memoryBring, t.memoryWhy),
                _card(c, [for (final source in apps) _app(context, source)]),
                if (_error != null)
                  Semantics(
                    liveRegion: true,
                    child: Padding(
                      padding: const EdgeInsets.only(top: 8),
                      child: Text(
                        _error!,
                        style: Theme.of(context).textTheme.bodyMedium!
                            .copyWith(color: c.error),
                      ),
                    ),
                  ),
                const SizedBox(height: 8),
                Semantics(
                  expanded: _sites,
                  child: TextButton.icon(
                    key: const Key('memory-sites'),
                    onPressed: () => setState(() => _sites = !_sites),
                    iconAlignment: IconAlignment.end,
                    icon: Icon(
                      _sites ? Icons.expand_less : Icons.expand_more,
                      size: 20,
                    ),
                    label: Text(t.memorySites),
                  ),
                ),
                if (_sites) ...[
                  const SizedBox(height: 8),
                  Text(
                    t.memorySitesWhy,
                    style: Theme.of(context).textTheme.bodyMedium!
                        .copyWith(color: c.ink2),
                  ),
                  const SizedBox(height: 12),
                ],
              ],
              if (apps.isEmpty || _sites) ...[
                _message(context, any || marked.isNotEmpty),
                const SizedBox(height: 16),
                _card(c, [
                  for (final source in MemorySource.brought)
                    _row(context, source),
                ]),
              ],
            ],
          ),
        ),
      ),
      const SizedBox(height: 16),
      if (marked.isNotEmpty) ...[
        FilledButton(
          key: const Key('memory-import'),
          onPressed: _busy ? null : _import,
          child: Text(t.memoryBringNow),
        ),
        const SizedBox(height: 4),
      ],
      if (marked.isNotEmpty || widget.first && !any)
        TextButton(
          key: const Key('memory-done'),
          onPressed: widget.onDone,
          child: Text(
            !widget.first
                ? t.memoryClose
                : any
                ? t.aiNext
                : t.memorySkip,
          ),
        )
      else
        FilledButton(
          key: const Key('memory-done'),
          onPressed: widget.onDone,
          child: Text(widget.first ? t.aiNext : t.memoryClose),
        ),
    ];
  }

  Widget _card(SandyColors c, List<Widget> rows) => Material(
    color: c.surface,
    clipBehavior: Clip.antiAlias,
    shape: RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(14),
      side: BorderSide(color: c.line),
    ),
    child: Column(
      children: [
        for (final (at, row) in rows.indexed) ...[
          if (at > 0) Divider(height: 1, color: c.line),
          row,
        ],
      ],
    ),
  );

  /// A program on this computer: marked to be asked, or what came of it.
  Widget _app(BuildContext context, MemorySource source) {
    if (_keptOf(source) != null) return _row(context, source);
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final name = _name(t, source), marked = _marked;
    final why = switch (widget.recalls
        .where((one) => one.source == source)
        .firstOrNull
        ?.state) {
      RecallState.nothing => t.memoryNone,
      RecallState.signedOut => t.memorySignedOut(name),
      RecallState.limit => t.memoryLimit(name),
      RecallState.failed => t.memoryFailed,
      RecallState.working || null => null,
    };
    return CheckboxListTile(
      key: Key('memory-app-${source.name}'),
      value: marked.contains(source),
      onChanged: _busy
          ? null
          : (on) => setState(
              () => _picked = on!
                  ? {...marked, source}
                  : marked.difference({source}),
            ),
      contentPadding: const EdgeInsets.symmetric(horizontal: 16),
      title: Text(name, style: text.titleMedium),
      subtitle: why == null
          ? null
          : Text(why, style: text.bodyMedium!.copyWith(color: c.ink2)),
    );
  }

  /// What the others are asked, with the button that copies it.
  Widget _message(BuildContext context, bool any) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final label = Text(_copied ? t.copiedAction : t.memoryCopy);
    final icon = Icon(_copied ? Icons.check : Icons.copy, size: 20);
    const key = Key('memory-copy');
    return Container(
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: c.surface,
        borderRadius: BorderRadius.circular(14),
        border: Border.all(color: c.line),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(
            t.memoryRequest,
            maxLines: _whole ? null : 3,
            overflow: _whole ? null : TextOverflow.ellipsis,
            style: text.bodyMedium!.copyWith(color: c.ink2),
          ),
          const SizedBox(height: 12),
          Wrap(
            spacing: 8,
            runSpacing: 4,
            children: [
              // The next thing to do is the only filled button.
              if (_copied || any)
                OutlinedButton.icon(
                  key: key,
                  style: _edged,
                  onPressed: _copy,
                  icon: icon,
                  label: label,
                )
              else
                FilledButton.icon(
                  key: key,
                  onPressed: _copy,
                  icon: icon,
                  label: label,
                ),
              TextButton(
                key: const Key('memory-whole'),
                style: TextButton.styleFrom(
                  padding: const EdgeInsets.symmetric(horizontal: 8),
                ),
                onPressed: () => setState(() => _whole = !_whole),
                child: Text(_whole ? t.showLess : t.showAll),
              ),
            ],
          ),
        ],
      ),
    );
  }

  Widget _row(BuildContext context, MemorySource source) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final name = _name(t, source), kept = _keptOf(source);
    final row = Container(
      width: double.infinity,
      constraints: const BoxConstraints(minHeight: 56),
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 4),
      alignment: Alignment.centerLeft,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Wrap(
            alignment: WrapAlignment.spaceBetween,
            crossAxisAlignment: WrapCrossAlignment.center,
            spacing: 12,
            children: [
              Text(name, style: text.titleMedium),
              Row(
                mainAxisSize: MainAxisSize.min,
                children: kept != null
                    ? [
                        Icon(Icons.check, size: 20, color: c.accent),
                        const SizedBox(width: 6),
                        Text(
                          t.memoryKept,
                          style: text.bodyMedium!.copyWith(color: c.ink2),
                        ),
                        const SizedBox(width: 6),
                        Icon(Icons.chevron_right, size: 20, color: c.muted),
                      ]
                    : [
                        if (_page(source) != null) ...[
                          TextButton(
                            key: Key('memory-go-${source.name}'),
                            onPressed: () => _ask(source),
                            child: Text(
                              t.memoryGo,
                              semanticsLabel: t.memoryOpen(name),
                            ),
                          ),
                          const SizedBox(width: 8),
                        ],
                        OutlinedButton(
                          key: Key('memory-put-${source.name}'),
                          style: _edged,
                          onPressed: () => _paste(source),
                          child: Text(
                            t.memoryPut,
                            semanticsLabel: '${t.memoryPaste}: $name',
                          ),
                        ),
                      ],
              ),
            ],
          ),
          if (_missing == source)
            Semantics(
              liveRegion: true,
              child: Padding(
                padding: const EdgeInsets.only(bottom: 8),
                child: Text(
                  t.memoryNothing,
                  style: text.bodyMedium!.copyWith(color: c.error),
                ),
              ),
            ),
        ],
      ),
    );
    if (kept == null) return row;
    return InkWell(
      key: Key('memory-${source.name}'),
      onTap: () => _open(source, kept),
      child: row,
    );
  }

  List<Widget> _one(BuildContext context, MemorySource from) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final name = _name(t, from), kept = _keptOf(from);
    final written = _words.text.trim();
    final many = written.runes.length > _most;
    OutlineInputBorder edge(Color color) => OutlineInputBorder(
      borderRadius: BorderRadius.circular(12),
      borderSide: BorderSide(color: color),
    );
    return [
      Flexible(
        child: SingleChildScrollView(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              _heading(context, t.memoryFrom(name), t.memoryRead),
              TextField(
                key: const Key('memory-words'),
                controller: _words,
                minLines: 6,
                maxLines: 12,
                readOnly: _busy,
                onChanged: (_) => setState(() => _error = null),
                style: text.bodyLarge,
                decoration: InputDecoration(
                  hintText: t.memoryHere,
                  enabledBorder: edge(c.line),
                  focusedBorder: edge(c.accent),
                  errorBorder: edge(c.error),
                  focusedErrorBorder: edge(c.error),
                  errorMaxLines: 3,
                  errorText: many
                      ? t.memoryTooLong(written.runes.length, _most)
                      : _error,
                ),
              ),
              if (kept != null) ...[
                const SizedBox(height: 4),
                Align(
                  alignment: Alignment.centerLeft,
                  child: TextButton.icon(
                    key: const Key('memory-forget'),
                    onPressed: _busy ? null : () => _keep(''),
                    icon: const Icon(Icons.delete_outline, size: 20),
                    label: Text(t.scheduleDelete),
                  ),
                ),
              ],
            ],
          ),
        ),
      ),
      const SizedBox(height: 12),
      Row(
        children: [
          TextButton(
            key: const Key('memory-back'),
            onPressed: _busy ? null : () => setState(() => _from = null),
            child: Text(t.memoryBack),
          ),
          const SizedBox(width: 8),
          Expanded(
            // The next thing to do is the only filled button.
            child: written.isEmpty
                ? FilledButton.icon(
                    key: const Key('memory-paste'),
                    onPressed: _busy ? null : () => _paste(from),
                    icon: const Icon(Icons.content_paste, size: 20),
                    label: Text(t.memoryPaste),
                  )
                : FilledButton(
                    key: const Key('memory-keep'),
                    onPressed: _busy || many ? null : () => _keep(written),
                    child: Text(t.memoryKeep),
                  ),
          ),
        ],
      ),
    ];
  }
}

/// One thing Sandy noted by itself, with the button that takes it back.
class MemoryNote extends StatefulWidget {
  const MemoryNote({
    super.key,
    required this.note,
    required this.onForget,
    this.inList = false,
  });

  final Memory note;
  final Future<bool> Function(String id)? onForget;

  /// On the page of all of them, which already says what they are.
  final bool inList;

  @override
  State<MemoryNote> createState() => _MemoryNoteState();
}

class _MemoryNoteState extends State<MemoryNote> {
  bool _busy = false, _failed = false;

  Future<void> _forget() async {
    setState(() {
      _busy = true;
      _failed = false;
    });
    final gone = await widget.onForget!(widget.note.id!);
    if (!mounted) return;
    setState(() {
      _busy = false;
      _failed = !gone;
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final note = widget.note;
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        if (!widget.inList) ...[
          Padding(
            padding: const EdgeInsets.only(top: 14),
            child: Icon(Icons.bookmark_outline, size: 20, color: c.accent),
          ),
          const SizedBox(width: 8),
        ],
        Expanded(
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 12),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text.rich(
                  TextSpan(
                    children: [
                      if (!widget.inList)
                        TextSpan(
                          text: '${t.memoryNoted} ',
                          style: TextStyle(color: c.ink2),
                        ),
                      TextSpan(text: note.text),
                    ],
                  ),
                  style: text.bodyMedium,
                ),
                if (_failed)
                  Semantics(
                    liveRegion: true,
                    child: Text(
                      t.answerNotSaved,
                      style: text.bodyMedium!.copyWith(color: c.error),
                    ),
                  ),
              ],
            ),
          ),
        ),
        const SizedBox(width: 8),
        TextButton(
          key: Key('forget-${note.id}'),
          // As high on every device, beside the first line of the words.
          style: TextButton.styleFrom(
            minimumSize: const Size(48, 48),
            visualDensity: VisualDensity.standard,
          ),
          onPressed: _busy || widget.onForget == null ? null : _forget,
          child: Text(
            t.memoryForget,
            semanticsLabel: '${t.memoryForget}: ${note.text}',
          ),
        ),
      ],
    );
  }
}
