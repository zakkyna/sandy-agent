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

class SavedRequestView extends StatelessWidget {
  const SavedRequestView({
    super.key,
    required this.outbox,
    required this.request,
    required this.index,
    required this.selected,
    required this.onSelected,
    required this.onEdit,
    required this.onRemove,
    required this.onQuote,
    required this.onContinue,
    required this.onStop,
    required this.onRetry,
    required this.onReplace,
    required this.onRemoveFile,
    required this.node,
    required this.onMenu,
  });
  final Outbox outbox;
  final SavedRequest request;
  final int index;

  /// Words of this request are selected.
  final bool selected;
  final ValueChanged<String> onSelected;
  final VoidCallback onEdit;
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
    return Align(
      alignment: AlignmentDirectional.centerEnd,
      child: Padding(
        padding: const EdgeInsets.only(top: 12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.end,
          children: [
            Container(
              width: rows.isEmpty ? null : 480,
              clipBehavior: Clip.antiAlias,
              decoration: BoxDecoration(
                color: c.surface,
                border: Border.all(color: c.line),
                borderRadius: BorderRadius.circular(10),
              ),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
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
  }

  /// What happens next, one word for it, and the rest in a menu.
  Widget _status(BuildContext context, bool quotable) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final status = outbox.statusOf(request);
    final (words, attention) = switch (status) {
      RequestStatus.changing => (t.statusChanging, false),
      RequestStatus.needsYou => (
        t.statusNeedsYou(outbox.needsYouCount(request)),
        true,
      ),
      RequestStatus.refused => (t.statusRefused, true),
      RequestStatus.updateNeeded => (t.statusUpdate, true),
      RequestStatus.stopped => (t.statusStopped, true),
      RequestStatus.copying => (
        t.statusCopying(outbox.transfer?.computer ?? ''),
        false,
      ),
      RequestStatus.sending => (t.statusSending, false),
      RequestStatus.unknown => (t.statusUnknown, true),
      RequestStatus.behind => (t.statusBehind, false),
      RequestStatus.saved => (
        outbox.onSend == null ? t.savedNotSent : t.statusWaiting,
        false,
      ),
      RequestStatus.sent => (t.statusSent, false),
    };
    // Nobody can change one that cannot be read, and one change at a time.
    final free =
        request.id != null && !request.sending && outbox.editing == null;
    final stopped = status == RequestStatus.stopped && outbox.editing == null;
    // It goes only when the person says so.
    final waiting =
        status == RequestStatus.saved &&
        outbox.onSend != null &&
        outbox.editing == null;
    final entries = [
      if (free && stopped) ('edit', t.edit, onEdit),
      if (free) ('remove', t.remove, onRemove),
      // Nobody has received it, so there is nothing to reply to.
      if (quotable && request.id != null) ('quote', t.quoteMessage, onQuote),
    ];
    final menu =
        status != RequestStatus.changing &&
        entries.isNotEmpty &&
        (selected || entries.any((e) => e.$1 != 'quote'));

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
          if (stopped || waiting)
            _Step(
              step: stopped ? 'continue' : 'submit',
              focus: node('continue ${request.key}'),
              // A request without files has no row to take the keyboard.
              row: node(
                'saved ${request.files.firstOrNull?.id ?? request.key}',
              ),
              child: TextButton(
                key: Key('${stopped ? 'continue' : 'submit'}-$index'),
                focusNode: node('continue ${request.key}'),
                onPressed: onContinue,
                child: Text(stopped ? t.continueCopy : t.send),
              ),
            ),
          if (free && !stopped)
            TextButton(
              key: Key('edit-$index'),
              focusNode: node('edit ${request.key}'),
              onPressed: onEdit,
              child: Text(t.edit),
            ),
          if (menu) _menu(context, entries),
        ],
      ),
    );
  }

  Widget _menu(
    BuildContext context,
    List<(String, String, VoidCallback)> entries,
  ) {
    final size = Size.square(isDesktop(Theme.of(context).platform) ? 40 : 48);
    // The button takes no node of its own, so this one stands around it.
    return Focus(
      focusNode: node('more ${request.key}'),
      canRequestFocus: false,
      skipTraversal: true,
      child: PopupMenuButton<VoidCallback>(
        key: Key('more-$index'),
        tooltip: AppLocalizations.of(context).more,
        icon: const Icon(Icons.more_horiz),
        style: IconButton.styleFrom(
          minimumSize: size,
          visualDensity: VisualDensity.standard,
          tapTargetSize: MaterialTapTargetSize.shrinkWrap,
        ),
        onCanceled: () => onMenu(false),
        onSelected: (run) {
          run();
          onMenu(false);
        },
        itemBuilder: (context) {
          // Asked before the menu takes focus, so the box is still known.
          onMenu(true);
          return [
            for (final (key, label, run) in entries)
              PopupMenuItem(
                key: Key('$key-$index'),
                value: run,
                child: Text(label),
              ),
          ];
        },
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
    // One that left for the host never says that it did not.
    final state = copy.state == CopyState.stopped && request.handed
        ? CopyState.ready
        : copy.state;
    final status = switch (state) {
      CopyState.copying => sized(
        t.stateCopying(computer, '${(copy.progress * 100).round()}'),
      ),
      CopyState.stopped => sized(t.stateStopped),
      // A failure needs the words more than the size.
      CopyState.failed => failureReason(t, copy.reason),
      CopyState.unavailable => '',
      CopyState.ready =>
        computer.isEmpty ? size ?? '' : sized(itemState(t, ref, computer)),
    };
    final desktop = isDesktop(Theme.of(context).platform);

    final row = node('saved ${ref.id}');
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
                padding: const EdgeInsetsDirectional.only(start: 16, end: 4),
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
                    if (outbox.statusOf(request) != RequestStatus.changing)
                      ..._actions(context, ref, copy, name),
                  ],
                ),
              ),
            ),
            // Drawn over the row, so copying never moves anything.
            if (copy.state == CopyState.copying)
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
    FileCopy copy,
    String name,
  ) {
    final t = AppLocalizations.of(context);
    Widget button(String key, Widget label, VoidCallback run) => _Step(
      step: key,
      focus: node('act ${ref.id}'),
      row: node('saved ${ref.id}'),
      child: TextButton(
        key: Key('$key-${ref.id}'),
        focusNode: node('act ${ref.id}'),
        onPressed: run,
        child: label,
      ),
    );
    final remove = ('remove-file', t.remove, () => onRemoveFile(ref.id));
    // While one request is changed, no other leaves through its last file.
    // What the host has already received keeps what it had.
    final removable =
        !request.delivered &&
        (outbox.editing == null ||
            !(request.content?.without(ref.id).isEmpty ?? false));
    switch (copy.state) {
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
            .where((s) => s.$1 != 'retry' || copy.reason == 'interrupted')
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

/// A button that may leave or change its word on news from a copy. Focus on it
/// goes to its [row], so the next Enter starts and stops nothing.
class _Step extends StatefulWidget {
  const _Step({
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
