/// A finished file as the person gets it: the real page and a docket that says
/// what was checked.
library;

import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'theme.dart';

/// What a person may do with this file now.
enum ResultState {
  /// Every required check passed on the bytes that open.
  checked,

  /// Some checks could not run. The file opens, without the claim.
  incomplete,

  /// The request changed after this file was made.
  outdated,

  /// The bytes on disk are not the ones that were checked.
  changedOutside,
}

enum CheckState { passed, failed, notRun }

/// One check by its stable name, with what was expected and what was found.
class Check {
  const Check(this.name, this.state, {this.expected = '', this.found = ''});
  final String name;
  final CheckState state;
  final String expected;
  final String found;
}

/// One value that differs from the version before.
class Change {
  const Change(this.name, this.before, this.after, {this.at});
  final String name;
  final String before;
  final String after;

  /// Where the new value stands on the pictured page, as shares of its size.
  final Rect? at;
}

class ResultView {
  const ResultView({
    required this.id,
    required this.version,
    required this.title,
    required this.state,
    this.source = '',
    this.items = 0,
    this.total,
    this.changes = const [],
    this.checks = const [],
    this.answer,
    this.pageRatio = 842 / 595,
    this.pages = 1,
    this.shownPage = 1,
    this.cut,
  });
  final String id;
  final int version;
  final String title;
  final ResultState state;

  /// The file it was made from.
  final String source;
  final int items;

  /// The sum under the lines of a list, when it has one.
  final String? total;
  final List<Change> changes;
  final List<Check> checks;

  /// The figure a person looks for first, such as the total of a list.
  final ({String label, String value})? answer;

  /// Height of the page for a width of one.
  final double pageRatio;

  /// How many pages the file has, and which one is pictured.
  final int pages, shownPage;

  /// Where a card cuts the pictured page, and how many items follow there.
  final ({double top, double bottom, int more})? cut;
}

/// What the host's checks mean to the person, in the order they matter.
enum Finding { request, total, others, complete, readable, original, more }

const _findings = {
  'instruction_grounded': Finding.request,
  'proposal_matches_instruction': Finding.request,
  'amounts': Finding.request,
  'total': Finding.total,
  'unchanged_rows': Finding.others,
  'names': Finding.complete,
  'row_count': Finding.complete,
  'row_order': Finding.complete,
  'visible_rows': Finding.complete,
  'page_count': Finding.readable,
  'page_size': Finding.readable,
  'title': Finding.readable,
  'output_digest': Finding.readable,
  'source_unchanged': Finding.original,
};

/// One line of the docket. It is only as good as its weakest check.
typedef DocketLine = ({Finding finding, CheckState state, List<Check> checks});

List<DocketLine> docketLines(List<Check> checks) {
  final byFinding = <Finding, List<Check>>{};
  for (final check in checks) {
    (byFinding[_findings[check.name] ?? Finding.more] ??= []).add(check);
  }
  return [
    for (final finding in Finding.values)
      if (byFinding[finding] case final found?)
        (
          finding: finding,
          state: found.any((c) => c.state == CheckState.failed)
              ? CheckState.failed
              : found.any((c) => c.state == CheckState.notRun)
              ? CheckState.notRun
              : CheckState.passed,
          checks: found,
        ),
  ];
}

/// The answer in one sentence, as Sandy says it in the chat.
String resultSentence(AppLocalizations t, ResultView result) {
  if (result.changes case [final change]) {
    return t.resultOne(change.name, change.after, change.before);
  }
  if (result.changes.isNotEmpty) return t.resultMany(result.changes.length);
  if (result.answer case (:final label, :final value)) {
    return t.resultAnswer(label, value);
  }
  if (result.total case final total?) {
    return t.resultTotal(result.items, total);
  }
  return t.resultItems(result.items);
}

/// The highlighter. It marks what changed or what the answer is.
const marker = Color(0xFFFFE08A);

