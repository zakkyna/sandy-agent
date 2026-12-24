/// A finished file as the person gets it: the real page and a docket that says
/// what was checked.
library;

import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'composer.dart' show isDesktop;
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

  /// Where the new value stands on the first page, as shares of its size.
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
    this.changes = const [],
    this.checks = const [],
    this.pageRatio = 842 / 595,
  });
  final String id;
  final int version;
  final String title;
  final ResultState state;

  /// The file it was made from.
  final String source;
  final int items;
  final List<Change> changes;
  final List<Check> checks;

  /// Height of the page for a width of one.
  final double pageRatio;
}

/// What the host's checks mean to the person, in the order they matter.
enum Finding { request, others, complete, readable, original, more }

const _findings = {
  'instruction_grounded': Finding.request,
  'proposal_matches_instruction': Finding.request,
  'amounts': Finding.request,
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

const _marker = Color(0xFFFFE08A);

/// The page and its docket as one object, with the actions under it.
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
        return SizedBox(
          width: width,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              AnimatedBuilder(
                animation: _hand,
                builder: (context, child) => Opacity(
                  opacity: laid.value,
                  child: Transform.translate(
                    offset: Offset(0, 14 * (1 - laid.value)),
                    child: child,
                  ),
                ),
                child: Column(
                  children: [
                    _Page(
                      result: result,
                      page: widget.page,
                      width: width,
                      dimmed: !current,
                      sweep: _part(.4, 1),
                      onOpen: current ? widget.onOpen : null,
                    ),
                    Transform.translate(
                      offset: const Offset(0, -_overlap),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 12),
                        child: _Docket(
                          result: result,
                          onOlder: result.version > 1 ? widget.onOlder : null,
                        ),
                      ),
                    ),
                  ],
                ),
              ),
              Wrap(
                spacing: 8,
                runSpacing: 4,
                children: [
                  if (current)
                    FilledButton(
                      key: const Key('open-result'),
                      onPressed: widget.onOpen,
                      child: Text(t.openFile),
                    )
                  else
                    FilledButton(
                      key: const Key('redo-result'),
                      onPressed: widget.onRedo,
                      child: Text(
                        result.state == ResultState.outdated
                            ? t.makeAgain
                            : t.openChecked,
                      ),
                    ),
                  if (current && widget.onSave != null)
                    TextButton(
                      key: const Key('save-result'),
                      onPressed: widget.onSave,
                      child: Text(t.saveCopy),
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
        );
      },
    );
  }
}

/// How far the docket reaches over the lower edge of the page.
const _overlap = 16.0;

/// The upper part of the real page, or the part that changed.
class _Page extends StatelessWidget {
  const _Page({
    required this.result,
    required this.page,
    required this.width,
    required this.dimmed,
    required this.sweep,
    required this.onOpen,
  });
  final ResultView result;
  final ImageProvider? page;
  final double width;
  final bool dimmed;
  final Animation<double> sweep;
  final VoidCallback? onOpen;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final full = width * result.pageRatio;
    final shown = math.min(full, (width * .44).clamp(176.0, 280.0));
    // The part in view follows the first change, minus what the docket covers.
    final change = result.changes.map((c) => c.at).nonNulls.firstOrNull;
    final visible = shown - _overlap - 12;
    final top = change == null || change.bottom * full < visible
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
            decoration: const BoxDecoration(
              color: Color(0xFFFFFFFF),
              borderRadius: BorderRadius.all(Radius.circular(2)),
              boxShadow: [
                BoxShadow(
                  color: Color(0x26000000),
                  blurRadius: 18,
                  offset: Offset(0, 6),
                ),
                BoxShadow(
                  color: Color(0x1F000000),
                  blurRadius: 2,
                  offset: Offset(0, 1),
                ),
              ],
            ),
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
      ..color = _marker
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

/// The slip that says what was checked, torn off along its upper edge.
class _Docket extends StatelessWidget {
  const _Docket({required this.result, required this.onOlder});
  final ResultView result;
  final VoidCallback? onOlder;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final scale = MediaQuery.textScalerOf(context);
    final sound = result.state == ResultState.checked;
    final ground = sound ? c.docket : c.attentionGround;

