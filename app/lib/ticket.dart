/// One question that needs a yes: send this, install this, share this. The
/// page shows the exact thing, the stub shows the terms and one button says
/// what it does. A ticket is good for one use, so an answer tears it.
library;

import 'dart:async';

import 'package:intl/intl.dart' show DateFormat;
import 'package:material_ui/material_ui.dart';

import 'l10n/app_localizations.dart';
import 'theme.dart';

enum Ask { send, install, share }

enum TicketState {
  open,

  /// The answer is on its way to the computer.
  saving,
  approved,
  declined,
  expired,

  /// Something in it changed after it was shown.
  changed,

  /// Approval is not possible now. The view carries the reason.
  blocked,

  /// The computer has not confirmed the answer.
  unsure,
}

typedef Party = ({String name, String address});
typedef Enclosure = ({String name, String note});
typedef Part = ({String name, String from, String size});

/// One term on the stub, such as the cost.
typedef Term = ({String label, String value});

/// The exact thing the answer is about.
sealed class TicketPage {
  const TicketPage();
}

class LetterPage extends TicketPage {
  const LetterPage({
    required this.from,
    required this.to,
    required this.body,
    this.cc = const [],
    this.bcc = const [],
    this.enclosures = const [],
  });
  final Party from;
  final List<Party> to;
  final List<Party> cc;
  final List<Party> bcc;
  final String body;
  final List<Enclosure> enclosures;
}

/// Everything that would be installed, and what it may touch.
class PartsPage extends TicketPage {
  const PartsPage({
    required this.purpose,
    required this.parts,
    required this.can,
    required this.cannot,
  });
  final String purpose;
  final List<Part> parts;
  final List<String> can;
  final List<String> cannot;
}

/// The exact words that would leave this computer.
class ExcerptPage extends TicketPage {
  const ExcerptPage({
    required this.purpose,
    required this.source,
    required this.words,
  });
  final String purpose;
  final String source;
  final String words;
}

class TicketView {
  const TicketView({
    required this.id,
    required this.ask,
    required this.title,
    required this.action,
    required this.page,
    required this.terms,
    required this.until,
    this.state = TicketState.open,
    this.answered,
    this.reason = '',
  });

  /// One preview. Anything that changes the page or the terms is another one.
  final String id;
  final Ask ask;
  final String title;

  /// What the button does, such as "Send to 2 people".
  final String action;
  final TicketPage page;
  final List<Term> terms;
  final DateTime until;
  final TicketState state;

  /// When the computer accepted the answer.
  final DateTime? answered;
  final String reason;
}

class Ticket extends StatefulWidget {
  const Ticket({
    super.key,
    required this.view,
    required this.onApprove,
    required this.onDecline,
    this.onEdit,
    this.onOptions,
    this.onReview,
    this.onCancel,
    this.now = DateTime.now,
  });
  final TicketView view;
  final VoidCallback onApprove;
  final VoidCallback onDecline;
  final VoidCallback? onEdit;
  final VoidCallback? onOptions;

  /// Asks for a fresh ticket after this one is no longer good.
  final VoidCallback? onReview;

  /// Takes back an approval that has not been used yet.
  final VoidCallback? onCancel;
  final DateTime Function() now;

  /// A press that was meant for something else cannot approve a ticket that
  /// appeared under it.
  static const settle = Duration(milliseconds: 700);

  @override
  State<Ticket> createState() => _TicketState();
}

/// Paper stays white in the dark theme, so everything on it is the light one.
const _c = SandyColors.light;
const _line = Color(0xFFD5DCD7);
const _notch = 8.0;

class _TicketState extends State<Ticket> {
  final _stub = GlobalKey();
  Timer? _settling;
  Timer? _expiry;
  bool _settled = false;

  /// Part of the page is out of sight.
  bool _folded = false;
  bool _whole = false;

  /// The button was pressed. The view answers later.
  bool _pressed = false;

  @override
  void initState() {
    super.initState();
    _start();
  }

  @override
  void didUpdateWidget(Ticket old) {
    super.didUpdateWidget(old);
    if (old.view.id != widget.view.id) {
      _whole = _folded = false;
      _start();
    } else if (old.view.state != widget.view.state) {
      _start();
    }
  }