/// Sandy's sentence and, below it, the page with its slip as one object.
class ResultSheet extends StatefulWidget {
  const ResultSheet({
    super.key,
    required this.result,
    this.page,
    this.arriving = false,
    this.onOpen,
    this.onSave,
    this.onRevise,
    this.onRedo,
    this.onOlder,
  });
  final ResultView result;

  /// The picture of the first page. Null while it is on its way.
  final ImageProvider? page;

  /// Handed over just now, so it is laid down once.
  final bool arriving;
  final VoidCallback? onOpen;
  final VoidCallback? onSave;
  final VoidCallback? onRevise;
  final VoidCallback? onRedo;
  final VoidCallback? onOlder;

  @override
  State<ResultSheet> createState() => _ResultSheetState();
}

class _ResultSheetState extends State<ResultSheet>
    with SingleTickerProviderStateMixin {
  late final _hand = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 620),
    value: widget.arriving ? 0 : 1,
  );
  bool _started = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (MediaQuery.disableAnimationsOf(context)) {
      _hand.value = 1;
    } else if (widget.arriving && !_started) {
      _hand.forward();
    }
    _started = true;
  }

  @override
  void dispose() {
    _hand.dispose();
    super.dispose();
  }

  Animation<double> _part(double from, double to) => CurvedAnimation(
    parent: _hand,
    curve: Interval(from, to, curve: motionCurve),
  );

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final result = widget.result;
    final current = switch (result.state) {
      ResultState.checked || ResultState.incomplete => true,
      ResultState.outdated || ResultState.changedOutside => false,
    };
    final laid = _part(0, .45);
    return LayoutBuilder(
      builder: (context, constraints) {
        final width = math.min(constraints.maxWidth, 640.0);
        return Align(
          alignment: AlignmentDirectional.topStart,
          heightFactor: 1,
          child: SizedBox(
            width: width,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                if (result.state == ResultState.checked)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 12),
                    child: Text(
                      resultSentence(t, result),
                      style: Theme.of(context).textTheme.titleMedium,
                    ),
                  ),
                AnimatedBuilder(
                  animation: _hand,
                  builder: (context, child) => Opacity(
                    opacity: laid.value,
                    child: Transform.translate(
                      offset: Offset(0, 14 * (1 - laid.value)),
                      child: child,
                    ),
                  ),
                  // One object: the page and, below a tear line, its slip.
                  child: DecoratedBox(
                    decoration: _paper.copyWith(
                      color: current
                          ? SandyColors.of(context).raised
                          : SandyColors.of(context).attentionGround,
                      borderRadius: const BorderRadius.all(Radius.circular(12)),
                    ),
                    child: ClipRRect(
                      borderRadius: BorderRadius.circular(12),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          _Page(
                            result: result,
                            page: widget.page,
                            width: width,
                            dimmed: !current,
                            sweep: _part(.4, 1),
                            onOpen: current ? widget.onOpen : null,
                          ),
                          if ((result.cut?.more ?? 0) > 0 || result.pages > 1)
                            // Painted over the shadow of the picture, so the
                            // words stand on the card itself.
                            ColoredBox(
                              color: current
                                  ? SandyColors.of(context).raised
                                  : SandyColors.of(context).attentionGround,
                              child: Padding(
                                padding: const EdgeInsets.fromLTRB(
                                  20,
                                  12,
                                  20,
                                  4,
                                ),
                                child: Column(
                                  children: [
                                    if (result.cut case final cut?
                                        when cut.more > 0)
                                      Text(
                                        t.andMore(cut.more),
                                        style: Theme.of(context)
                                            .textTheme
                                            .bodyMedium,
                                      ),
                                    if (result.pages > 1)
                                      Text(
                                        t.pageNumber(
                                          result.shownPage,
                                          result.pages,
                                        ),
                                        style: Theme.of(context)
                                            .textTheme
                                            .bodySmall,
                                      ),
                                  ],
                                ),
                              ),
                            ),
                          _Docket(
                            result: result,
                            pictured: widget.page != null,
                            onOlder: result.version > 1 ? widget.onOlder : null,
                            onSave: current ? widget.onSave : null,
                            actions: [
                              if (current)
                                FilledButton(
                                  key: const Key('open-result'),
                                  onPressed: widget.onOpen,
                                  child: Text(t.openFile),
                                )
                              else if (widget.onRedo != null)
                                FilledButton(
                                  key: const Key('redo-result'),
                                  onPressed: widget.onRedo,
                                  child: Text(
                                    result.state == ResultState.outdated
                                        ? t.makeAgain
                                        : t.openChecked,
                                  ),
                                ),
                              if (widget.onRevise != null)
                                TextButton(
                                  key: const Key('revise-result'),
                                  onPressed: widget.onRevise,
                                  child: Text(t.changeAgain),
                                ),
                            ],
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
        );
      },
    );
  }
}

/// Paper stays white in the dark theme too.
const _paper = BoxDecoration(
  color: Color(0xFFFFFFFF),
  borderRadius: BorderRadius.all(Radius.circular(2)),
  boxShadow: [
    BoxShadow(color: Color(0x26000000), blurRadius: 18, offset: Offset(0, 6)),
    BoxShadow(color: Color(0x1F000000), blurRadius: 2, offset: Offset(0, 1)),
  ],
);

/// A page that Sandy lays out itself, such as a comparison.
class Paper extends StatelessWidget {
  const Paper({super.key, required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) => DecoratedBox(
    decoration: _paper,
    child: Material(type: MaterialType.transparency, child: child),
  );
}

/// The torn slip under a page.
class DocketSlip extends StatelessWidget {
  const DocketSlip({super.key, required this.color, required this.child});
  final Color color;
  final Widget child;

  @override
  Widget build(BuildContext context) => ClipPath(
    clipper: const _Perforated(),
    child: ColoredBox(
      color: color,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(20, 24, 20, 14),
        child: child,
      ),
    ),
  );
}

/// The upper part of the real page, or the part that changed.
class _Page extends StatelessWidget {
  const _Page({
    required this.result,
    required this.page,
    required this.width,
    required this.dimmed,
    required this.sweep,
    required this.onOpen,
    this.height,
  });
  final ResultView result;
  final ImageProvider? page;
  final double width;
  final bool dimmed;
  final Animation<double> sweep;
  final VoidCallback? onOpen;
  final double? height;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final full = width * result.pageRatio;
    // A card is cut where the program says, between lines. A given height,
    // as on a shelf, shows the top of the page or the first change.
    final cut = height == null ? result.cut : null;
    final shown = cut != null
        ? (cut.bottom - cut.top) * full
        : math.min(full, height ?? (width * .44).clamp(212.0, 300.0));
    final change = result.changes.map((c) => c.at).nonNulls.firstOrNull;
    final visible = shown - 12;
    final top = cut != null
        ? cut.top * full
        : change == null || change.bottom * full < visible
        ? 0.0
        : (change.center.dy * full - visible / 2).clamp(0.0, full - shown);

    final picture = page == null
        ? null
        : Image(
            image: page!,
            width: width,
            height: full,
            fit: BoxFit.fill,
            filterQuality: FilterQuality.medium,
            errorBuilder: (_, _, _) => _blank(context, t.pageUnavailable),
          );
    return Semantics(
      button: onOpen != null,
      image: true,
      label: t.pagePicture(result.title),
      excludeSemantics: true,
      onTap: onOpen,
      child: MouseRegion(
        cursor: onOpen == null ? MouseCursor.defer : SystemMouseCursors.click,
        child: GestureDetector(
          onTap: onOpen,
          child: Container(
            width: width,
            height: shown,
            clipBehavior: Clip.hardEdge,
            decoration: _paper,
            foregroundDecoration: dimmed
                ? BoxDecoration(color: c.ground.withValues(alpha: .62))
                : null,
            child: picture == null
                ? _blank(context, t.pageLoading)
                : OverflowBox(
                    alignment: Alignment.topLeft,
                    minHeight: full,
                    maxHeight: full,
                    child: Transform.translate(
                      offset: Offset(0, -top),
                      child: CustomPaint(
                        foregroundPainter: _Marked([
                          for (final change in result.changes) ?change.at,
                        ], sweep),
                        child: picture,
                      ),
                    ),
                  ),
          ),
        ),
      ),
    );
  }

  Widget _blank(BuildContext context, String text) => Align(
    alignment: const Alignment(0, -.3),
    child: Padding(
      padding: const EdgeInsets.all(20),
      child: Text(
        text,
        textAlign: TextAlign.center,
        style: Theme.of(context).textTheme.bodySmall!
            .copyWith(color: const Color(0xFF5C6B64)),
      ),
    ),
  );
}

