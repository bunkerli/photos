import 'package:flutter/widgets.dart';

/// Slides [child] from where it was to where it now is when its [slot] changes while it stays
/// mounted, so the tiles after an inserted or removed one glide over instead of jumping.
///
/// [slot] is the tile's position in the grid worked out by the parent from its index (not
/// measured after layout, which would show one frame at the new position first). A change in
/// [columns] (a resize) is not animated.
class SlideToSlot extends StatefulWidget {
  final Offset slot;
  final int columns;
  final Widget child;

  const SlideToSlot({super.key, required this.slot, required this.columns, required this.child});

  @override
  State<SlideToSlot> createState() => _SlideToSlotState();
}

class _SlideToSlotState extends State<SlideToSlot> with SingleTickerProviderStateMixin {
  AnimationController? _controller;
  Offset _from = Offset.zero;

  Offset get _offset {
    final controller = _controller;
    if (controller == null) return Offset.zero;
    return _from * (1 - Curves.easeOutCubic.transform(controller.value));
  }

  @override
  void didUpdateWidget(SlideToSlot oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.columns != widget.columns) {
      _controller?.value = 1;
      return;
    }
    final moved = oldWidget.slot - widget.slot;
    if (moved.distance < 0.5) return;
    _from = moved + _offset;
    final controller = _controller ??= AnimationController(vsync: this, duration: const Duration(milliseconds: 260));
    controller.forward(from: 0);
  }

  @override
  void dispose() {
    _controller?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _controller ?? kAlwaysCompleteAnimation,
      builder: (context, child) => Transform.translate(offset: _offset, child: child),
      child: widget.child,
    );
  }
}