  void _start() {
    _settling?.cancel();
    _expiry?.cancel();
    _settled = _pressed = false;
    if (widget.view.state != TicketState.open) return;
    _settling = Timer(Ticket.settle, () => setState(() => _settled = true));
    final left = widget.view.until.difference(widget.now());
    if (!left.isNegative) _expiry = Timer(left, () => setState(() {}));
  }

  @override
  void dispose() {
    _settling?.cancel();
    _expiry?.cancel();
    super.dispose();
  }

  TicketState get _state {
    final view = widget.view;
    if (view.state != TicketState.open) return view.state;
    if (!widget.now().isBefore(view.until)) return TicketState.expired;
    return _pressed ? TicketState.saving : TicketState.open;
  }

  void _showAll() {
    // The button changes its meaning, so it settles again.
    setState(() => _whole = true);
    _start();
  }

  void _approve() {
    if (_state != TicketState.open || !_settled) return;
    setState(() => _pressed = true);
    widget.onApprove();
  }

  String _time(DateTime time) =>
      DateFormat.Hm(Localizations.localeOf(context).languageCode)
          .format(time.toLocal());

  @override
  Widget build(BuildContext context) {
    final state = _state;
    final torn = switch (state) {
      TicketState.approved || TicketState.declined => true,
      _ => false,
    };
    final still = MediaQuery.disableAnimationsOf(context);
    return Align(
      alignment: AlignmentDirectional.topStart,
      heightFactor: 1,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 480),
        child: Theme(
          data: sandyTheme(Brightness.light),
          child: Builder(
            builder: (context) => TweenAnimationBuilder<double>(
              tween: Tween(end: torn ? 8 : 0),
              duration: still
                  ? Duration.zero
                  : const Duration(milliseconds: 220),
              curve: motionCurve,
              builder: (context, gap, _) => CustomPaint(
                painter: _TicketShape(_stub, gap),
                child: Material(
                  type: MaterialType.transparency,
                  child: Semantics(
                    container: true,
                    explicitChildNodes: true,
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        _page(context),
                        SizedBox(height: gap),
                        KeyedSubtree(
                          key: _stub,
                          child: Padding(
                            padding: const EdgeInsets.fromLTRB(24, 16, 24, 16),
                            child: _terms(context, state),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _page(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final page = Padding(
      padding: const EdgeInsets.fromLTRB(24, 22, 24, 18),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Semantics(
            header: true,
            child: Text(widget.view.title, style: text.titleLarge),
          ),
          const SizedBox(height: 12),
          ...switch (widget.view.page) {
            final LetterPage page => _letter(context, page),
            final PartsPage page => _parts(context, page),
            final ExcerptPage page => _excerpt(context, page),
          },
        ],
      ),
    );
    if (_whole) return page;
    // A long page folds. An answered one keeps only its beginning.
    final tall = MediaQuery.textScalerOf(context).scale(
      _state == TicketState.open || _state == TicketState.saving ? 720 : 200,
    );
    return NotificationListener<ScrollMetricsNotification>(
      onNotification: (notice) {
        final folded = notice.metrics.maxScrollExtent > 0;
        if (folded != _folded) {
          WidgetsBinding.instance.addPostFrameCallback((_) {
            if (mounted) setState(() => _folded = folded);
          });
        }
        return true;
      },
      child: ConstrainedBox(
        constraints: BoxConstraints(maxHeight: tall),
        child: ShaderMask(
          blendMode: BlendMode.dstIn,
          shaderCallback: (box) => LinearGradient(
            begin: Alignment.topCenter,
            end: Alignment.bottomCenter,
            stops: const [0, .8, 1],
            colors: [
              Colors.black,
              Colors.black,
              _folded ? Colors.transparent : Colors.black,
            ],
          ).createShader(box),
          child: SingleChildScrollView(
            primary: false,
            physics: const NeverScrollableScrollPhysics(),
            child: page,
          ),
        ),
      ),
    );
  }

  List<Widget> _letter(BuildContext context, LetterPage page) {
    final t = AppLocalizations.of(context);
    final text = Theme.of(context).textTheme;
    return [
      _parties(context, t.letterFrom, [page.from]),
      _parties(context, t.letterTo, page.to),
      if (page.cc.isNotEmpty) _parties(context, t.letterCopy, page.cc),
      if (page.bcc.isNotEmpty) _parties(context, t.letterHidden, page.bcc),
      const _Rule(),
      Text(page.body, style: text.bodyMedium),
      if (page.enclosures.isNotEmpty) const _Rule(),
      for (final file in page.enclosures) _file(context, file),
    ];
  }

  List<Widget> _parts(BuildContext context, PartsPage page) {
    final t = AppLocalizations.of(context);
    final text = Theme.of(context).textTheme;
    return [
      Text(page.purpose, style: text.bodyMedium),
      const _Rule(),
      for (final part in page.parts)
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(part.name, style: text.bodyMedium),
                    Text(
                      part.from,
                      style: text.bodySmall!.copyWith(color: _c.muted),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 16),
              Text(part.size, style: text.bodyMedium),
            ],
          ),
        ),
      const _Rule(),
      for (final (label, lines) in [
        (t.partsMay, page.can),
        (t.partsMayNot, page.cannot),
      ])
        if (lines.isNotEmpty)
          _Labelled(
            label: label,
            child: Text(lines.join('\n'), style: text.bodyMedium),
          ),
    ];
  }

  List<Widget> _excerpt(BuildContext context, ExcerptPage page) {
    final text = Theme.of(context).textTheme;
    return [
      Text(page.purpose, style: text.bodyMedium),
      const SizedBox(height: 12),
      Container(
        width: double.infinity,
        padding: const EdgeInsets.fromLTRB(12, 8, 12, 10),
        color: _c.docket,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(page.source, style: text.bodySmall!.copyWith(color: _c.muted)),
            Text(page.words, style: text.bodyMedium),
          ],
        ),
      ),
    ];
  }

  /// Every address in full, in letters that cannot be mistaken for others.
  Widget _parties(BuildContext context, String label, List<Party> parties) {
    final text = Theme.of(context).textTheme;
    return _Labelled(
      label: label,
      room: 250,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          for (final party in parties) ...[
            if (party.name.isNotEmpty) Text(party.name, style: text.bodyMedium),
            Padding(
              padding: const EdgeInsets.only(bottom: 4),
              child: Text(
                party.address,
                style: text.bodyMedium!.copyWith(fontFamily: monoFamily),
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _file(BuildContext context, Enclosure file) {
    final text = Theme.of(context).textTheme;
    final scale = MediaQuery.textScalerOf(context);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Padding(
            padding: EdgeInsets.only(top: scale.scale(2)),
            child: Icon(
              Icons.attach_file,
              size: scale.scale(18),
              color: _c.ink2,
            ),
          ),
          const SizedBox(width: 8),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(file.name, style: text.bodyMedium),
                Text(
                  file.note,
                  style: text.bodySmall!.copyWith(color: _c.muted),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _terms(BuildContext context, TicketState state) {
    final t = AppLocalizations.of(context);
    final view = widget.view;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        for (final term in view.terms)
          _Labelled(
            label: term.label,
            child: Text(
              term.value,
              style: Theme.of(context).textTheme.bodyMedium,
            ),
          ),
        if (state == TicketState.open || state == TicketState.saving) ...[
          _Labelled(
            label: t.ticketValid,
            child: Text(
              t.ticketUntil(_time(view.until)),
              style: Theme.of(context).textTheme.bodyMedium,
            ),
          ),
          const SizedBox(height: 12),
          _buttons(context, state),
        ] else ...[
          const SizedBox(height: 12),
          _outcome(context, state),
        ],
      ],
    );
  }

  Widget _buttons(BuildContext context, TicketState state) {
    final t = AppLocalizations.of(context);
    final view = widget.view;
    final hidden = _folded && !_whole;
    final busy = state == TicketState.saving;
    final main = FilledButton(
      key: const Key('ticket-main'),
      onPressed: busy
          ? null
          : hidden
          ? _showAll
          : _settled
          ? _approve
          : null,
      child: Text(
        busy
            ? t.ticketSaving
            : hidden
            ? t.ticketShowAll
            : view.action,
        textAlign: TextAlign.center,
      ),
    );
    final others = [
      if (widget.onOptions != null)
        TextButton(
          key: const Key('ticket-options'),
          onPressed: busy ? null : widget.onOptions,
          child: Text(t.ticketOptions),
        ),
      if (widget.onEdit != null)
        TextButton(
          key: const Key('ticket-edit'),
          onPressed: busy ? null : widget.onEdit,
          child: Text(t.ticketEdit),
        ),
      TextButton(
        key: const Key('ticket-decline'),
        onPressed: busy ? null : widget.onDecline,
        child: Text(switch (view.ask) {
          Ask.send => t.ticketNoSend,
          Ask.install => t.ticketNoInstall,
          Ask.share => t.ticketNoShare,
        }),
      ),
    ];
    return LayoutBuilder(
      builder: (context, box) {
        if (box.maxWidth < 400) {
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              main,
              const SizedBox(height: 4),
              Wrap(alignment: WrapAlignment.center, children: others),
            ],
          );
        }
        return Wrap(
          spacing: 4,
          runSpacing: 4,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [main, ...others],
        );
      },
    );
  }

  Widget _outcome(BuildContext context, TicketState state) {
    final t = AppLocalizations.of(context);
    final view = widget.view;
    final text = Theme.of(context).textTheme;
    final nothing = switch (view.ask) {
      Ask.send => t.nothingSent,
      Ask.install => t.nothingInstalled,
      Ask.share => t.nothingShared,
    };
    final (word, color, words) = switch (state) {
      TicketState.approved => (
        t.stampApproved,
        _c.accent,
        // An approval alone sends, installs or shares nothing.
        '${view.answered == null ? '' : t.approvedAt(_time(view.answered!))} '
            '${switch (view.ask) {
              Ask.send => t.notSentYet,
              Ask.install => t.notInstalledYet,
              Ask.share => t.notSharedYet,
            }}',
      ),
      TicketState.declined => (t.stampDeclined, _c.muted, nothing),
      TicketState.expired => (
        t.stampExpired,
        _c.attention,
        '${t.wasValidUntil(_time(view.until))} $nothing',
      ),
      TicketState.changed => (
        t.stampChanged,
        _c.attention,
        '${t.changedSinceShown} $nothing',
      ),
      TicketState.blocked => (
        t.stampBlocked,
        _c.attention,
        '${view.reason} $nothing',
      ),
      _ => (t.stampUnsure, _c.attention, t.answerUnconfirmed),
    };
    final action = switch (state) {
      TicketState.approved => (t.ticketCancel, widget.onCancel),
      TicketState.expired ||
      TicketState.changed => (t.ticketReview, widget.onReview),
      _ => ('', null),
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _Stamp(word, color),
        const SizedBox(height: 10),
        Semantics(
          liveRegion: true,
          child: Text(words.trim(), style: text.bodyMedium),
        ),
        const SizedBox(height: 4),
        Wrap(
          spacing: 4,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            if (action case (final label, final VoidCallback onPressed))
              state == TicketState.approved
                  ? TextButton(
                      key: const Key('ticket-next'),
                      onPressed: onPressed,
                      child: Text(label),
                    )
                  : FilledButton(
                      key: const Key('ticket-next'),
                      onPressed: onPressed,
                      child: Text(label),
                    ),
            if (_folded && !_whole)
              TextButton(
                key: const Key('ticket-whole'),
                onPressed: () => setState(() => _whole = true),
                child: Text(t.ticketShowAll),
              ),
          ],
        ),
      ],
    );
  }
}

class _Rule extends StatelessWidget {
  const _Rule();

