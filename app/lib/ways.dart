/// How the person wants a kind of work done: the card that proposes to keep it,
/// and the page with all that is kept.
library;

import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'chat.dart';
import 'client.dart';
import 'l10n/app_localizations.dart';
import 'offer.dart';
import 'theme.dart';

/// What becomes of [way]: `keep`, with [how] when the person changed the rules,
/// or `delete`. Whether the program took it.
typedef ControlWay = Future<bool> Function(
  Way way,
  String control, {
  String? how,
});

String? wayError(AppLocalizations t, String? code) => switch (code) {
  'limit' => t.wayLimit,
  'changed' => t.wayChanged,
  'lost' => t.answerNotSaved,
  _ => null,
};

class WayCard extends StatefulWidget {
  const WayCard({
    super.key,
    required this.way,
    required this.onControl,
    this.onEdit,
    this.editing = false,
    this.resting = false,
    this.error,
    this.place = '',
  });
  final Way way;
  final ControlWay onControl;

  /// Opens it where its words can be changed. Null where that is: on the page.
  final VoidCallback? onEdit;

  /// Begins with its words open.
  final bool editing;

  /// A press is on its way.
  final bool resting;
  final String? error;

  /// Which cards stand together.
  final String place;
  @override
  State<WayCard> createState() => _WayCardState();
}

/// As many characters as the program takes, counted as it counts them.
const _most = 800;

class _WayCardState extends State<WayCard> {
  late final rules = TextEditingController(text: widget.way.how);
  late bool editing = widget.editing;

  /// The rules as they were when the person began to change them.
  late String opened = widget.way.how;

  @override
  void initState() {
    super.initState();
    if (!editing) return;
    // Among many it may stand far down.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) unawaited(Scrollable.ensureVisible(context));
    });
  }

  @override
  void dispose() {
    rules.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    final how = rules.text.trim();
    if (how != widget.way.how) {
      final saved = await widget.onControl(widget.way, 'keep', how: how);
      // Not saved: the words stay open, and the card says so.
      if (!mounted || !saved) return;
    }
    setState(() => editing = false);
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context), c = SandyColors.of(context);
    final text = Theme.of(context).textTheme, way = widget.way;
    final written = rules.text.trim().runes.length;
    // What goes with a press, when it is not what the person began with.
    final old = !editing
        ? way.replaces
        : way.how == opened
        ? null
        : way.how;
    OfferButton button(String action, String label, VoidCallback? onPressed) =>
        OfferButton(
          'way-$action-${way.id}',
          label,
          widget.resting ? null : onPressed,
        );
    return OfferCard(
      icon: Icons.bookmark_border,
      title: way.kept ? way.name : t.wayAsk,
      place: (
        widget.place,
        way.id,
        way.revision,
        way.name,
        way.cases,
        way.how,
        way.replaces,
        way.kept,
        editing,
        t.localeName,
      ),
      error: widget.error,
      body: [
        if (!way.kept) ...[
          Text(way.name, style: text.titleSmall),
          const SizedBox(height: 8),
        ],
        OfferWords(
          heading: t.wayFor(way.cases),
          child: editing
              ? TextField(
                  key: Key('way-rules-${way.id}'),
                  controller: rules,
                  autofocus: true,
                  minLines: 3,
                  maxLines: 10,
                  // Nothing written now would be in what is being saved.
                  readOnly: widget.resting,
                  onChanged: (_) => setState(() {}),
                  style: text.bodyLarge,
                  decoration: InputDecoration(
                    labelText: t.wayRules,
                    counterText: '$written/$_most',
                    errorText: written > _most ? t.wayTooLong : null,
                  ),
                )
              : Text(way.how, style: text.bodyLarge),
        ),
        if (old != null) ...[
          const SizedBox(height: 8),
          OfferWords(
            heading: t.wayReplaces,
            child: Text(old, style: text.bodyMedium!.copyWith(color: c.ink2)),
          ),
        ],
        if (!editing) ...[
          const SizedBox(height: 12),
          if (way.kept)
            OfferDone(t.wayKept)
          else
            Text(t.wayNote, style: text.bodyMedium!.copyWith(color: c.ink2)),
        ],
      ],
      first: editing
          ? button(
              'save',
              t.waySave,
              written == 0 || written > _most ? null : _save,
            )
          : way.kept
          ? button('edit', t.wayEdit, widget.onEdit ?? _edit)
          : button('keep', t.wayKeep, () => widget.onControl(way, 'keep')),
      second: editing
          ? button('cancel', t.wayCancel, () => setState(() => editing = false))
          : button(
              'delete',
              way.kept ? t.scheduleDelete : t.scheduleNo,
              () => widget.onControl(way, 'delete'),
            ),
    );
  }

  void _edit() => setState(() {
    rules.text = opened = widget.way.how;
    editing = true;
  });
}

class WaysPage extends StatelessWidget {
  const WaysPage({
    super.key,
    required this.chat,
    required this.onControl,
    this.edit,
  });
  final Chat chat;
  final ControlWay onControl;

  /// The one whose words are open at once.
  final String? edit;
  @override
  Widget build(BuildContext context) => OfferPage(
    changes: chat,
    title: AppLocalizations.of(context).wayTitle,
    cards: (context) {
      final all = [...chat.ways.where((way) => way.kept)];
      return [
        for (final way in all)
          WayCard(
            key: ValueKey(way.id),
            way: way,
            editing: way.id == edit,
            place: all.map((one) => one.id).join(','),
            resting: chat.wayBusy.contains(way.id),
            error: wayError(
              AppLocalizations.of(context),
              chat.wayErrors[way.id],
            ),
            onControl: (way, control, {how}) async {
              final taken = await onControl(way, control, how: how);
              if (context.mounted && !chat.ways.any((one) => one.kept)) {
                Navigator.pop(context);
              }
              return taken;
            },
          ),
      ];
    },
  );
}
