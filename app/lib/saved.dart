/// One request that left the composer and waits here, with its files.
library;

import 'package:material_ui/material_ui.dart';

import 'composer.dart';
import 'draft.dart';
import 'files.dart';
import 'l10n/app_localizations.dart';
import 'outbox.dart';
import 'theme.dart';

/// What a saved request says. One that cannot be read shows its plain runs.
Content requestContent(SavedRequest request) =>
    request.content ??
    Content(
      [
        for (final part in request.json['parts'] as List? ?? const [])
          if (part case {'kind': 'text', 'text': final String run}) run,
      ].join(),
    );

/// The focus of one row. The same item can be in several requests.
String savedRow(SavedRequest request, String item) =>
    'saved ${request.key} $item';

class SavedRequestView extends StatelessWidget {
  const SavedRequestView({
    super.key,
    required this.outbox,
    required this.request,
    required this.index,
    required this.selected,
    required this.onSelected,
    required this.onEdit,
    required this.onPutBack,
    required this.onRemove,
    required this.onQuote,
    required this.onContinue,
    required this.onStop,
    required this.onRetry,
    required this.onReplace,
    required this.onRemoveFile,
    required this.node,
    required this.onMenu,
    this.noHelper = false,
  });
  final Outbox outbox;
  final SavedRequest request;
  final int index;

  /// There is no helper to take a request or a file, so nothing goes for now.
  final bool noHelper;

  /// Words of this request are selected.
  final bool selected;
  final ValueChanged<String> onSelected;
  final VoidCallback onEdit;

  /// For a guest message, in place of Edit.
  final VoidCallback onPutBack;
  final VoidCallback onRemove;
  final VoidCallback onQuote;
  final VoidCallback onContinue;
  final ValueChanged<String> onStop;
  final ValueChanged<String> onRetry;

  /// Null without a file picker.
  final ValueChanged<String>? onReplace;
  final ValueChanged<String> onRemoveFile;

  /// The focus node of a name, kept by the screen.
  final FocusNode Function(String name) node;

