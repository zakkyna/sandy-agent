/// Where the talk stands in its window. It grows downwards from one message, at
/// 0, and older ones stand above it, so that what is added moves nothing.
library;

import 'dart:math' as math;
import 'dart:ui' show clampDouble;

import 'package:material_ui/material_ui.dart';

class TalkScroll extends ScrollController {
  TalkScroll(this.reach);

  /// Where a view of this height has the end of the talk at its foot, and the
  /// furthest it may go.
  final (double end, double max) Function(double height) reach;

  /// A line of the talk. No more of it is below a view that stands at the end.
  double line = 24;

  /// Where the view goes when the talk is laid out next, given its height and
  /// the furthest it may go. It holds until the rows above are laid out too.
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

  /// Where the view goes once what stands above 0 is laid out anew.
  double? _then;

  /// A row above 0 has changed while nobody saw it. What is below 0 is not moved
  /// by that, and from further away the row would ask again without end.
  @override
  void correctBy(double correction) {
    if (pixels <= 0) return super.correctBy(correction);
    _then ??= pixels;
    correctPixels(0);
  }

  /// Where the view stands at the end of the talk, and how much the box has just
  /// taken from one that stood there.
  double _end = 0, _taken = 0;

  @override
  bool applyViewportDimension(double viewportDimension) {
    _taken = haveDimensions && pixels > _end - talk.line
        ? math.max(0, this.viewportDimension - viewportDimension)
        : 0;
    return super.applyViewportDimension(viewportDimension);
  }

  @override
  bool applyContentDimensions(double minScrollExtent, double maxScrollExtent) {
    if (_then case final place?) {
      _then = null;
      correctPixels(place);
      return false;
    }
    final (end, furthest) = talk.reach(viewportDimension);
    // A text that was taken out of the box can leave less above it than that.
    var max = math.max(minScrollExtent, furthest);
    var to = talk.next?.call(viewportDimension, max) ?? pixels;
    if (!activity!.isScrolling) {
      // The end stays in view when the box takes room, and the words stay where
      // they are when it gives some back: up to two lines are left free then.
      if (_taken > 0) to = math.max(to, math.min(end, to + _taken));
      _taken = 0;
      // Flutter does this itself only until the talk grows from another row.
      // In a low view that is less, or nothing would be left in it.
      final free = math.min(2 * talk.line, viewportDimension / 3);
      to = clampDouble(to, minScrollExtent, math.max(max, end + free));
      max = math.max(max, to);
    }
    if (to != pixels) {
      correctPixels(to);
      return false;
    }
    talk.next = null;
    _end = end;
    return super.applyContentDimensions(minScrollExtent, max);
  }
}
