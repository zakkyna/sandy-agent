/// The page that finds earlier requests and their files by any of their words.
library;

import 'dart:async';
import 'dart:convert';

import 'package:flutter/semantics.dart';
import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

import 'chat.dart';
import 'client.dart';
import 'draft.dart';
import 'l10n/app_localizations.dart';
import 'plus.dart';
import 'theme.dart';

/// A found file as it goes along with the next request to [computer], which has
/// it already.
Ref foundRef(FoundFile file, String computer) => switch (file.digest) {
  null => Ref.reference('result', file.id, file.version, file.name),
  final digest => Ref(
    kind: 'attachment',
    id: file.id,
    version: file.version,
    label: file.name,
    digest: digest,
    state: 'available',
    size: file.size,
    extra: {'computer': computer},
  ),
};

class FindPage extends StatefulWidget {
  const FindPage({
    super.key,
    required this.host,
    required this.onShow,
    required this.onOpen,
    required this.onUse,
    required this.chat,
    required this.onForget,
    this.hasBackups = false,
  });
  final HostClient host;

  /// Shows a request where it stands in the chat.
  final ValueChanged<FoundHit> onShow;
  final void Function(FoundHit hit, FoundFile file) onOpen;

  /// Puts a file beside the next request.
  final ValueChanged<FoundFile> onUse;
  final Chat chat;
  final Future<HostReply> Function(FoundHit hit) onForget;
  final bool hasBackups;

  @override
  State<FindPage> createState() => _FindPageState();
}

class _FindPageState extends State<FindPage> {
  static const _filesShown = 5;
  final _field = TextEditingController();
  Timer? _wait;

  /// Counts the questions, so that a late answer to an earlier one is left.
  var _asked = 0;

  /// What was found, and for which words. Null until the program has said.
  List<FoundHit>? _hits;
  var _words = '';
  var _more = false, _all = true, _deleted = false;

  /// Asks again what got no answer.
  VoidCallback? _again;

  /// The requests that show all of their files.
  final _whole = <String>{};

  @override
  void initState() {
    super.initState();
    _search('');
  }

  @override
  void dispose() {
    _wait?.cancel();
    _field.dispose();
    super.dispose();
  }

  /// As much of what was typed as the program takes: 16 words, 256 bytes.
  static String _limited(String typed) {
    var words = typed.trim().split(RegExp(r'\s+')).take(16).join(' ');
    while (utf8.encode(words).length > 256) {
      words = String.fromCharCodes(words.runes.take(words.runes.length - 1));
    }
    return words.trim();
  }

  void _typed() {
    _wait?.cancel();
    _deleted = false;
    _wait = Timer(
      const Duration(milliseconds: 200),
      () => _search(_limited(_field.text)),
    );
    // The button that empties the box comes and goes.
    setState(() {});
  }

  /// Older ones than [after] are put below what is shown.
  Future<void> _search(String words, {String? after}) async {
    final asked = ++_asked;
    HostReply reply;
    try {
      reply = await widget.host.exchange(findRequests(words, after));
    } on Exception {
      reply = const UnreachableReply();
    }
    if (!mounted || asked != _asked) return;
    if (reply is! FoundReply) {
      setState(() {
        if (after == null) _hits = null;
        _again = () => _search(words, after: after);
      });
      return;
    }
    final found = reply;
    final hits = [if (after != null) ..._hits!, ...found.hits];
    setState(() {
      _hits = hits;
      _words = words;
      _more = found.more;
      _all = found.all;
      _again = null;
    });
    SemanticsService.sendAnnouncement(
      View.of(context),
      AppLocalizations.of(context).findCount(hits.length),
      Directionality.of(context),
    );
  }

