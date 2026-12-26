/// Where the talk stands in its window. The message sent last begins at 0:
/// what comes below it is added below, and older messages stand above it.
library;

import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/rendering.dart';
import 'package:material_ui/material_ui.dart';

class TalkScroll extends ScrollController {
  /// How far the view is from what it has to show, asked while the talk is laid
  /// out, so that nothing is seen to shake. When that is gone it answers null,
  /// and the view goes to the end.
  double? Function()? off;

  /// Where the view stood when the talk was drawn last.
  double drawn = 0;

  @override
  ScrollPosition createScrollPosition(
    ScrollPhysics physics,
    ScrollContext context,
    ScrollPosition? oldPosition,
  ) => _TalkPosition(
    this,
    physics: physics,
    context: context,
    initialPixels: drawn,
    oldPosition: oldPosition,
  );
}

class _TalkPosition extends ScrollPositionWithSingleContext {
  _TalkPosition(
    this.talk, {
    required super.physics,
    required super.context,
    super.initialPixels,
    super.oldPosition,
  });
  final TalkScroll talk;

  /// The view may stand here, though the talk begins below or ends above.
  late double _kept = talk.drawn;

  @override
  bool applyContentDimensions(double minScrollExtent, double maxScrollExtent) {
    final off = talk.off;
    final by = off == null ? 0 : off() ?? maxScrollExtent - pixels;
    if (by.abs() > precisionErrorTolerance) {
      correctPixels(_kept = pixels + by);
      return false;
    }
    if (off == null) {
      // Room the person has scrolled away does not come back.
      _kept = _kept.clamp(
        math.min(pixels, minScrollExtent),
        math.max(pixels, maxScrollExtent),
      );
    } else if (hasContentDimensions && !outOfRange) {
      _kept = pixels;
    }
    final fits = super.applyContentDimensions(
      math.min(minScrollExtent, _kept),
      math.max(maxScrollExtent, _kept),
    );
    if (fits) talk.drawn = pixels;
    return fits;
  }
}

/// A piece of the talk whose place can be asked for while the talk around it is
/// still laid out, when no other box may be asked for its size.
class Measured extends SingleChildRenderObjectWidget {
  const Measured({super.key, super.child});

  @override
  RenderMeasured createRenderObject(BuildContext context) => RenderMeasured();
}

class RenderMeasured extends RenderProxyBox {
  Size? _known;

  /// To scroll does not paint it again.
  @override
  bool get isRepaintBoundary => true;

  @override
  Size get size => _known ?? super.size;

  @override
  void performLayout() {
    _known = null;
    super.performLayout();
    _known = Size.copy(super.size);
  }
}

/// The pieces in [within], without those that stand inside another.
List<RenderMeasured> piecesOf(RenderObject within) {
  final pieces = <RenderMeasured>[];
  void look(RenderObject at) => at is RenderMeasured
      ? pieces.add(at)
      : at.visitChildrenForSemantics(look);
  within.visitChildrenForSemantics(look);
  return pieces;
}
