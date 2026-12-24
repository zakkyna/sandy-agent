/// Two offers side by side, with the one answer on top. Every figure opens the
/// exact words it was read from.
library;

import 'package:intl/intl.dart' show NumberFormat;
import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'result.dart';
import 'theme.dart';

/// One figure and the words in the offer that say it.
class Quoted {
  const Quoted(this.amount, this.words);

  /// Worked out by Sandy from the lines above, so it has no words of its own.
  const Quoted.sum(int this.amount) : words = '';

  /// The offer does not say.
  const Quoted.missing() : amount = null, words = '';
  final int? amount;
  final String words;
}

class OfferLine {
  const OfferLine(this.label, this.values, {this.total = false});
  final String label;

  /// One per offer, in the order of the names.
  final List<Quoted> values;
  final bool total;
}

/// What the figures allow Sandy to say.
sealed class Verdict {
  const Verdict();
}

class Cheaper extends Verdict {
  const Cheaper(this.name, this.saving);
  final String name;
  final int saving;
}

class SamePrice extends Verdict {
  const SamePrice();
}

/// [name] wins while its missing charge stays under [limit].
class Depends extends Verdict {
  const Depends(this.name, this.missing, this.limit);
  final String name;
  final String missing;
  final int limit;
}

class NotComparable extends Verdict {
  const NotComparable();
}

class ComparisonView {
  const ComparisonView({
    required this.id,
    required this.title,
    required this.names,
    required this.files,
    required this.verdict,
    required this.lines,
    this.open = const [],
    this.checks = const [],
  });
  final String id;
  final String title;
  final List<String> names;

  /// The file behind each name.
  final List<String> files;
  final Verdict verdict;
  final List<OfferLine> lines;

  /// What is still unknown, one sentence each.
  final List<String> open;

  /// What was checked, one sentence each.
  final List<String> checks;
}

class ComparisonSheet extends StatefulWidget {
  const ComparisonSheet({super.key, required this.view, this.onAsk});
  final ComparisonView view;

  /// Asks Sandy to find out what is missing. Null when nothing can be asked.
  final VoidCallback? onAsk;

  @override
  State<ComparisonSheet> createState() => _ComparisonSheetState();
}

const _ink = Color(0xFF14241F);
const _muted = Color(0xFF5C6B64);
const _line = Color(0xFFD5DCD7);

class _ComparisonSheetState extends State<ComparisonSheet> {
  /// The figure whose words are shown, as line and offer.
  (int, int)? _shown;

  String _money(int amount) =>
      'Rp${NumberFormat.decimalPattern(Localizations.localeOf(context).languageCode).format(amount)}';

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    final text = Theme.of(context).textTheme;
    final view = widget.view;
    final paper = text.apply(bodyColor: _ink, displayColor: _ink);