  /// Told when a menu opens and closes.
  final ValueChanged<bool> onMenu;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final content = requestContent(request);
    final language = Localizations.localeOf(context).languageCode;
    String shownAs(Ref ref) => ref.unavailable
        ? t.unavailableItem
        : ref.fold == null
        ? ref.label
        : '${ref.label}, ${formatSize(ref.size ?? 0, language)}';
    final words = content.spelled(shownAs);
    // Every file, and whatever else can no longer be used, once each.
    final rows = {
      for (final ref in [
        ...request.files,
        ...?request.content?.refs.where((r) => r.unavailable),
        ...?request.content?.files.where((r) => r.unavailable),
      ])
        ref.id: ref,
    }.values.toList();
    // Files Sandy made, which are where they are needed already.
    final results = [
      for (final ref in content.files)
        if (ref.target == 'result' && !ref.unavailable) ref.label,
    ];
    // A request without files has no row, so it takes the keyboard itself.
    final own = node('saved ${request.key}');
    final card = Align(
      alignment: AlignmentDirectional.centerEnd,
      child: Padding(
        padding: const EdgeInsets.only(top: 12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.end,
          children: [
            ListenableBuilder(
              listenable: own,
              builder: (context, child) => Container(
                width: rows.isEmpty ? null : 480,
                clipBehavior: Clip.antiAlias,
                decoration: BoxDecoration(
                  color: own.hasPrimaryFocus ? c.docket : c.surface,
                  border: Border.all(color: c.line),
                  borderRadius: BorderRadius.circular(10),
                ),
                child: child,
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  if (results.isNotEmpty)
                    Padding(
                      padding: EdgeInsets.fromLTRB(
                        16,
                        12,
                        16,
                        words.text.isEmpty ? 12 : 0,
                      ),
                      child: Text(
                        results.join('  '),
                        style: text.bodySmall!.copyWith(color: c.ink2),
                      ),
                    ),
                  if (words.text.isNotEmpty)
                    Gutter(
                      content: () => words,
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: 16,
                          vertical: 12,
                        ),
                        child: SelectableText.rich(
                          markedText(words.text, words.marks, c),
                          style: text.bodyLarge,
                          onSelectionChanged: (selection, _) {
                            var chosen = selection.isValid
                                ? selection.textInside(words.text)
                                : '';
                            // A folded paste is quoted whole, not by its label.
                            for (final ref in content.refs) {
                              if (ref.fold case final fold?) {
                                chosen = chosen.replaceAll(
                                  shownAs(ref),
                                  fold.text,
                                );
                              }
                            }
                            onSelected(chosen);
                          },
                        ),
                      ),
                    ),
                  for (final ref in rows) _row(context, ref),
                ],
              ),
            ),
            _status(context, words.text.isNotEmpty),
          ],
        ),
      ),
    );
    // Words lose their highlight when the keyboard leaves them, and nothing
    // reports it. Away from the request, nothing is selected any more.
    return Focus(
      focusNode: own,
      skipTraversal: true,
      onFocusChange: (inside) {
        if (!inside &&
            WidgetsBinding.instance.lifecycleState ==
                AppLifecycleState.resumed) {
          onSelected('');
        }
      },
      child: card,
    );
  }

  /// What happened, then a word for every step the person can take.
  Widget _status(BuildContext context, bool quotable) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final status = outbox.statusOf(request);
    // Without a helper, what the person sent and what certainly never left.
    final kept =
        noHelper &&
        (status == RequestStatus.copying ||
            status == RequestStatus.behind ||
            status == RequestStatus.saved && request.asked);
    var (words, attention) = switch (status) {
      RequestStatus.changing => (t.statusChanging, false),
      RequestStatus.needsYou => (
        t.statusNeedsYou(outbox.needsYouCount(request)),
        true,
      ),
      RequestStatus.refused => (t.statusRefused, true),
      RequestStatus.updateNeeded => (t.statusUpdate, true),
      RequestStatus.stopped => (t.statusStopped, true),
      RequestStatus.copying => (
        t.statusCopying(computerName(t, outbox.transfer?.computer ?? '')),
        false,
      ),
      RequestStatus.sending => (t.statusSending, false),
      RequestStatus.unknown => (t.statusUnknown, true),
      RequestStatus.behind => (t.statusBehind, false),
      RequestStatus.saved => (t.statusWaiting, false),
      RequestStatus.sent => (t.statusSent, false),
    };
    if (kept) {
      (words, attention) = (
        outbox.goesWhenBack(request) ? t.statusKeptGoes : t.statusKept,
        false,
      );
    }
    // Nobody can change one that cannot be read, and one change at a time.
    final free =
        request.id != null && !request.sending && outbox.editing == null;
    final stopped = status == RequestStatus.stopped && outbox.editing == null;
    // It goes only when the person says so.
    final waiting =
        !kept &&
        status == RequestStatus.saved &&
        outbox.onSend != null &&
        outbox.editing == null;
    // A guest message is changed by putting it back in the box, not by Edit.
    final guest = Outbox.isGuest(request);
    final held = outbox.held(request);
    final dead = held && !outbox.canSignAgain(request);
    if (dead) (words, attention) = (t.guestExpired, true);
    // Any of these may go on news, so each hands the keyboard to the request.
    final first = request.files.firstOrNull;
    final row = node(
      first == null ? 'saved ${request.key}' : savedRow(request, first.id),
    );
    Widget step(String name, String word, VoidCallback run, [String? slot]) {
      final focus = node('${slot ?? name} ${request.key}');
      return _Step(
        // It stays with its button when one before it goes.
        key: ObjectKey(focus),
        step: name,
        focus: focus,
        row: row,
        child: TextButton(
          key: Key('$name-$index'),
          focusNode: focus,
          onPressed: run,
          child: Text(word),
        ),
      );
    }

    return Padding(
      padding: const EdgeInsets.fromLTRB(4, 4, 4, 0),
      child: Wrap(
        alignment: WrapAlignment.end,
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 8,
        children: [
          Semantics(
            key: Key('status-$index'),
            container: true,
            liveRegion: true,
            child: Text(
              words,
              style: Theme.of(context).textTheme.bodySmall!
                  .copyWith(color: attention ? c.attention : c.muted),
            ),
          ),
          if (guest && free && request.content != null)
            step('putback', t.guestPutBack, onPutBack),
          if (!dead && (stopped || waiting))
            step(
              stopped ? 'continue' : 'submit',
              stopped ? t.continueCopy : t.send,
              onContinue,
              'continue',
            ),
          if (!guest && free && request.content != null)
            step('edit', t.edit, onEdit),
          if (free) step('remove', t.remove, onRemove),
          // Replying needs the stored message, which nothing sends back yet.
          if (selected &&
              quotable &&
              request.id != null &&
              status != RequestStatus.changing)
            // Pressing it keeps the words selected.
            TextFieldTapRegion(child: step('quote', t.quoteMessage, onQuote)),
        ],
      ),
    );
  }

  Widget _row(BuildContext context, Ref ref) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final copy = outbox.copyOf(request, ref);
    final computer = outbox.transfer?.computer ?? '';
    final language = Localizations.localeOf(context).languageCode;
    final name = ref.unavailable ? t.unavailableItem : ref.label;
    final size = ref.size == null ? null : formatSize(ref.size!, language);
    String sized(String state) => size == null ? state : '$size, $state';
    // No copy goes on without a helper.
    var state = noHelper && copy.state == CopyState.copying
        ? CopyState.stopped
        : copy.state;
    // One that left for the host never says that it did not.
    if (state == CopyState.stopped && request.handed) state = CopyState.ready;
    final status = switch (state) {
      CopyState.copying => sized(
        t.stateCopying(
          computerName(t, computer),
          '${(copy.progress * 100).round()}',
        ),
      ),
      // With one file the line under the card says it already.
      CopyState.stopped when request.files.length == 1 =>
        (ref.size ?? 0) > 1024 * 1024 ? size! : '',
      CopyState.stopped => sized(t.stateStopped),
      // A failure needs the words more than the size.
      CopyState.failed => failureReason(t, copy.reason),
      CopyState.unavailable => '',
      CopyState.ready =>
        computer.isEmpty ? size ?? '' : sized(itemState(t, ref, computer)),
    };
    final desktop = isDesktop(Theme.of(context).platform);
    final actions = outbox.statusOf(request) == RequestStatus.changing
        ? const <Widget>[]
        : _actions(context, ref, state, copy.reason, name);

    final row = node(savedRow(request, ref.id));
    return Focus(
      key: Key('saved-${ref.id}'),
      focusNode: row,
      child: ListenableBuilder(
        listenable: row,
        builder: (context, child) => Material(
          color: row.hasPrimaryFocus ? c.docket : Colors.transparent,
          shape: Border(top: BorderSide(color: c.line)),
          child: child,
        ),
        child: Stack(
          children: [
            ConstrainedBox(
              constraints: BoxConstraints(minHeight: desktop ? 44 : 56),
              child: Padding(
                // A button brings its own space; words need it here.
                padding: EdgeInsetsDirectional.only(
                  start: 16,
                  end: actions.isEmpty ? 16 : 4,
                ),
                child: Row(
                  children: [
                    Expanded(
                      child: FileSummary(
                        icon: fileIcon(ref.label),
                        name: name,
                        status: status,
                        attention: copy.state == CopyState.failed,
                      ),
                    ),
                    ...actions,
                  ],
                ),
              ),
            ),
            // Drawn over the row, so copying never moves anything.
            if (state == CopyState.copying)
              Positioned(
                left: 0,
                right: 0,
                bottom: 0,
                child: LinearProgressIndicator(
                  value: copy.progress,
                  minHeight: 2,
                  backgroundColor: c.line,
                ),
              ),
          ],
        ),
      ),
    );
  }

  /// The one next step of a row, with the others behind it.
  List<Widget> _actions(
    BuildContext context,
    Ref ref,
    CopyState state,
    String? reason,
    String name,
  ) {
    final t = AppLocalizations.of(context);
    Widget button(String key, Widget label, VoidCallback run) => _Step(
      step: key,
      focus: node('act ${request.key} ${ref.id}'),
      row: node(savedRow(request, ref.id)),
      child: TextButton(
        key: Key('$key-${ref.id}'),
        focusNode: node('act ${request.key} ${ref.id}'),
        onPressed: run,
        child: label,
      ),
    );
    final remove = ('remove-file', t.remove, () => onRemoveFile(ref.id));
    // While one request is changed, no other leaves through its last file.
    // What may be on the host keeps what it had.
    final removable =
        !request.handed &&
        (outbox.editing == null ||
            !(request.content?.without(ref.id).isEmpty ?? false));
    switch (state) {
      case CopyState.ready || CopyState.stopped:
        return const [];
      case CopyState.unavailable:
        return [if (removable) button(remove.$1, Text(remove.$2), remove.$3)];
      case CopyState.copying:
        return [
          button(
            'stop',
            Text(t.stopCopy, semanticsLabel: t.stopCopyOf(name)),
            () => onStop(ref.id),
          ),
        ];
      case CopyState.failed:
        final replace = onReplace;
        final steps = [
          ('retry', t.retry, () => onRetry(ref.id)),
          if (replace != null) ('replace', t.replace, () => replace(ref.id)),
          if (removable) remove,
        ];
        // Trying again helps only when the copy itself stopped.
        final next = steps
            .where((s) => s.$1 != 'retry' || reason == 'interrupted')
            .firstOrNull;
        if (next == null) return const [];
        return [
          button(next.$1, Text(next.$2), next.$3),
          PopupMenuButton<VoidCallback>(
            key: Key('file-more-${ref.id}'),
            tooltip: t.fileOptions(name),
            icon: const Icon(Icons.more_horiz),
            onOpened: () => onMenu(true),
            onCanceled: () => onMenu(false),
            onSelected: (run) {
              run();
              onMenu(false);
            },
            itemBuilder: (context) => [
              for (final (key, label, run) in steps)
                if (key != next.$1)
                  PopupMenuItem(
                    key: Key('$key-${ref.id}'),
                    value: run,
                    child: Text(label),
                  ),
            ],
          ),
        ];
    }
  }
}

/// A button that may leave or change its word on news. Focus on it goes to its
/// [row], so the next Enter starts, stops and removes nothing.
class _Step extends StatefulWidget {
  const _Step({
    super.key,
    required this.step,
    required this.focus,
    required this.row,
    required this.child,
  });
  final String step;
  final FocusNode focus;
  final FocusNode row;
  final Widget child;

  @override
  State<_Step> createState() => _StepState();
}

class _StepState extends State<_Step> {
  void _leave() {
    if (!widget.focus.hasPrimaryFocus) return;
    final row = widget.row;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      // The row may be gone too; whoever removed it has moved focus.
      if (row.context?.mounted ?? false) row.requestFocus();
    });
  }

  @override
  void didUpdateWidget(_Step old) {
    super.didUpdateWidget(old);
    if (old.step != widget.step) _leave();
  }

  @override
  void deactivate() {
    _leave();
    super.deactivate();
  }

  @override
  Widget build(BuildContext context) => widget.child;
}