  @override
  Widget build(BuildContext context) => const Padding(
    padding: EdgeInsets.symmetric(vertical: 12),
    child: Divider(color: _line),
  );
}

/// A label in its own column, or above a value that needs more [room].
class _Labelled extends StatelessWidget {
  const _Labelled({required this.label, required this.child, this.room = 120});
  final String label;
  final Widget child;
  final double room;

  @override
  Widget build(BuildContext context) {
    final scale = MediaQuery.textScalerOf(context);
    final name = Text(
      label,
      style: Theme.of(context).textTheme.bodyMedium!.copyWith(color: _c.muted),
    );
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: MergeSemantics(
        child: LayoutBuilder(
          builder: (context, box) =>
              box.maxWidth - scale.scale(92) - 8 < scale.scale(room)
              ? Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [name, child],
                )
              : Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    SizedBox(width: scale.scale(92), child: name),
                    const SizedBox(width: 8),
                    Expanded(child: child),
                  ],
                ),
        ),
      ),
    );
  }
}

/// The mark on an answered ticket.
class _Stamp extends StatelessWidget {
  const _Stamp(this.word, this.color);
  final String word;
  final Color color;

  @override
  Widget build(BuildContext context) => Transform.rotate(
    angle: -.045,
    alignment: Alignment.centerLeft,
    child: Container(
      padding: const EdgeInsets.fromLTRB(12, 3, 12, 4),
      decoration: BoxDecoration(
        border: Border.all(color: color, width: 2),
        borderRadius: BorderRadius.circular(4),
      ),
      child: Text(
        word,
        style: Theme.of(context).textTheme.titleLarge!
            .copyWith(color: color, height: 1.25),
      ),
    ),
  );
}