/// A highlighter over each changed value. It marks the picture, not the file.
class _Marked extends CustomPainter {
  _Marked(this.places, this.sweep) : super(repaint: sweep);
  final List<Rect> places;
  final Animation<double> sweep;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = marker
      ..blendMode = BlendMode.multiply;
    for (final place in places) {
      final box = Rect.fromLTRB(
        place.left * size.width,
        place.top * size.height,
        place.right * size.width,
        place.bottom * size.height,
      ).inflate(size.width * .008);
      canvas.drawRect(
        Rect.fromLTWH(box.left, box.top, box.width * sweep.value, box.height),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(_Marked old) => old.places != places;
}

/// The same page and docket, small enough for a shelf of them.
class SheetCard extends StatelessWidget {
  const SheetCard({
    super.key,
    required this.result,
    required this.page,
    required this.note,
    required this.onOpen,
  });
  final ResultView result;
  final ImageProvider? page;

  /// When it was made, in words.
  final String note;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final sound = result.state == ResultState.checked;
    final state = switch (result.state) {
      ResultState.checked => t.resultChecked,
      ResultState.incomplete => t.notAllChecked,
      ResultState.outdated => t.resultOutdated,
      ResultState.changedOutside => t.resultChangedOutside,
    };
    return Semantics(
      button: true,
      label:
          '${result.title}, $state, ${t.versionNumber(result.version)}, '
          '$note',
      excludeSemantics: true,
      onTap: onOpen,
      child: InkWell(
        onTap: onOpen,
        borderRadius: BorderRadius.circular(10),
        child: LayoutBuilder(
          builder: (context, box) => Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              _Page(
                result: result,
                page: page,
                width: box.maxWidth,
                height: box.maxWidth * .72,
                dimmed: !sound && result.state != ResultState.incomplete,
                sweep: const AlwaysStoppedAnimation(0),
                onOpen: null,
              ),
              Transform.translate(
                offset: const Offset(0, -8),
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 6),
                  child: ClipPath(
                    clipper: const _Perforated(),
                    child: Container(
                      color: sound ? c.docket : c.attentionGround,
                      padding: const EdgeInsets.fromLTRB(12, 14, 12, 10),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          Text(
                            result.title,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: text.labelLarge,
                          ),
                          const SizedBox(height: 2),
                          Text(
                            state,
                            style: text.bodySmall!.copyWith(
                              color: sound ? c.ink2 : c.attention,
                            ),
                          ),
                          Text(
                            '${t.versionNumber(result.version)}, $note',
                            style: text.bodySmall!.copyWith(color: c.ink2),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Every version of one file, newest first. The chosen one is shown in full.
class ResultHistory extends StatefulWidget {
  const ResultHistory({
    super.key,
    required this.versions,
    required this.pages,
    required this.onOpen,
    this.onSave,
    this.onRevise,
    this.onRedo,
    this.selected,
  }) : assert(versions.length > 0);

  /// Newest first.
  final List<ResultView> versions;

  /// Page pictures by version number. All versions share one result ID.
  final Map<int, ImageProvider> pages;
  final ValueChanged<ResultView> onOpen;
  final ValueChanged<ResultView>? onSave;

  /// The version shown first, when not the newest.
  final int? selected;

  /// Only the newest version can be changed further.
  final VoidCallback? onRevise;
  final VoidCallback? onRedo;

  @override
  State<ResultHistory> createState() => _ResultHistoryState();
}

class _ResultHistoryState extends State<ResultHistory> {
  late int? _shown = widget.selected;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final newest = widget.versions.first;
    final shown = widget.versions.firstWhere(
      (v) => v.version == _shown,
      orElse: () => newest,
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        ResultSheet(
          key: ValueKey(shown.version),
          result: shown,
          page: widget.pages[shown.version],
          onOpen: () => widget.onOpen(shown),
          onSave: widget.onSave == null ? null : () => widget.onSave!(shown),
          onRevise: shown == newest ? widget.onRevise : null,
          onRedo: widget.onRedo,
        ),
        if (widget.versions.length > 1) ...[
          const SizedBox(height: 28),
          Semantics(
            header: true,
            child: Text(t.versions, style: text.titleMedium),
          ),
          const SizedBox(height: 4),
          for (final version in widget.versions)
            Semantics(
              inMutuallyExclusiveGroup: true,
              checked: version == shown,
              child: InkWell(
                key: Key('version-${version.version}'),
                onTap: () => setState(() => _shown = version.version),
                child: Container(
                  constraints: const BoxConstraints(minHeight: 48),
                  padding: const EdgeInsets.symmetric(vertical: 8),
                  decoration: BoxDecoration(
                    border: Border(bottom: BorderSide(color: c.line)),
                  ),
                  child: Row(
                    children: [
                      SizedBox(
                        width: 28,
                        child: version == shown
                            ? Icon(Icons.check, size: 18, color: c.accent)
                            : null,
                      ),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              version == newest
                                  ? '${t.versionNumber(version.version)}, '
                                        '${t.latest}'
                                  : t.versionNumber(version.version),
                              style: text.bodyMedium!.copyWith(
                                fontWeight: version == shown
                                    ? FontWeight.w600
                                    : null,
                              ),
                            ),
                            Text(
                              version.changes.isEmpty
                                  ? t.itemsInList(version.items)
                                  : [
                                      for (final change in version.changes.take(
                                        2,
                                      ))
                                        '${change.name} ${change.after}',
                                      if (version.changes.length > 2)
                                        t.moreChanges(
                                          version.changes.length - 2,
                                        ),
                                    ].join(', '),
                              style: text.bodySmall!.copyWith(color: c.ink2),
                            ),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
        ],
      ],
    );
  }
}

/// The slip under the page: the answer, one line that says what was checked,
/// and what to do next. That line opens the rest.
class _Docket extends StatefulWidget {
  const _Docket({
    required this.result,
    required this.pictured,
    required this.onOlder,
    required this.onSave,
    required this.actions,
  });
  final ResultView result;

  /// The page above shows its own title.
  final bool pictured;
  final VoidCallback? onOlder;
  final VoidCallback? onSave;
  final List<Widget> actions;

  @override
  State<_Docket> createState() => _DocketState();
}

class _DocketState extends State<_Docket> {
  bool _open = false;

  /// What the checks prove, against the person's own file where they can.
  String _verdict(AppLocalizations t) {
    final result = widget.result;
    final source = result.source;
    bool passed(String name) => result.checks.any(
      (c) => c.name == name && c.state == CheckState.passed,
    );
    return switch (result.state) {
      ResultState.incomplete => t.notAllChecked,
      ResultState.outdated => t.resultOutdated,
      ResultState.changedOutside => t.resultChangedOutside,
      ResultState.checked when source.isEmpty => t.checkedShort,
      ResultState.checked when result.changes.isEmpty && passed('amounts') =>
        t.checkedAgainst(source),
      ResultState.checked
          when result.changes.isNotEmpty && passed('unchanged_rows') =>
        t.othersMatch(source),
      ResultState.checked => t.checkedShort,
    };
  }

  @override
  Widget build(BuildContext context) {
    final result = widget.result;
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final sound = result.state == ResultState.checked;
    final tone = sound ? c.accent : c.attention;

    // A line that is not fine is never folded away.
    // On a new list no price was changed, so none "stayed the same".
    final lines = [
      for (final line in docketLines(result.checks))
        if (line.finding != Finding.others ||
            line.state != CheckState.passed ||
            result.changes.isNotEmpty)
          line,
    ];
    final shown = _open
        ? lines
        : [
            for (final line in lines)
              if (line.state != CheckState.passed) line,
          ];
    final scaled = MediaQuery.textScalerOf(context);
    final verdict = Semantics(
      button: true,
      expanded: _open,
      child: InkWell(
        key: const Key('docket-details'),
        onTap: () => setState(() => _open = !_open),
        child: Container(
          constraints: const BoxConstraints(minHeight: 48),
          padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 8),
          child: Row(
            children: [
              Icon(
                sound ? Icons.check_circle : Icons.error_outline,
                size: scaled.scale(20),
                color: tone,
              ),
              const SizedBox(width: 10),
              Expanded(
                child: Text(
                  _verdict(t),
                  style: sound
                      ? text.bodyMedium!.copyWith(color: tone)
                      : text.titleMedium!.copyWith(color: tone),
                ),
              ),
              const SizedBox(width: 8),
              Icon(
                _open ? Icons.expand_less : Icons.expand_more,
                size: scaled.scale(20),
                color: c.ink2,
              ),
            ],
          ),
        ),
      ),
    );
    Widget inset(Widget child) => Padding(
      padding: const EdgeInsets.symmetric(horizontal: 20),
      child: child,
    );
    return Material(
      color: sound ? c.raised : c.attentionGround,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          CustomPaint(
            size: const Size.fromHeight(1),
            painter: _TearLine(c.muted),
          ),
          const SizedBox(height: 4),
          if (!sound) verdict,
          if (!widget.pictured)
            inset(
              Text(
                result.title,
                style: text.bodyMedium!.copyWith(color: c.ink2),
              ),
            ),
          // One change is already in the sentence above the card.
          if (result.changes.length > (sound ? 1 : 0)) inset(_changes(context)),
          if (sound) verdict,
          for (final line in shown)
            inset(_LineView(line: line, result: result)),
          if (_open) ...[
            const SizedBox(height: 8),
            inset(
              Text(
                result.source.isEmpty
                    ? t.versionNumber(result.version)
                    : t.versionFrom(result.version, result.source),
                style: text.bodySmall!.copyWith(color: c.ink2),
              ),
            ),
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 8),
              child: Wrap(
                children: [
                  if (widget.onOlder != null)
                    TextButton(
                      key: const Key('older-result'),
                      onPressed: widget.onOlder,
                      child: Text(t.olderVersion(result.version - 1)),
                    ),
                  if (widget.onSave != null)
                    TextButton(
                      key: const Key('save-result'),
                      onPressed: widget.onSave,
                      child: Text(t.saveCopy),
                    ),
                ],
              ),
            ),
          ],
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 8, 20, 16),
            child: Wrap(spacing: 8, runSpacing: 4, children: widget.actions),
          ),
        ],
      ),
    );
  }

  /// What changed, one row each.
  Widget _changes(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final changes = widget.result.changes;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        for (final change in changes.take(3))
          Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: Wrap(
              spacing: 8,
              crossAxisAlignment: WrapCrossAlignment.end,
              children: [
                Text(change.name, style: text.bodyLarge),
                Text(change.after, style: text.titleMedium),
                Text(
                  t.wasAmount(change.before),
                  style: text.bodySmall!.copyWith(color: c.ink2),
                ),
              ],
            ),
          ),
        if (changes.length > 3)
          Text(
            t.moreChanges(changes.length - 3),
            style: text.bodySmall!.copyWith(color: c.ink2),
          ),
      ],
    );
  }
}

class _LineView extends StatelessWidget {
  const _LineView({required this.line, required this.result});
  final DocketLine line;
  final ResultView result;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final label = switch (line.finding) {
      Finding.request =>
        result.changes.isEmpty ? t.checkSamePrices : t.checkRequest,
      Finding.total => t.checkTotal,
      Finding.others => t.checkOthers,
      Finding.complete => t.checkComplete,
      Finding.readable => t.checkReadable,
      Finding.original => t.checkOriginal,
      Finding.more => t.checkMore,
    };
    final scale = MediaQuery.textScalerOf(context);
    Check? named(String name) =>
        line.checks.where((c) => c.name == name).firstOrNull;
    final count = named('row_count');
    final (IconData icon, Color color, String? detail) = switch (line.state) {
      CheckState.passed => (
        Icons.check,
        c.accent,
        count != null && count.expected.isNotEmpty
            ? t.countOf(count.found, count.expected)
            : null,
      ),
      CheckState.notRun => (Icons.remove, c.attention, t.checkNotRun),
      CheckState.failed => (
        Icons.close,
        c.error,
        switch (line.checks.firstWhere((c) => c.state == CheckState.failed)) {
          Check(:final expected, :final found)
              when expected.isNotEmpty && found.isNotEmpty =>
            t.checkMismatch(expected, found),
          _ => t.checkFailed,
        },
      ),
    };
    final plain = line.state == CheckState.passed;
    return MergeSemantics(
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 3),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Padding(
              padding: EdgeInsets.only(top: scale.scale(2)),
              child: Icon(icon, size: scale.scale(18), color: color),
            ),
            const SizedBox(width: 8),
            Expanded(
              child: Wrap(
                alignment: WrapAlignment.spaceBetween,
                spacing: 12,
                children: [
                  Text(label, style: text.bodyMedium),
                  if (detail != null)
                    Text(
                      detail,
                      style: text.bodyMedium!.copyWith(
                        color: plain ? c.ink2 : color,
                        fontWeight: plain ? null : FontWeight.w600,
                      ),
                    ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// Where the slip would tear off the page.
class _TearLine extends CustomPainter {
  const _TearLine(this.color);
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..strokeWidth = 1;
    for (var x = 0.0; x < size.width; x += 9) {
      canvas.drawLine(Offset(x, .5), Offset(x + 5, .5), paint);
    }
  }

  @override
  bool shouldRepaint(_TearLine old) => old.color != color;
}

/// Small half circles along the upper edge, as on a slip torn from its block.
class _Perforated extends CustomClipper<Path> {
  const _Perforated();
  static const _radius = 3.5;
  static const _step = 13.0;

  @override
  Path getClip(Size size) {
    final slip = Path()
      ..addRRect(
        RRect.fromRectAndCorners(
          Offset.zero & size,
          bottomLeft: const Radius.circular(10),
          bottomRight: const Radius.circular(10),
        ),
      );
    final holes = Path();
    final count = (size.width / _step).floor();
    final first = (size.width - (count - 1) * _step) / 2;
    for (var i = 0; i < count; i++) {
      holes.addOval(
        Rect.fromCircle(center: Offset(first + i * _step, 0), radius: _radius),
      );
    }
    return Path.combine(PathOperation.difference, slip, holes);
  }

  @override
  bool shouldReclip(_Perforated old) => false;
}
