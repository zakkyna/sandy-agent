/// Local-only views. The normal application imports neither this library nor
/// a phone transport. A test must supply both ends of the invitation.
library;

import 'dart:async';

import 'package:flutter/foundation.dart' show kDebugMode;
import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'l10n/app_localizations.dart';
import 'main.dart';
import 'offer.dart';
import 'phone.dart';
import 'theme.dart';

/// Leave the editor mounted while offline. Drop the entire navigator, even an
/// open preview or settings sheet, as soon as the phone loses its grant.
class PhoneTrial extends StatelessWidget {
  const PhoneTrial({
    super.key,
    required this.phone,
    required this.connect,
    this.languages,
    this.themeMode = ThemeMode.system,
  });

  final PhoneClient phone;
  final VoidCallback connect;
  final List<String>? languages;
  final ThemeMode themeMode;

  @override
  Widget build(BuildContext context) => SandyApp(
    key: ObjectKey(phone),
    store: phone.drafts,
    host: phone,
    onSend: phone.exchange,
    deviceLanguages: languages,
    themeMode: themeMode,
    trialBuilder: (context, navigator) => ListenableBuilder(
      listenable: phone,
      builder: (context, _) {
        final text = AppLocalizations.of(context);
        final state = phone.state;
        if (phone.chat == null) {
          final title = switch (state) {
            PhoneState.unpaired => text.phoneStart,
            PhoneState.connecting => text.phoneOpening,
            PhoneState.compare => text.phoneMatch,
            PhoneState.expired => text.phoneExpired,
            PhoneState.declined => text.phoneDenied,
            PhoneState.removed => text.phoneRemoved,
            PhoneState.cleanupFailed => text.phoneCleanup,
            _ => text.phoneLost,
          };
          return _Page([
            if (state != PhoneState.unpaired) _Title(title),
            if (phone.number case final digits?) ...[
              _Digits(digits),
              Text(text.phoneConfirmOnComputer),
              Text(text.phoneScope),
            ] else if (state == PhoneState.unpaired)
              FilledButton(onPressed: connect, child: Text(text.phoneStart))
            else if (state == PhoneState.cleanupFailed)
              FilledButton(
                onPressed: phone.retryCleanup,
                child: Text(text.retry),
              )
            else if (state != PhoneState.connecting &&
                state != PhoneState.removed)
              FilledButton(onPressed: connect, child: Text(text.retry)),
          ]);
        }
        final offline = state == PhoneState.offline;
        final lines = [
          if (offline)
            text.phoneOffline(
              MaterialLocalizations.of(context)
                  .formatTimeOfDay(TimeOfDay.fromDateTime(phone.lastContact!)),
            )
          else if (state == PhoneState.connecting)
            text.phoneOpening,
          if (phone.waitingForStop)
            text.phoneStopPending
          else if (phone.unconfirmed)
            text.phonePending,
        ];
        final colors = SandyColors.of(context);
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (lines.isNotEmpty)
              Material(
                color: colors.attentionGround,
                child: SafeArea(
                  bottom: false,
                  child: Padding(
                    padding: const EdgeInsets.symmetric(
                      horizontal: 16,
                      vertical: 8,
                    ),
                    child: Wrap(
                      spacing: 12,
                      crossAxisAlignment: WrapCrossAlignment.center,
                      children: [
                        Semantics(
                          liveRegion: true,
                          child: Text(
                            lines.join('\n'),
                            style: TextStyle(color: colors.attention),
                          ),
                        ),
                        if (offline)
                          TextButton(
                            onPressed: connect,
                            child: Text(text.phoneReconnect),
                          ),
                      ],
                    ),
                  ),
                ),
              ),
            Expanded(
              child: ReadOnlyOffers(
                note: text.phoneManageOnComputer,
                child: navigator!,
              ),
            ),
          ],
        );
      },
    ),
  );
}

/// The computer alone compares the digits, grants access and removes a phone.
/// A failed press is never repeated. A fresh list is the source of truth.
class PhoneOwnerTrial extends StatefulWidget {
  PhoneOwnerTrial({
    required this.host,
    required this.generation,
    required this.offer,
    this.now = DateTime.now,
  }) : super(key: ValueKey((host, generation)));
  final HostClient host;
  final String generation;
  final ValueChanged<PhoneCode> offer;
  final DateTime Function() now;

  @override
  State<PhoneOwnerTrial> createState() => _PhoneOwnerTrialState();
}

class _PhoneOwnerTrialState extends State<PhoneOwnerTrial> {
  PhonesReply? _list;
  Timer? _timer;
  bool _busy = false;

