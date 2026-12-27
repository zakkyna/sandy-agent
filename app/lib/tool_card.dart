/// The decision to keep one reviewed tool in this chat, beside the request
/// that needs it. The record below the answer is also where it can be removed.
library;

import 'dart:async';

import 'package:intl/intl.dart' show DateFormat, NumberFormat;
import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'files.dart' show computerName;
import 'l10n/app_localizations.dart';
import 'offer.dart';
import 'theme.dart';

class ToolConsent extends StatefulWidget {
  const ToolConsent({
    super.key,
    required this.question,
    required this.computer,
    required this.place,
    required this.unavailable,
    required this.resting,
    required this.lost,
    required this.onAnswer,
  });

  final ToolQuestion question;
  final String computer, place;
  final bool unavailable, resting, lost;
  final ValueChanged<bool> onAnswer;

  @override
  State<ToolConsent> createState() => _ToolConsentState();
}

class _ToolConsentState extends State<ToolConsent> {
  Timer? _expiry;
  bool _details = false;
  Object _preview = Object();

  @override
  void initState() {
    super.initState();
    _watchDeadline();
  }

  void _watchDeadline() {
    _expiry?.cancel();
    final remaining = widget.question.expiresAt.difference(DateTime.now());
    if (remaining > Duration.zero) {
      _expiry = Timer(remaining, () => setState(() {}));
    }
  }

  @override
  void didUpdateWidget(ToolConsent old) {
    super.didUpdateWidget(old);
    if (old.question.identity != widget.question.identity) {
      _preview = Object();
      _details = false;
      _watchDeadline();
    }
  }

  @override
  void dispose() {
    _expiry?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final text = Theme.of(context).textTheme;
    final q = widget.question, id = q.questionId;
    final count = NumberFormat.decimalPattern(t.localeName);
    String bytes(int size) => t.toolBytes(count.format(size));
    final computer = computerName(t, widget.computer);
    final deadline = DateFormat.yMMMd(t.localeName)
        .add_Hms()
        .format(q.expiresAt);
    final expired = q.expired(DateTime.now());
    final waiting = widget.unavailable || widget.resting;
    // Bind the press to this preview. Reading widget.onAnswer at tap time
    // could approve a replacement that arrived while the finger was down.
    final answer = widget.onAnswer;
    return OfferCard(
      // Dispose the old gesture recognizers even if a finger stays down
      // longer than the ordinary delay after a card moves.
      key: ValueKey((
        _preview,
        widget.place,
        t.localeName,
        computer,
        _details,
        expired,
        waiting,
        widget.lost,
      )),
      icon: Icons.build_outlined,
      title: t.toolAsk(q.name),
      place: widget.place,
      body: [
        Text(q.purpose),
        const SizedBox(height: 8),
        Text(t.toolPublisher(q.publisher, q.version), style: text.bodySmall),
        Text(t.toolLocal(computer, bytes(q.size)), style: text.bodySmall),
        const SizedBox(height: 12),
        OfferWords(
          heading: t.toolSelected,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              for (final file in q.files)
                Text('${file.name} · ${bytes(file.size)}'),
            ],
          ),
        ),
        const SizedBox(height: 8),
        OfferWords(heading: t.toolOutput, child: Text(q.output)),
        const SizedBox(height: 12),
        Text(t.toolScope),
        const SizedBox(height: 8),
        Text(t.toolDeclineEffect),
        _toggle(t, id, _details, () => setState(() => _details = !_details)),
        if (_details)
          for (final (label, value) in [
            (t.toolSource, q.source),
            (t.toolLicense, q.license),
            (t.toolAccepts, q.accepts.join(', ')),
            (t.toolProduces, q.produces.join(', ')),
            (t.toolDigest, q.digest),
            for (final file in q.files)
              (file.name, '${file.mediaType}\n${file.digest}'),
          ]) ...[
            Text(label, style: text.labelMedium),
            _literal(context, value),
            const SizedBox(height: 8),
          ],
        if (!expired)
          Text(
            t.toolDeadline('$deadline ${q.expiresAt.timeZoneName}'),
            style: text.bodySmall,
          ),
      ],
      first: OfferButton(
        'yes-$id',
        t.toolAllow,
        waiting || expired ? null : () => answer(true),
      ),
      second: OfferButton(
        'no-$id',
        t.toolDecline,
        waiting ? null : () => answer(false),
      ),
      error: widget.unavailable
          ? t.toolOffline
          : expired
          ? t.toolExpired
          : widget.lost
          ? t.toolUnknownAnswer
          : null,
    );
  }
}

