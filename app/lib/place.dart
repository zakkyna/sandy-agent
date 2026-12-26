/// Where the talk stands in its window. It grows downwards from one message, at
/// 0, and older ones stand above it, so that what is added moves nothing.
library;

import 'package:material_ui/material_ui.dart';

class TalkScroll extends ScrollController {
  TalkScroll(this.furthest);

  /// The furthest a view of this height may go, given how far it can so that its
  /// foot is full.
  final double Function(double height, double full) furthest;

  /// Where the view goes when the talk is laid out next, given its height and
  /// the furthest it may go. Asked once.
  double Function(double height, double max)? next;

  /// Where the view stood when the talk was last on the screen.
  double _left = 0;

  @override
  void detach(ScrollPosition position) {
    _left = position.pixels;
    super.detach(position);
  }

  @override
  ScrollPosition createScrollPosition(
    ScrollPhysics physics,
    ScrollContext context,
    ScrollPosition? oldPosition,
  ) => _TalkPosition(
    this,
    physics: physics,
    context: context,
    initialPixels: _left,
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

  @override
  bool applyContentDimensions(double minScrollExtent, double maxScrollExtent) {
    final max = talk.furthest(viewportDimension, maxScrollExtent);
    final to = talk.next?.call(viewportDimension, max) ?? pixels;
    talk.next = null;
    if (to != pixels) {
      correctPixels(to);
      return false;
    }
    return super.applyContentDimensions(minScrollExtent, max);
  }
}
