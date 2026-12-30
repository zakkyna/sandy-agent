/// How the menus of the chat open: on a panel beside their button, while the
/// text keeps what is being written.
library;

import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'theme.dart';

/// Opens towards the middle of the screen and stays on it.
class MenuPanel extends StatelessWidget {
  const MenuPanel(
    this.info, {
    super.key,
    this.width = 300,
    this.gap = 4,
    this.down = false,
    this.needs = 250,
    required this.child,
  });
  final RawMenuOverlayInfo info;
  final double width, gap;

  /// Opens downward, unless what it [needs] fits only above.
  final bool down;
  final double needs;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final c = SandyColors.of(context);
    final anchor = info.anchorRect, all = info.overlaySize;
    final edge = all.width <= 480 ? 16.0 : 8.0;
    final wide = math.min(width, all.width - 2 * edge);
    final under = all.height - anchor.bottom - gap;
    final below =
        anchor.center.dy < all.height / 2 ||
        (down &&
            (under > anchor.top ||
                under >= MediaQuery.textScalerOf(context).scale(needs)));
    final room = below ? under : anchor.top - 4;
    void close() => MenuController.maybeOf(context)?.close();
    // A touch must not interrupt a word the input method is still composing.
    final editing = FocusManager.instance.primaryFocus?.context
        ?.findAncestorWidgetOfExactType<EditableText>();
    return Positioned(
      left: math.max(edge, math.min(anchor.left, all.width - wide - edge)),
      top: below ? anchor.bottom + gap : null,
      bottom: below ? null : all.height - anchor.top + 4,
      width: wide,
      child: TapRegion(
        groupId: info.tapRegionGroupId,
        // The anchor only closes the menus under it, never itself.
        onTapOutside: (_) => close(),
        child: TextFieldTapRegion(
          child: Container(
            constraints: BoxConstraints(
              maxHeight: math.max(48, math.min(520, room - 8)),
            ),
            clipBehavior: Clip.antiAlias,
            decoration: BoxDecoration(
              color: c.raised,
              borderRadius: BorderRadius.circular(14),
              border: Border.all(color: c.line),
              boxShadow: const [
                BoxShadow(
                  color: Color.fromRGBO(20, 36, 31, .18),
                  blurRadius: 32,
                  offset: Offset(0, 12),
                ),
              ],
            ),
            // The controls behind a menu can include Send and an approval.
            child: FocusScope(
              child: Focus(
                autofocus: editing == null,
                skipTraversal: true,
                includeSemantics: false,
                child: CallbackShortcuts(
                  bindings: {
                    const SingleActivator(LogicalKeyboardKey.escape): close,
                  },
                  child: Material(
                    type: MaterialType.transparency,
                    child: child,
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// The bar of the box. Its menus open under all of it, also where large letters
/// put Send on a row of its own.
class BoxBar extends StatelessWidget {
  const BoxBar({super.key, required this.child});
  final Widget child;

  /// How much of the bar is lower than what [part] built.
  static double under(BuildContext part) {
    RenderBox? bar;
    part.visitAncestorElements((element) {
      if (element.widget is! BoxBar) return true;
      bar = element.findRenderObject() as RenderBox?;
      return false;
    });
    final own = part.findRenderObject() as RenderBox?;
    if (bar == null || own == null) return 0;
    return bar!.size.height -
        own.localToGlobal(Offset(0, own.size.height), ancestor: bar).dy;
  }

  @override
  Widget build(BuildContext context) => child;
}

/// A button in the bar of the box with its menu.
class BoxMenu extends StatelessWidget {
  const BoxMenu({
    super.key,
    required this.controller,
    required this.down,
    required this.onMoved,
    required this.onPressed,
    required this.button,
    required this.content,
    this.needs = 250,
  });
  final MenuController controller;

  /// See [MenuPanel.down].
  final bool down;
  final double needs;

  /// It opened or closed.
  final VoidCallback onMoved, onPressed;
  final Widget Function(BuildContext context, VoidCallback onPressed) button;
  final WidgetBuilder content;

  @override
  Widget build(BuildContext context) => RawMenuAnchor(
    controller: controller,
    onOpen: onMoved,
    onClose: onMoved,
    overlayBuilder: (_, info) => MenuPanel(
      info,
      width: MediaQuery.textScalerOf(context).scale(380),
      // The bar and the border of the box lie between.
      gap: 13.5 + BoxBar.under(context),
      down: down,
      needs: needs,
      child: Builder(builder: content),
    ),
    child: TextFieldTapRegion(
      child: Builder(builder: (context) => button(context, onPressed)),
    ),
  );
}

/// A button of the box stays marked while its menu is open.
ButtonStyle markedButton(BuildContext context, bool open) {
  final c = SandyColors.of(context);
  return ButtonStyle(
    backgroundColor: open ? WidgetStatePropertyAll(c.docket) : null,
    foregroundColor: WidgetStatePropertyAll(open ? c.ink : c.ink2),
  );
}