Widget _toggle(AppLocalizations t, String id, bool open, VoidCallback toggle) =>
    Align(
      alignment: AlignmentDirectional.centerStart,
      child: TextButton(
        key: Key('tool-details-$id'),
        onPressed: toggle,
        child: Text(open ? t.toolHide : t.toolDetails),
      ),
    );

Widget _literal(BuildContext context, String value) => SelectableText(
  value,
  textDirection: TextDirection.ltr,
  style: Theme.of(context).textTheme.bodySmall!
      .copyWith(fontFamily: monoFamily),
);

class ToolRecord extends StatefulWidget {
  const ToolRecord({
    super.key,
    required this.setup,
    required this.unavailable,
    required this.resting,
    required this.lost,
    required this.onRemove,
  });

  final ToolSetup setup;
  final bool unavailable, resting, lost;
  final VoidCallback onRemove;

  @override
  State<ToolRecord> createState() => _ToolRecordState();
}

class _ToolRecordState extends State<ToolRecord> {
  bool _confirm = false;
  bool _details = false;

  @override
  void didUpdateWidget(ToolRecord old) {
    super.didUpdateWidget(old);
    final before = old.setup, now = widget.setup;
    if (before.digest != now.digest ||
        before.status != now.status ||
        before.toolId != now.toolId ||
        before.version != now.version ||
        before.name != now.name) {
      _confirm = false;
      _details = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final setup = widget.setup, id = setup.questionId;
    final release = '${setup.name} ${setup.version}';
    final waiting = widget.unavailable || widget.resting;
    if (setup.canRemove && _confirm) {
      return OfferCard(
        key: ValueKey((id, t.localeName, waiting, widget.lost, _details)),
        icon: Icons.delete_outline,
        title: t.toolRemoveAsk(release),
        place: id,
        body: [
          Text(t.toolRemoveEffect),
          _toggle(t, id, _details, () => setState(() => _details = !_details)),
          if (_details)
            OfferWords(
              heading: t.toolDigest,
              child: _literal(context, setup.digest),
            ),
        ],
        first: OfferButton(
          'confirm-remove-$id',
          t.remove,
          waiting ? null : widget.onRemove,
        ),
        second: OfferButton(
          'keep-tool-$id',
          t.cancel,
          widget.resting ? null : () => setState(() => _confirm = false),
        ),
        error: widget.unavailable
            ? t.toolOffline
            : widget.lost
            ? t.toolUnknownRemoval
            : null,
      );
    }
    final words = switch (setup.status) {
      ToolStatus.ready => t.toolReady(release),
      ToolStatus.declined => t.toolDeclined(release),
      ToolStatus.canceled => t.toolCanceled(release),
      ToolStatus.unavailable => t.toolUnavailable(release),
      ToolStatus.uncertain => t.toolUncertain(release),
      ToolStatus.removed => t.toolRemoved(release),
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Semantics(
          liveRegion: true,
          child: Text(
            widget.unavailable && setup.canRemove ? t.toolOffline : words,
          ),
        ),
        if (setup.canRemove)
          TextButton(
            key: Key('remove-tool-$id'),
            onPressed: waiting ? null : () => setState(() => _confirm = true),
            child: Text(t.toolRemove),
          ),
      ],
    );
  }
}
