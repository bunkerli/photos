import 'dart:ui' show PointMode;

import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';

/// Quiet geometric "cryptographic texture" per design-system.md §5, drawn
/// with `CustomPainter` (not a raster asset) so it stays crisp at any
/// density. Never literal lock/key iconography — that's reserved for actual
/// UI meaning elsewhere.
enum BgPattern { weave, dots, keyline }

class PatternBackground extends StatelessWidget {
  final BgPattern pattern;
  final double opacity;
  final Widget? child;

  const PatternBackground({super.key, required this.pattern, this.opacity = 0.08, this.child});

  @override
  Widget build(BuildContext context) {
    return Stack(
      fit: StackFit.expand,
      children: [
        CustomPaint(
          painter: switch (pattern) {
            BgPattern.weave => _WeavePainter(opacity: opacity),
            BgPattern.dots => _DotsPainter(opacity: opacity),
            BgPattern.keyline => _KeylinePainter(opacity: opacity),
          },
        ),
        ?child,
      ],
    );
  }
}

class _WeavePainter extends CustomPainter {
  final double opacity;
  const _WeavePainter({required this.opacity});

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = AppColors.paper.withValues(alpha: opacity)
      ..strokeWidth = 1;
    const spacing = 26.0;
    final span = size.width + size.height;

    for (double offset = 0; offset < span; offset += spacing) {
      canvas.drawLine(Offset(offset, 0), Offset(offset - size.height, size.height), paint);
      canvas.drawLine(Offset(offset - size.height, 0), Offset(offset, size.height), paint);
    }
  }

  @override
  bool shouldRepaint(covariant _WeavePainter oldDelegate) => oldDelegate.opacity != opacity;
}

class _DotsPainter extends CustomPainter {
  final double opacity;
  const _DotsPainter({required this.opacity});

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = AppColors.paper.withValues(alpha: opacity)
      ..strokeWidth = 2
      ..strokeCap = StrokeCap.round;
    const spacing = 13.0;
    canvas.drawPoints(PointMode.points, [
      for (double y = spacing / 2; y < size.height; y += spacing)
        for (double x = spacing / 2; x < size.width; x += spacing) Offset(x, y),
    ], paint);
  }

  @override
  bool shouldRepaint(covariant _DotsPainter oldDelegate) => oldDelegate.opacity != opacity;
}

class _KeylinePainter extends CustomPainter {
  final double opacity;
  const _KeylinePainter({required this.opacity});

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = AppColors.paper.withValues(alpha: opacity)
      ..strokeWidth = 1;
    const spacing = 22.0;
    for (double x = 0; x < size.width; x += spacing) {
      canvas.drawLine(Offset(x, 0), Offset(x, size.height), paint);
    }
    for (double y = 0; y < size.height; y += spacing) {
      canvas.drawLine(Offset(0, y), Offset(size.width, y), paint);
    }
  }

  @override
  bool shouldRepaint(covariant _KeylinePainter oldDelegate) => oldDelegate.opacity != opacity;
}