  @override
  void initState() {
    super.initState();
    if (!kDebugMode) throw UnsupportedError('Local phone trial only');
    _refresh();
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  bool _valid(int expires) => widget.now().millisecondsSinceEpoch < expires;

  Future<void> _refresh([
    PhoneControl? control,
    String? phoneId,
    PhoneAsking? seen,
  ]) async {
    if (_busy || !mounted) return;
    _timer?.cancel();
    final asking = _list?.asking;
    if ((control == PhoneControl.confirm || control == PhoneControl.decline) &&
        (asking == null || asking != seen || !_valid(asking.expires))) {
      control = null;
    }
    _busy = true;
    PhonesReply? list;
    try {
      final request = control == null
          ? getPhones
          : controlPhones(
              authorityGeneration: widget.generation,
              control: control,
              askingId:
                  control == PhoneControl.confirm ||
                      control == PhoneControl.decline
                  ? asking?.askingId
                  : null,
              phoneId: phoneId,
            );
      final reply = await widget.host.exchange(request);
      if (reply is PhonesReply) list = reply;
    } on Exception {
      // Request a fresh list before offering another action.
    }
    if (!mounted) return;
    _busy = false;
    setState(() => _list = list);
    if (list?.code != null || list?.asking != null) {
      _timer = Timer(const Duration(seconds: 1), _refresh);
    }
    if (control == PhoneControl.openCode &&
        list?.code != null &&
        _valid(list!.code!.expires)) {
      widget.offer(list.code!);
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = AppLocalizations.of(context);
    final list = _list;
    final asking = list?.asking;
    return _Page([
      if (list == null) ...[
        _Title(_busy ? text.phoneOpening : text.phoneLost),
        if (!_busy) FilledButton(onPressed: _refresh, child: Text(text.retry)),
      ] else if (asking != null && _valid(asking.expires)) ...[
        _Title(text.phoneMatch),
        Text(asking.name, style: Theme.of(context).textTheme.titleMedium),
        _Digits(asking.number),
        Text(text.phoneScope),
        FilledButton(
          onPressed: () => _refresh(PhoneControl.confirm, null, asking),
          child: Text(text.phoneAgree),
        ),
        TextButton(
          onPressed: () => _refresh(PhoneControl.decline, null, asking),
          child: Text(text.phoneDecline),
        ),
      ] else if (list.code != null && _valid(list.code!.expires)) ...[
        _Title(text.phoneWaiting),
        TextButton(
          onPressed: () => _refresh(PhoneControl.closeCode),
          child: Text(text.cancel),
        ),
      ] else ...[
        for (final device in list.devices) ...[
          _Title(device.name),
          Text(text.phoneAccess),
          OutlinedButton(
            onPressed: () => _refresh(PhoneControl.disconnect, device.phoneId),
            child: Text(text.phoneRemove),
          ),
        ],
        for (final device in list.gone)
          Text('${device.name} · ${text.phoneNoAccess}'),
        if (list.gone.isNotEmpty || list.devices.any((p) => !p.connected))
          Text(text.phoneOldCopies),
        FilledButton(
          onPressed: () => _refresh(PhoneControl.openCode),
          child: Text(text.phoneStart),
        ),
      ],
    ]);
  }
}

class _Page extends StatelessWidget {
  const _Page(this.children);
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Scaffold(
    body: SafeArea(
      child: Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 440),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: 16,
              children: [
                Text(
                  AppLocalizations.of(context).phoneTrial,
                  style: Theme.of(context).textTheme.titleMedium
                      ?.copyWith(color: SandyColors.of(context).accent),
                ),
                ...children,
              ],
            ),
          ),
        ),
      ),
    ),
  );
}

class _Title extends StatelessWidget {
  const _Title(this.title);
  final String title;

  @override
  Widget build(BuildContext context) => Semantics(
    header: true,
    child: Text(title, style: Theme.of(context).textTheme.headlineSmall),
  );
}

class _Digits extends StatelessWidget {
  const _Digits(this.number);
  final String number;

  @override
  Widget build(BuildContext context) {
    final colors = SandyColors.of(context);
    return ColoredBox(
      color: colors.counter,
      child: Padding(
        padding: const EdgeInsets.all(24),
        child: FittedBox(
          fit: BoxFit.scaleDown,
          child: Text(
            number,
            semanticsLabel: number.split('').join(' '),
            style: TextStyle(
              fontFamily: monoFamily,
              color: colors.onCounter,
              fontSize: 64,
              letterSpacing: 8,
              height: 1.2,
            ),
          ),
        ),
      ),
    );
  }
}
