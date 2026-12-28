/// How Sandy goes about a request: quick, or careful.
library;

import 'package:material_ui/material_ui.dart';

import 'client.dart';
import 'composer.dart' show isDesktop;
import 'computer.dart';
import 'l10n/app_localizations.dart';
import 'menus.dart';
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

/// The pace of the next request, and the menu that changes it.
class PaceButton extends StatelessWidget {
  const PaceButton({
    super.key,
    required this.controller,
    required this.down,
    required this.onMoved,
    required this.onPressed,
    required this.takesFocus,
    required this.careful,
    required this.onPace,
  });
  final MenuController controller;
  final bool down, takesFocus, careful;
  final VoidCallback onMoved, onPressed;
  final ValueChanged<bool> onPace;

  @override
  Widget build(BuildContext context) {
    final t = AppLocalizations.of(context);
    final word = careful ? t.paceCareful : t.paceQuick;
    final width = MediaQuery.sizeOf(context).width;
    final narrow = width <= 480;
    // The longer words stand where there is room, which large letters take.
    final long = width > MediaQuery.textScalerOf(context).scale(480);
    final shown = !long
        ? word
        : careful
        ? t.paceCarefulButton
        : t.paceQuickButton;
    return BoxMenu(
      controller: controller,
      down: down,
      onMoved: onMoved,
      onPressed: onPressed,
      button: (context, onPressed) => Tooltip(
        message: t.paceNow(word),
        child: TextButton(
          key: const Key('pace'),
          style: TextButton.styleFrom(
            minimumSize: Size(
              40,
              isDesktop(Theme.of(context).platform) ? 40 : 48,
            ),
            padding: EdgeInsets.symmetric(horizontal: narrow ? 8 : 12),
            visualDensity: VisualDensity.standard,
            tapTargetSize: MaterialTapTargetSize.shrinkWrap,
          ).merge(markedButton(context, controller.isOpen)),
          onPressed: onPressed,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            spacing: narrow ? 6 : 8,
            children: [
              // On a phone the word alone leaves room for the tools beside it.
              if (!narrow) Icon(paceIcon(careful), size: 20),
              Text(shown),
              const Icon(Icons.keyboard_arrow_down, size: 20),
            ],
          ),
        ),
      ),
      content: (_) =>
          PaceMenu(takesFocus: takesFocus, careful: careful, onPace: onPace),
    );
  }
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
