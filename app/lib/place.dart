/// Keeps what a person reads in its place while something below it grows.
library;

import 'package:flutter/rendering.dart';
import 'package:material_ui/material_ui.dart';

/// The chat is built from its end, so a line more at the end pushes all of it
/// up. Put right a frame later, that is seen as a shake. This moves the chat
/// back while it is laid out, before it is seen.
class KeepsPlace extends ScrollPhysics {
  const KeepsPlace(this.shift, {super.parent});

  /// How far the chat has to move now, asked while it is laid out.
  final double Function(ScrollMetrics now) shift;

  @override
  KeepsPlace applyTo(ScrollPhysics? ancestor) =>
      KeepsPlace(shift, parent: buildParent(ancestor));

  @override
  double adjustPositionForNewDimensions({
    required ScrollMetrics oldPosition,
    required ScrollMetrics newPosition,
    required bool isScrolling,
    required double velocity,
  }) {
    final kept = super.adjustPositionForNewDimensions(
      oldPosition: oldPosition,
      newPosition: newPosition,
      isScrolling: isScrolling,
      velocity: velocity,
    );
    final by = shift(newPosition);
    if (by == 0) return kept;
    return (newPosition.pixels + by).clamp(
      newPosition.minScrollExtent,
      newPosition.maxScrollExtent,
    );
  }
}

/// Tells its height while the chat around it is still laid out, when no other
/// box may be asked for its size.
class Measured extends SingleChildRenderObjectWidget {
  const Measured({super.key, super.child});

  @override
  RenderMeasured createRenderObject(BuildContext context) => RenderMeasured();
}

class RenderMeasured extends RenderProxyBox {
  double height = 0;

  @override
  void performLayout() {
    super.performLayout();
    height = size.height;
  }
}