    final lines = docketLines(result.checks);
    final checks = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        if (!sound)
          Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: Text(switch (result.state) {
              ResultState.incomplete => t.notAllChecked,
              ResultState.outdated => t.resultOutdated,
              _ => t.resultChangedOutside,
            }, style: text.titleMedium!.copyWith(color: c.attention)),
          ),
        for (final line in lines) _LineView(line: line, result: result),
      ],
    );
    final headline = _headline(context);

    return ClipPath(
      clipper: const _Perforated(),
      child: ColoredBox(
        color: ground,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(20, 24, 20, 14),
          child: LayoutBuilder(
            builder: (context, constraints) {
              final wide = constraints.maxWidth >= scale.scale(500);
              return Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  if (wide)
                    Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        SizedBox(
                          width: constraints.maxWidth * .38,
                          child: headline,
                        ),
                        const SizedBox(width: 20),
                        Expanded(child: checks),
                      ],
                    )
                  else ...[
                    headline,
                    const SizedBox(height: 16),
                    checks,
                  ],
                  const SizedBox(height: 10),
                  Wrap(
                    spacing: 16,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      Text(
                        result.source.isEmpty
                            ? t.versionNumber(result.version)
                            : t.versionFrom(result.version, result.source),
                        style: text.bodySmall!.copyWith(color: c.ink2),
                      ),
                      if (onOlder != null)
                        InkWell(
                          key: const Key('older-result'),
                          onTap: onOlder,
                          child: ConstrainedBox(
                            constraints: BoxConstraints(
                              minHeight: isDesktop(Theme.of(context).platform)
                                  ? 32
                                  : 48,
                            ),
                            child: Center(
                              widthFactor: 1,
                              child: Text(
                                t.olderVersion(result.version - 1),
                                style: text.bodySmall!.copyWith(
                                  color: c.accent,
                                  decoration: TextDecoration.underline,
                                  decorationColor: c.accent,
                                ),
                              ),
                            ),
                          ),
                        ),
                    ],
                  ),
                ],
              );
            },
          ),
        ),
      ),
    );
  }

  /// The one thing the person asked for, in large type.
  Widget _headline(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final changes = result.changes;
    if (changes.isEmpty) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(t.itemsInList(result.items), style: text.titleLarge),
          Text(t.asInSource, style: text.bodySmall!.copyWith(color: c.ink2)),
        ],
      );
    }
    Widget was(Change change) => Text(
      t.wasAmount(change.before),
      style: text.bodySmall!.copyWith(color: c.ink2),
    );
    if (changes.length == 1) {
      final change = changes.single;
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(change.name, style: text.labelLarge),
          FittedBox(
            fit: BoxFit.scaleDown,
            child: Text(change.after, style: text.headlineMedium),
          ),
          was(change),
        ],
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        for (final change in changes.take(3))
          Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(change.name, style: text.bodyMedium),
                Wrap(
                  spacing: 8,
                  crossAxisAlignment: WrapCrossAlignment.end,
                  children: [
                    Text(
                      change.after,
                      style: text.titleLarge!.copyWith(height: 1.2),
                    ),
                    was(change),
                  ],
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
      Finding.others => t.checkOthers,
      Finding.complete => t.checkComplete,
      Finding.readable => t.checkReadable,
      Finding.original => t.checkOriginal,
      Finding.more => t.checkMore,
    };
    final scale = MediaQuery.textScalerOf(context);
    Check? named(String name) =>
        line.checks.where((c) => c.name == name).firstOrNull;
    final count = named('unchanged_rows') ?? named('row_count');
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