  /// [text] with the words that were looked for in bold.
  TextSpan _marked(String text) {
    if (_words.isEmpty) return TextSpan(text: text);
    final spans = <TextSpan>[];
    text.splitMapJoin(
      RegExp(
        _words.split(' ').map(RegExp.escape).join('|'),
        caseSensitive: false,
        unicode: true,
      ),
      onMatch: (match) {
        spans.add(
          TextSpan(
            text: match[0],
            style: const TextStyle(fontWeight: FontWeight.w600),
          ),
        );
        return '';
      },
      onNonMatch: (rest) {
        spans.add(TextSpan(text: rest));
        return '';
      },
    );
    return TextSpan(children: spans);
  }

  /// [button] stands under [what] where large letters leave no room beside it.
  Widget _beside(BuildContext context, Widget what, Widget button) {
    final room =
        MediaQuery.sizeOf(context).width /
        MediaQuery.textScalerOf(context).scale(1);
    return room < 300
        ? Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [what, button],
          )
        : Row(
            children: [
              Expanded(child: what),
              const SizedBox(width: 8),
              button,
            ],
          );
  }

  Widget _file(BuildContext context, FoundHit hit, FoundFile file) {
    final t = AppLocalizations.of(context), c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final made = file.made;
    final origin = made == null ? t.findGiven : t.findMade;
    return _beside(
      context,
      Semantics(
        button: true,
        label: t.findOpenFile(file.name, origin),
        excludeSemantics: true,
        onTap: () => widget.onOpen(hit, file),
        child: InkWell(
          onTap: () => widget.onOpen(hit, file),
          borderRadius: BorderRadius.circular(10),
          child: Padding(
            padding: const EdgeInsets.symmetric(vertical: 6),
            child: Row(
              children: [
                FileSheet(name: file.name),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text.rich(
                        _marked(file.name),
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: text.bodyMedium!.copyWith(color: c.accent),
                      ),
                      Text(
                        [
                          origin,
                          if (made != null && made.version > 1)
                            t.versionNumber(made.version),
                          if (made?.pages case final pages?) t.pageCount(pages),
                        ].join(', '),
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
      TextButton(
        onPressed: () {
          Navigator.pop(context);
          widget.onUse(file);
        },
        child: Text(t.findUse),
      ),
    );
  }

  Widget _hit(BuildContext context, FoundHit hit) {
    final t = AppLocalizations.of(context), c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final files = _whole.contains(hit.messageId)
        ? hit.files
        : hit.files.take(_filesShown);
    final left = hit.files.length - files.length;
    final date = DateFormat.yMMMMd(t.localeName)
        .format(DateTime.fromMillisecondsSinceEpoch(hit.at));
    return Container(
      decoration: BoxDecoration(
        border: Border(bottom: BorderSide(color: c.line)),
      ),
      padding: const EdgeInsets.symmetric(vertical: 12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          _beside(
            context,
            Text(
              [
                if (hit.by == FoundBy.sandy) t.findAnswer,
                if (hit.by == FoundBy.file && hit.name == null) t.findInside,
                date,
              ].join(', '),
              style: text.bodySmall!.copyWith(color: c.muted),
            ),
            TextButton(
              onPressed: () {
                Navigator.pop(context);
                widget.onShow(hit);
              },
              child: Text(t.findShow),
            ),
          ),
          // The name that was found stands below with its file.
          if (hit.name == null || !files.any((file) => file.name == hit.name))
            Padding(
              padding: const EdgeInsets.only(bottom: 4),
              child: Text.rich(
                _marked(hit.snippet),
                maxLines: 3,
                overflow: TextOverflow.ellipsis,
              ),
            ),
          for (final file in files) _file(context, hit, file),
          if (left > 0)
            TextButton(
              onPressed: () => setState(() => _whole.add(hit.messageId)),
              child: Text(t.moreFiles(left)),
            ),
          TextButton(
            key: Key('forget-${hit.messageId}'),
            onPressed: () => _confirm(hit),
            child: Text(t.forgetAction),
          ),
        ],
      ),
    );
  }

  Future<void> _confirm(FoundHit hit) async {
    final turn = widget.chat.turns
        .where((t) => t.messageId == hit.messageId)
        .firstOrNull;
    // A run that waits can outlive its schedule, so the turns count as well.
    final hasSchedule =
        widget.chat.schedules.any((s) => s.messageId == hit.messageId) ||
        widget.chat.turns.any(
          (t) =>
              t.clock?.origin == hit.messageId &&
              t.work?.state != 'finished' &&
              t.work?.state != 'stopped',
        );
    final deleted = await showDialog<bool>(
      context: context,
      builder: (_) => _ForgetDialog(
        hit: hit,
        words: turn == null
            ? hit.snippet
            : said(turn).spelled((ref) => ref.label).text.trim(),
        hasAnswer:
            turn?.reply != null ||
            (turn?.work?.steps.isNotEmpty ?? false) ||
            (widget.chat.steps[hit.messageId]?.isNotEmpty ?? false),
        hasSchedule: hasSchedule,
        hasWay: widget.chat.ways.any(
          (way) => way.kept && way.messageId == hit.messageId,
        ),
        hasBackups: widget.hasBackups,
        onForget: widget.onForget,
      ),
    );
    if (!mounted || deleted != true) return;
    setState(() {
      _hits = [
        for (final other in _hits!)
          if (other.messageId != hit.messageId) other,
      ];
      _deleted = true;
    });
    if (hasSchedule || _hits!.isEmpty) await _search(_words);
  }

  Widget _head(BuildContext context) {
    final t = AppLocalizations.of(context), c = SandyColors.of(context);
    OutlineInputBorder edge(Color color) => OutlineInputBorder(
      borderRadius: BorderRadius.circular(10),
      borderSide: BorderSide(color: color),
    );
    return Padding(
      padding: const EdgeInsetsDirectional.fromSTEB(24, 12, 12, 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Semantics(
                  header: true,
                  child: Text(
                    t.findTitle,
                    style: Theme.of(context).textTheme.titleLarge,
                  ),
                ),
              ),
              const CloseButton(),
            ],
          ),
          const SizedBox(height: 4),
          Padding(
            padding: const EdgeInsetsDirectional.only(end: 12),
            child: TextField(
              key: const Key('find-words'),
              controller: _field,
              autofocus: true,
              onChanged: (_) => _typed(),
              decoration: InputDecoration(
                prefixIcon: const Icon(Icons.search, size: 20),
                hintText: t.findHint,
                isDense: true,
                enabledBorder: edge(c.line),
                focusedBorder: edge(c.accent),
                suffixIcon: _field.text.isEmpty
                    ? null
                    : IconButton(
                        tooltip: t.findClear,
                        onPressed: () {
                          _field.clear();
                          _typed();
                        },
                        icon: const Icon(Icons.close, size: 20),
                      ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context), c = SandyColors.of(context);
    final muted = Theme.of(context).textTheme.bodySmall!
        .copyWith(color: c.muted);
    final size = MediaQuery.sizeOf(context);
    final wide = size.width >= 600;
    final hits = _hits;
    Widget line(String words, [TextStyle? style]) => Padding(
      padding: const EdgeInsets.symmetric(vertical: 8),
      child: Text(words, style: style),
    );
    Widget press(String words, VoidCallback run) => Align(
      alignment: AlignmentDirectional.centerStart,
      child: TextButton(onPressed: run, child: Text(words)),
    );
    return Dialog(
      insetPadding: wide ? const EdgeInsets.all(24) : EdgeInsets.zero,
      shape: wide ? null : const RoundedRectangleBorder(),
      clipBehavior: Clip.antiAlias,
      child: SizedBox(
        width: 640,
        height: wide ? 640 : double.infinity,
        child: SafeArea(
          child: CustomScrollView(
            slivers: [
              // The box stays while the list under it is scrolled.
              PinnedHeaderSliver(
                child: ColoredBox(color: c.raised, child: _head(context)),
              ),
              SliverPadding(
                padding: const EdgeInsets.fromLTRB(24, 0, 24, 24),
                sliver: SliverList.list(
                  children: [
                    if (_deleted)
                      Semantics(liveRegion: true, child: line(t.forgetDone)),
                    line(t.findScope, muted),
                    if (hits != null && hits.isEmpty && !_deleted)
                      line(_words.isEmpty ? t.findEmpty : t.findNone),
                    if (hits != null && hits.isNotEmpty && _words.isEmpty)
                      line(t.findFiles),
                    if (hits != null && hits.isNotEmpty && !_all)
                      line(t.findClosest),
                    for (final hit in hits ?? <FoundHit>[]) _hit(context, hit),
                    if (_again case final again?) ...[
                      line(t.findError),
                      press(t.retry, again),
                    ] else if (_more)
                      press(
                        t.findOlder,
                        () => _search(_words, after: hits!.last.messageId),
                      ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _ForgetDialog extends StatefulWidget {
  const _ForgetDialog({
    required this.hit,
    required this.words,
    required this.hasAnswer,
    required this.hasSchedule,
    required this.hasWay,
    required this.hasBackups,
    required this.onForget,
  });
  final FoundHit hit;

  /// What was asked, to know the request by.
  final String words;
  final bool hasAnswer, hasSchedule, hasWay, hasBackups;
  final Future<HostReply> Function(FoundHit) onForget;
  @override
  State<_ForgetDialog> createState() => _ForgetDialogState();
}

class _ForgetDialogState extends State<_ForgetDialog> {
  var _busy = false;

  /// Why the request is still there.
  String? _failed;

  Future<void> _delete() async {
    setState(() {
      _busy = true;
      _failed = null;
    });
    HostReply reply;
    try {
      reply = await widget.onForget(widget.hit);
    } on Exception {
      reply = const UnreachableReply();
    }
    if (!mounted) return;
    if (reply is ChatReply) return Navigator.pop(context, true);
    final t = AppLocalizations.of(context);
    setState(() {
      _busy = false;
      _failed = switch (reply) {
        RefusedReply(code: 'conflict') => t.forgetConflict,
        _ => t.forgetFailed,
      };
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context), c = SandyColors.of(context);
    return PopScope(
      canPop: !_busy,
      child: AlertDialog(
        constraints: const BoxConstraints.tightFor(width: 440),
        scrollable: true,
        title: Semantics(header: true, child: Text(t.forgetTitle)),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 8,
          children: [
            if (widget.words.isNotEmpty)
              Text(
                widget.words,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontWeight: FontWeight.w600),
              ),
            Text(
              widget.hit.files.isEmpty
                  ? t.forgetBodyNoFiles
                  : t.forgetBody(t.fileCount(widget.hit.files.length)),
            ),
            if (widget.hasSchedule) Text(t.forgetSchedule),
            if (widget.hasWay) Text(t.forgetWay),
            if (widget.hasAnswer) Text(t.forgetAI),
            if (widget.hasBackups) Text(t.forgetBackup),
            if (_failed != null)
              Semantics(
                liveRegion: true,
                child: Text(_failed!, style: TextStyle(color: c.error)),
              ),
            if (_busy)
              LinearProgressIndicator(
                minHeight: 2,
                value: MediaQuery.disableAnimationsOf(context) ? 1 : null,
              ),
          ],
        ),
        actions: [
          TextButton(
            autofocus: true,
            onPressed: _busy ? null : () => Navigator.pop(context, false),
            child: Text(t.forgetKeep),
          ),
          FilledButton(
            key: const Key('forget-confirm'),
            style: FilledButton.styleFrom(
              backgroundColor: c.error,
              foregroundColor: Theme.of(context).colorScheme.onError,
            ),
            onPressed: _busy ? null : _delete,
            child: Text(t.forgetDelete),
          ),
        ],
      ),
    );
  }
}
