/// The page that brings what another assistant knows of the person into Sandy. One
/// press asks the programs on this computer. What the site of an assistant knows is
/// closed to them: its answer is pasted here. Above it stands what Sandy noted by
/// itself.
library;

import 'package:flutter/services.dart' show Clipboard, ClipboardData;
import 'package:material_ui/material_ui.dart';

import 'chat.dart' show listed;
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

  /// The steps for what only the site of an AI knows.
  bool _sites = false;

  /// The question for a site: whether it is copied, and shown whole.
  bool _copied = false, _whole = false;

  /// The site that was opened last, whose answer comes next.
  MemorySource? _opened;

  /// Its answer is not copied yet.
  bool _missing = false;

  /// The last answer that was pasted, and whose it is.
  (MemorySource, String)? _last;

  @override
  void dispose() {
    _words.dispose();
    super.dispose();
  }

  String? _keptOf(MemorySource source) =>
      widget.kept.where((one) => one.source == source).firstOrNull?.text;

  RecallState? _stateOf(MemorySource source) =>
      widget.recalls.where((one) => one.source == source).firstOrNull?.state;

  /// The programs that are asked with the one button: those the person chose, or
  /// else all that are here.
  List<MemorySource> get _open {
    final open = widget.apps.where((one) => _keptOf(one) == null);
    final chosen = open.where(
      (one) => widget.chosen.contains(MemorySource.apps[one]),
    );
    return (widget.first && chosen.isNotEmpty ? chosen : open).toList();
  }

  String _names(AppLocalizations t, Iterable<MemorySource> sources) =>
      listed(t, [for (final source in sources) _name(t, source)]);

  Future<void> _import(List<MemorySource> sources) async {
    final t = AppLocalizations.of(context);
    setState(() {
      _busy = true;
      _error = null;
    });
    final asked = await Future.wait([
      for (final source in sources) widget.onAsk(source, t.memoryRequest),
    ]);
    if (!mounted) return;
    setState(() {
      _busy = false;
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
    if (mounted) setState(() => _opened = source);
    await widget.browse?.call(_page(source)!);
  }

  void _show(MemorySource source, String text, [String? error]) => setState(() {
    _from = source;
    _missing = false;
    _error = error;
    _words.text = text;
  });

  /// Pastes what [source] answered, from the steps or on its own page.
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
      setState(() => _missing = true);
    } else if (old || text.isEmpty) {
      // It can also be typed there, should Sandy not be let at the clipboard.
      _show(source, '', t.memoryNothing);
    } else {
      _last = (source, text);
      _show(source, text);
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
        _opened = null;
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
    final told = MemorySource.apps.keys.any((one) => _keptOf(one) != null);
    // Without a program to ask, only the sites are left.
    final sites = _sites || widget.first && widget.apps.isEmpty && !told;
    return Column(
      key: const Key('memory'),
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: from != null
          ? _one(context, from)
          : asked.isNotEmpty
          ? _wait(context, asked)
          : sites
          ? _steps(context)
          : widget.first
          ? _meet(context, told)
          : _list(context),
    );
  }

  /// Sandy itself with one thing to read and one to press: the same place while it
  /// asks for leave, waits and has the answer.
  Widget _scene(
    BuildContext context, {
    required String title,
    required String about,
    Widget? more,
    required List<Widget> buttons,
    bool waiting = false,
    bool told = false,
  }) {
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final scene = SingleChildScrollView(
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 440),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Center(
                child: SandyLogo(
                  size: 144,
                  settings: widget.logo,
                  looking: waiting,
                  // It smiles once when the answer is there.
                  working: waiting ? 'memory' : null,
                  finished: told ? 'memory' : null,
                ),
              ),
              const SizedBox(height: 24),
              // Already large, so it need not double as well.
              MediaQuery.withClampedTextScaling(
                maxScaleFactor: 1.4,
                child: Semantics(
                  header: true,
                  liveRegion: true,
                  child: Text(
                    title,
                    textAlign: TextAlign.center,
                    style: text.headlineSmall!.copyWith(height: 1.15),
                  ),
                ),
              ),
              const SizedBox(height: 8),
              Text(
                about,
                textAlign: TextAlign.center,
                style: text.bodyLarge!.copyWith(color: c.ink2),
              ),
              if (more != null) ...[const SizedBox(height: 24), more],
              const SizedBox(height: 24),
              for (final (at, button) in buttons.indexed) ...[
                if (at > 0) const SizedBox(height: 4),
                button,
              ],
            ],
          ),
        ),
      ),
    );
    return widget.first
        ? Expanded(child: Center(child: scene))
        : Flexible(child: scene);
  }

  /// The one page after the AI was chosen: may Sandy ask, and what came of it.
  List<Widget> _meet(BuildContext context, bool told) {
    final t = AppLocalizations.of(context);
    final open = _open;
    final tried = open.where((one) => _stateOf(one) != null).toList();
    if (!told && tried.isEmpty) {
      return [
        _scene(
          context,
          title: t.memoryMeet,
          about: t.memoryMeetFrom(_names(t, open)),
          more: _said(context),
          buttons: [
            _bring(t.memoryTake, open),
            TextButton(
              key: const Key('memory-done'),
              onPressed: widget.onDone,
              child: Text(t.memorySkip),
            ),
          ],
        ),
      ];
    }
    final again = tried
        .where((one) => _stateOf(one) == RecallState.failed)
        .toList();
    return [
      _scene(
        context,
        told: told,
        title: told ? t.memoryDone : t.memoryEmpty,
        about: told ? t.memoryDoneWhy : t.memoryEmptyWhy,
        more: _results(context),
        buttons: [
          if (!told && again.isNotEmpty)
            FilledButton(
              key: const Key('memory-import'),
              onPressed: _busy ? null : () => _import(again),
              child: Text(t.retry),
            )
          else
            FilledButton(
              key: const Key('memory-done'),
              onPressed: widget.onDone,
              child: Text(t.aiNext),
            ),
          if (!told && again.isNotEmpty)
            TextButton(
              key: const Key('memory-done'),
              onPressed: widget.onDone,
              child: Text(t.memorySkip),
            )
          else if (!told)
            _toSites(t),
        ],
      ),
    ];
  }

  Widget _bring(String label, List<MemorySource> open) => FilledButton(
    key: const Key('memory-import'),
    onPressed: _busy ? null : () => _import(open),
    // The names take two lines on a phone.
    child: Padding(
      padding: const EdgeInsets.symmetric(vertical: 8),
      child: Text(label, textAlign: TextAlign.center),
    ),
  );

  Widget _toSites(AppLocalizations t) => TextButton(
    key: const Key('memory-sites'),
    onPressed: () => setState(() => _sites = true),
    child: Text(t.memorySites),
  );

  /// While they answer. The person need not wait for it.
  List<Widget> _wait(BuildContext context, List<MemorySource> asked) {
    final t = AppLocalizations.of(context);
    return [
      _scene(
        context,
        waiting: true,
        title: t.memoryAsking(_names(t, asked)),
        about: t.memoryAskingWhy,
        buttons: [
          TextButton(
            key: const Key('memory-done'),
            onPressed: widget.onDone,
            child: Text(widget.first ? t.memoryLater : t.memoryClose),
          ),
        ],
      ),
    ];
  }

  Widget? _said(BuildContext context) => _error == null
      ? null
      : Semantics(
          liveRegion: true,
          child: Text(
            _error!,
            style: Theme.of(context).textTheme.bodyMedium!
                .copyWith(color: SandyColors.of(context).error),
          ),
        );

  Widget _heading(BuildContext context, String title, String? about) {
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
        if (about != null) ...[
          const SizedBox(height: 8),
          Text(about, style: text.bodyLarge!.copyWith(color: c.ink2)),
        ],
        const SizedBox(height: 16),
      ],
    );
  }

  /// What came of each: the words to read, or why there are none.
  Widget? _results(BuildContext context) {
    final t = AppLocalizations.of(context), c = SandyColors.of(context);
    final rows = [
      for (final source in MemorySource.values)
        if (source != MemorySource.chat)
          if (_keptOf(source) case final kept?)
            _result(context, source, kept, null)
          else if (switch (_stateOf(source)) {
                RecallState.nothing => t.memoryNone,
                RecallState.signedOut => t.memorySignedOut,
                RecallState.limit => t.memoryLimit,
                RecallState.failed => t.memoryFailed,
                RecallState.working || null => null,
              }
              case final why?)
            _result(context, source, null, why),
    ];
    if (rows.isEmpty) return null;
    return Material(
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
  }

  Widget _result(
    BuildContext context,
    MemorySource source,
    String? kept,
    String? why,
  ) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final quiet = text.bodyMedium!.copyWith(color: c.ink2);
    final row = Container(
      width: double.infinity,
      constraints: const BoxConstraints(minHeight: 56),
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
      alignment: Alignment.centerLeft,
      child: Row(
        children: [
          Icon(
            kept != null ? Icons.check : Icons.remove,
            size: 20,
            color: kept != null ? c.accent : c.muted,
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(_name(t, source), style: text.titleMedium),
                if (why != null) Text(why, style: quiet),
              ],
            ),
          ),
          if (kept != null) ...[
            const SizedBox(width: 12),
            Text(t.showQuestion, style: quiet),
            const SizedBox(width: 4),
            Icon(Icons.chevron_right, size: 20, color: c.muted),
          ],
        ],
      ),
    );
    if (kept == null) return row;
    return InkWell(
      key: Key('memory-${source.name}'),
      onTap: () => _show(source, kept),
      child: row,
    );
  }

  /// All of it, from the menu.
  List<Widget> _list(BuildContext context) {
    final t = AppLocalizations.of(context);
    final notes = widget.kept.where((one) => one.id != null).toList();
    final results = _results(context), said = _said(context);
    final open = _open;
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
              _heading(context, t.memoryBring, null),
              if (results != null) ...[results, const SizedBox(height: 16)],
              if (said != null) ...[said, const SizedBox(height: 16)],
              if (open.isNotEmpty) ...[
                _bring(t.memoryBringNow(_names(t, open)), open),
                const SizedBox(height: 4),
              ],
              _toSites(t),
            ],
          ),
        ),
      ),
      const SizedBox(height: 16),
      _leave(t, main: open.isEmpty),
    ];
  }

  /// The button that goes on, filled when nothing else is to be pressed.
  Widget _leave(AppLocalizations t, {required bool main}) {
    const key = Key('memory-done');
    final any = widget.kept.isNotEmpty;
    final label = Text(
      !widget.first
          ? t.memoryClose
          : any
          ? t.aiNext
          : t.memorySkip,
    );
    return main
        ? FilledButton(key: key, onPressed: widget.onDone, child: label)
        : TextButton(key: key, onPressed: widget.onDone, child: label);
  }

  /// What the site of an AI knows is closed to Sandy: three steps for the person.
  List<Widget> _steps(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context), text = Theme.of(context).textTheme;
    final results = _results(context), opened = _opened;
    final brought = MemorySource.brought.any((one) => _keptOf(one) != null);
    Widget step(int number, String what, List<Widget> how) => Padding(
      padding: const EdgeInsets.only(bottom: 24),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 32,
            child: Text(
              '$number',
              style: text.titleLarge!.copyWith(color: c.accent),
            ),
          ),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(what, style: text.titleMedium),
                const SizedBox(height: 8),
                ...how,
              ],
            ),
          ),
        ],
      ),
    );
    // The next thing to do is the only filled button.
    Widget button(String key, bool next, String label, VoidCallback onPressed) {
      final words = Text(label);
      return next
          ? FilledButton(key: Key(key), onPressed: onPressed, child: words)
          : OutlinedButton(
              key: Key(key),
              style: _edged,
              onPressed: onPressed,
              child: words,
            );
    }

    return [
      Flexible(
        child: SingleChildScrollView(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              _heading(context, t.memoryMeet, t.memoryMeetWhy),
              step(1, t.memoryStepCopy, [
                Text(
                  t.memoryRequest,
                  maxLines: _whole ? null : 2,
                  overflow: _whole ? null : TextOverflow.ellipsis,
                  style: text.bodyMedium!.copyWith(color: c.ink2),
                ),
                const SizedBox(height: 8),
                Wrap(
                  spacing: 8,
                  runSpacing: 4,
                  children: [
                    button(
                      'memory-copy',
                      !_copied && !brought,
                      _copied ? t.copiedAction : t.copyAction,
                      _copy,
                    ),
                    TextButton(
                      key: const Key('memory-whole'),
                      onPressed: () => setState(() => _whole = !_whole),
                      child: Text(_whole ? t.showLess : t.showAll),
                    ),
                  ],
                ),
              ]),
              step(2, t.memoryStepSend, [
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    for (final source in MemorySource.brought)
                      if (_page(source) != null)
                        button(
                          'memory-go-${source.name}',
                          false,
                          _name(t, source),
                          () => _ask(source),
                        ),
                  ],
                ),
              ]),
              step(3, t.memoryStepPaste, [
                button(
                  'memory-put',
                  opened != null,
                  t.memoryPut,
                  () => _paste(opened ?? MemorySource.other),
                ),
                if (_missing)
                  Semantics(
                    liveRegion: true,
                    child: Padding(
                      padding: const EdgeInsets.only(top: 8),
                      child: Text(
                        t.memoryNothing,
                        style: text.bodyMedium!.copyWith(color: c.error),
                      ),
                    ),
                  ),
              ]),
              ?results,
            ],
          ),
        ),
      ),
      const SizedBox(height: 16),
      if (_sites)
        TextButton(
          key: const Key('memory-steps-back'),
          onPressed: () => setState(() => _sites = false),
          child: Text(t.memoryBack),
        ),
      if (!_sites || brought) _leave(t, main: brought),
    ];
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