/// White paper with a notch on both sides where it tears.
class _TicketShape extends CustomPainter {
  const _TicketShape(this.stub, this.gap);
  final GlobalKey stub;
  final double gap;

  @override
  void paint(Canvas canvas, Size size) {
    final box = stub.currentContext?.findRenderObject() as RenderBox?;
    final seam = size.height - (box?.size.height ?? 0);
    Path part(Rect rect, double top, double bottom, double cut) => Path.combine(
      PathOperation.difference,
      Path()..addRRect(
        RRect.fromRectAndCorners(
          rect,
          topLeft: Radius.circular(top),
          topRight: Radius.circular(top),
          bottomLeft: Radius.circular(bottom),
          bottomRight: Radius.circular(bottom),
        ),
      ),
      Path()
        ..addOval(Rect.fromCircle(center: Offset(0, cut), radius: _notch))
        ..addOval(
          Rect.fromCircle(center: Offset(size.width, cut), radius: _notch),
        ),
    );
    final upper = seam - gap;
    // The notches are holes, so no shadow falls into them.
    canvas.save();
    canvas.clipPath(
      Path.combine(
        PathOperation.difference,
        Path()..addRect((Offset.zero & size).inflate(48)),
        Path()
          ..addRect(Rect.fromLTRB(0, upper, size.width, seam))
          ..addOval(Rect.fromCircle(center: Offset(0, upper), radius: _notch))
          ..addOval(Rect.fromCircle(center: Offset(0, seam), radius: _notch))
          ..addOval(
            Rect.fromCircle(center: Offset(size.width, upper), radius: _notch),
          )
          ..addOval(
            Rect.fromCircle(center: Offset(size.width, seam), radius: _notch),
          ),
      ),
    );
    final parts = [
      part(Rect.fromLTRB(0, 0, size.width, upper), 2, 0, upper),
      part(Rect.fromLTRB(0, seam, size.width, size.height), 0, 10, seam),
    ];
    for (final (color, down, blur) in [
      (const Color(0x26000000), 6.0, 10.0),
      (const Color(0x1F000000), 1.0, 1.5),
    ]) {
      for (final path in parts) {
        canvas.drawPath(
          path.shift(Offset(0, down)),
          Paint()
            ..color = color
            ..maskFilter = MaskFilter.blur(BlurStyle.normal, blur),
        );
      }
    }
    canvas.restore();
    for (final path in parts) {
      canvas.drawPath(path, Paint()..color = const Color(0xFFFFFFFF));
    }
    if (gap > 0) return;
    final dash = Paint()
      ..color = const Color(0xFFB4C1B9)
      ..strokeWidth = 1.5;
    for (var x = _notch + 6; x < size.width - _notch - 6; x += 9) {
      canvas.drawLine(Offset(x, seam), Offset(x + 5, seam), dash);
    }
  }

  @override
  bool shouldRepaint(_TicketShape old) => old.gap != gap || old.stub != stub;
}
