import 'package:flutter/material.dart' show Tooltip, TooltipTriggerMode;
import 'package:flutter/widgets.dart';

/// Shows [text] in a tooltip on hover, but only when [child] (a [Text] of [text] in [style])
/// doesn't fit in [maxLines] lines. Hovering another item dismisses it at once.
class OverflowTooltip extends StatelessWidget {
  final String text;
  final TextStyle style;
  final int maxLines;
  final Widget child;

  const OverflowTooltip({super.key, required this.text, required this.style, required this.child, this.maxLines = 1});

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        if (!constraints.hasBoundedWidth) return child;
        final painter = TextPainter(
          text: TextSpan(text: text, style: style),
          maxLines: maxLines,
          textDirection: Directionality.of(context),
          textScaler: MediaQuery.textScalerOf(context),
        )..layout(maxWidth: constraints.maxWidth);
        final overflows = painter.didExceedMaxLines;
        painter.dispose();
        if (!overflows) return child;
        return Tooltip(
          message: text,
          excludeFromSemantics: true,
          triggerMode: TooltipTriggerMode.manual,
          waitDuration: const Duration(milliseconds: 500),
          exitDuration: Duration.zero,
          child: child,
        );
      },
    );
  }
}
