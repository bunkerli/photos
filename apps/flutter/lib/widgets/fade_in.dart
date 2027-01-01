import 'package:flutter/widgets.dart';

/// Fades its child in over a moment when it is first built with [animate];
/// after that it ignores [animate], so a row that's already there — or one
/// rebuilt because it scrolled back into view — doesn't flicker.
class FadeIn extends StatefulWidget {
  final bool animate;
  final Widget child;
  const FadeIn({super.key, required this.animate, required this.child});

  @override
  State<FadeIn> createState() => _FadeInState();
}

class _FadeInState extends State<FadeIn> with SingleTickerProviderStateMixin {
  late final AnimationController _controller = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 140),
    value: widget.animate ? 0 : 1,
  );
  late final Animation<double> _opacity = CurvedAnimation(parent: _controller, curve: Curves.easeOut);

  @override
  void initState() {
    super.initState();
    if (widget.animate) _controller.forward();
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return FadeTransition(opacity: _opacity, child: widget.child);
  }
}