    return Align(
      alignment: AlignmentDirectional.topStart,
      heightFactor: 1,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 640),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Paper(
              child: Padding(
                padding: const EdgeInsets.fromLTRB(24, 24, 24, 36),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    _answer(context, paper),
                    const SizedBox(height: 16),
                    _table(context, paper),
                  ],
                ),
              ),
            ),
            Transform.translate(
              offset: const Offset(0, -16),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 12),
                child: DocketSlip(
                  color: view.open.isEmpty ? c.docket : c.attentionGround,
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      if (view.open.isNotEmpty) ...[
                        Text(
                          t.stillUnknown,
                          style: text.titleMedium!.copyWith(color: c.attention),
                        ),
                        const SizedBox(height: 4),
                        for (final fact in view.open)
                          _point(
                            context,
                            Icons.help_outline,
                            fact,
                            c.attention,
                          ),
                        const SizedBox(height: 8),
                      ],
                      for (final check in view.checks)
                        _point(context, Icons.check, check, c.accent),
                      if (widget.onAsk != null && view.open.isNotEmpty)
                        Align(
                          alignment: AlignmentDirectional.centerStart,
                          child: Padding(
                            padding: const EdgeInsets.only(top: 8),
                            child: FilledButton(
                              key: const Key('ask-missing'),
                              onPressed: widget.onAsk,
                              child: Text(t.askSupplier),
                            ),
                          ),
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
  }

  Widget _point(
    BuildContext context,
    IconData icon,
    String words,
    Color color,
  ) {
    final scale = MediaQuery.textScalerOf(context);
    return Padding(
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
            child: Text(words, style: Theme.of(context).textTheme.bodyMedium),
          ),
        ],
      ),
    );
  }

  /// The sentence a person would say first.
  Widget _answer(BuildContext context, TextTheme paper) {
    final t = AppLocalizations.of(context);
    final (caption, figure, after) = switch (widget.view.verdict) {
      Cheaper(:final name, :final saving) => (
        t.offerCheaper(name),
        _money(saving),
        '',
      ),
      SamePrice() => ('', t.offersSame, ''),
      Depends(:final name, :final missing, :final limit) => (
        t.offerWinsBelow(name, missing),
        _money(limit),
        t.offerTieAt(_money(limit)),
      ),
      NotComparable() => ('', t.offersOpen, ''),
    };
    final marked = widget.view.verdict is Cheaper;
    return MergeSemantics(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            widget.view.title,
            style: paper.bodySmall!.copyWith(color: _muted),
          ),
          if (caption.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 8),
              child: Text(caption, style: paper.titleMedium),
            ),
          Container(
            margin: const EdgeInsets.only(top: 2),
            color: marked ? marker : null,
            child: figure.startsWith('Rp')
                ? FittedBox(
                    fit: BoxFit.scaleDown,
                    child: Text(figure, style: paper.headlineMedium),
                  )
                : Text(figure, style: paper.titleLarge),
          ),
          if (after.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(top: 4),
              child: Text(after, style: paper.bodyMedium),
            ),
        ],
      ),
    );
  }

  String _written(Quoted value) {
    final t = AppLocalizations.of(context);
    return switch (value.amount) {
      null => t.notStated,
      0 => t.free,
      final amount => _money(amount),
    };
  }

  Widget _table(BuildContext context, TextTheme paper) {
    final t = AppLocalizations.of(context);
    final view = widget.view;
    final scale = MediaQuery.textScalerOf(context);
    final strong = paper.bodyMedium!.copyWith(fontWeight: FontWeight.w600);
    // A figure is never broken over two lines, so its column is measured.
    var column = 0.0;
    for (final words in [
      ...view.names,
      for (final line in view.lines) ...line.values.map(_written),
    ]) {
      final painter = TextPainter(
        text: TextSpan(text: words, style: strong),
        textDirection: Directionality.of(context),
        textScaler: scale,
        maxLines: 1,
      )..layout();
      if (painter.width > column) column = painter.width;
      painter.dispose();
    }
    column += 16;

    return LayoutBuilder(
      builder: (context, box) {
        final beside =
            box.maxWidth - column * view.names.length >= scale.scale(72);
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (beside)
              Padding(
                padding: const EdgeInsets.only(bottom: 6),
                child: Row(
                  mainAxisAlignment: MainAxisAlignment.end,
                  children: [
                    for (final name in view.names)
                      SizedBox(
                        width: column,
                        child: Text(
                          name,
                          textAlign: TextAlign.end,
                          style: strong,
                        ),
                      ),
                  ],
                ),
              ),
            for (final (i, line) in view.lines.indexed) ...[
              const Divider(color: _line),
              if (beside)
                Row(
                  children: [
                    Expanded(
                      child: Text(
                        line.label,
                        style: line.total ? strong : paper.bodyMedium,
                      ),
                    ),
                    for (final (j, value) in line.values.indexed)
                      SizedBox(
                        width: column,
                        child: _value(context, paper, line, value, (i, j)),
                      ),
                  ],
                )
              else ...[
                Padding(
                  padding: const EdgeInsets.only(top: 10),
                  child: Text(line.label, style: strong),
                ),
                // Name and figure share a row, or take one each.
                for (final (j, value) in line.values.indexed)
                  Wrap(
                    alignment: WrapAlignment.spaceBetween,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    spacing: 16,
                    children: [
                      Text(view.names[j], style: paper.bodyMedium),
                      _value(context, paper, line, value, (i, j)),
                    ],
                  ),
              ],
              if (_shown case (final row, final column) when row == i)
                _words(context, paper, line.values[column], column),
            ],
            if (view.lines.any((l) => l.values.any((v) => v.words.isNotEmpty)))
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text(
                  t.pressFigure,
                  style: paper.bodySmall!.copyWith(color: _muted),
                ),
              ),
          ],
        );
      },
    );
  }

  Widget _value(
    BuildContext context,
    TextTheme paper,
    OfferLine line,
    Quoted value,
    (int, int) at,
  ) {
    final c = SandyColors.light;
    // A figure too long for the page gets smaller, never cut.
    final label = FittedBox(
      fit: BoxFit.scaleDown,
      alignment: AlignmentDirectional.centerEnd,
      child: Text(
        _written(value),
        maxLines: 1,
        softWrap: false,
        style: paper.bodyMedium!.copyWith(
          fontWeight: line.total ? FontWeight.w600 : null,
          color: value.amount == null
              ? c.attention
              : value.words.isEmpty
              ? null
              : c.accent,
        ),
      ),
    );
    if (value.words.isEmpty) {
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 13),
        child: label,
      );
    }
    return Semantics(
      button: true,
      expanded: _shown == at,
      child: InkWell(
        key: Key('words-${at.$1}-${at.$2}'),
        onTap: () => setState(() => _shown = _shown == at ? null : at),
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 48, minWidth: 48),
          child: Align(
            alignment: AlignmentDirectional.centerEnd,
            widthFactor: 1,
            heightFactor: 1,
            child: label,
          ),
        ),
      ),
    );
  }

  /// The exact words, from the exact file.
  Widget _words(
    BuildContext context,
    TextTheme paper,
    Quoted value,
    int column,
  ) => Semantics(
    liveRegion: true,
    child: Container(
      margin: const EdgeInsets.only(bottom: 12),
      padding: const EdgeInsets.fromLTRB(12, 8, 12, 10),
      color: SandyColors.light.docket,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            AppLocalizations.of(context).writtenIn(widget.view.files[column]),
            style: paper.bodySmall!.copyWith(color: _muted),
          ),
          Text(value.words, style: paper.bodyMedium),
        ],
      ),
    ),
  );
}
