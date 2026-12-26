/// How Sandy goes about a request: quick, or careful.
library;

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'computer.dart';
import 'l10n/app_localizations.dart';
import 'plus.dart' show MenuRow;
import 'theme.dart';

/// Sends a request with its pace. A program older than this app refuses what it
/// does not know and stores nothing, so it gets the request without the pace
/// and works as it always did.
Future<HostReply> submitPaced(
  HostClient host,
  Map<String, Object?> frozen,
) async {
  final reply = await submit(host, frozen);
  if (reply case RefusedReply(code: 'invalid_request')
      when frozen.containsKey('pace')) {
    return submit(host, {...frozen}..remove('pace'));
  }
  return reply;
}

/// Quick, or careful. Never the name of an AI.
class PaceMenu extends StatefulWidget {
  const PaceMenu({
    super.key,
    required this.careful,
    required this.onPace,
    this.takesFocus = false,
  });
  final bool careful;
  final ValueChanged<bool> onPace;
  final bool takesFocus;

  @override
  State<PaceMenu> createState() => _PaceMenuState();
}

class _PaceMenuState extends State<PaceMenu> {
  final _first = FocusNode(debugLabel: 'menu');

  @override
  void initState() {
    super.initState();
    if (!widget.takesFocus) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _first.requestFocus();
    });
  }

  @override
  void dispose() {
    _first.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final c = SandyColors.of(context);
    Widget row(bool careful, String word, String help) => MenuRow(
      key: Key(careful ? 'pace-careful' : 'pace-quick'),
      focusNode: careful ? null : _first,
      icon: paceIcon(careful),
      label: word,
      detail: help,
      selected: widget.careful == careful,
      trailing: widget.careful == careful
          ? Icon(Icons.check, size: 20, color: c.accent)
          : null,
      onTap: () => widget.onPace(careful),
    );
    return SingleChildScrollView(
      padding: const EdgeInsets.all(8),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          row(false, t.paceQuick, t.paceQuickHelp),
          row(true, t.paceCareful, t.paceCarefulHelp),
        ],
      ),
    );
  }
}

IconData paceIcon(bool careful) =>
    careful ? Icons.manage_search : Icons.electric_bolt_outlined;
