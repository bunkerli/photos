import 'dart:math' as math;

import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_text.dart';

const _glyphs = '0123456789abcdef⊕';
const _glyphStep = 5.6;
const _linkLength = 46.0;
const _linkWidth = 24.0;
const _linkPitch = 0.74;

/// Chains whose links are outlines of ciphertext glyphs, as the [CipherLandscape] draws its
/// lines. Links alternate between facing the viewer (a loop) and turned edge-on (a thin
/// loop), so a run of them reads as a chain.
class CipherChainsBackground extends StatelessWidget {
  final Color color;
  final Widget? child;

  const CipherChainsBackground({super.key, required this.color, this.child});

  @override
  Widget build(BuildContext context) {
    return Stack(
      fit: StackFit.expand,
      children: [
        ExcludeSemantics(
          child: RepaintBoundary(child: CustomPaint(painter: _ChainsPainter(color))),
        ),
        ?child,
      ],
    );
  }
}

/// A closed ring of chain links around [child], [diameter] across.
class CipherChainRing extends StatelessWidget {
  final Color color;
  final double diameter;
  final Widget child;

  const CipherChainRing({super.key, required this.color, required this.diameter, required this.child});

  @override
  Widget build(BuildContext context) {
    return SizedBox.square(
      dimension: diameter,
      child: Stack(
        alignment: Alignment.center,
        children: [
          ExcludeSemantics(
            child: RepaintBoundary(
              child: CustomPaint(size: Size.square(diameter), painter: _RingPainter(color)),
            ),
          ),
          child,
        ],
      ),
    );
  }
}

typedef _Mark = (Offset position, double angle);

class _Link {
  final List<_Mark> faceOn;
  final List<_Mark> edgeOn;
  final double glyphSize;

  _Link(double scale)
    : faceOn = _marks([
        _stadium(_linkLength * scale, _linkWidth * scale),
        if (scale >= 0.8) _stadium(_linkLength * scale - 9, _linkWidth * scale - 9),
      ]),
      edgeOn = _marks([_stadium(_linkLength * scale, 7 * scale)]),
      glyphSize = 7 * scale.clamp(0.75, 1.0);

  double get pitch => _linkLength * _linkPitch;

  static Path _stadium(double length, double width) => Path()
    ..addRRect(
      RRect.fromRectAndRadius(
        Rect.fromCenter(center: Offset.zero, width: length, height: width),
        Radius.circular(width / 2),
      ),
    );

  static List<_Mark> _marks(List<Path> paths) => [
    for (final path in paths)
      for (final metric in path.computeMetrics())
        for (var d = 0.0; d < metric.length; d += _glyphStep)
          if (metric.getTangentForOffset(d) case final t?) (t.position, -t.angle),
  ];
}

void _paintLink(Canvas canvas, _Link link, List<TextPainter> glyphs, bool faceOn, Offset at, double angle, int seed) {
  canvas
    ..save()
    ..translate(at.dx, at.dy)
    ..rotate(angle);
  var s = seed;
  for (final (position, markAngle) in faceOn ? link.faceOn : link.edgeOn) {
    s = (s * 1103515245 + 12345) & 0x7fffffff;
    final glyph = glyphs[(s >> 16) % glyphs.length];
    canvas
      ..save()
      ..translate(position.dx, position.dy)
      ..rotate(markAngle);
    glyph.paint(canvas, Offset(-glyph.width / 2, -glyph.height / 2));
    canvas.restore();
  }
  canvas.restore();
}

List<TextPainter> _glyphPainters(Color color, double size) => [
  for (final glyph in _glyphs.characters)
    TextPainter(
      text: TextSpan(
        text: glyph,
        style: AppText.data(color: color).copyWith(fontSize: size, height: 1),
      ),
      textDirection: TextDirection.ltr,
    )..layout(),
];

class _ChainsPainter extends CustomPainter {
  final Color color;

  _ChainsPainter(this.color);

  static List<(Path, double, double)> _chains(Size s) {
    final w = s.width;
    final h = s.height;
    return [
      (
        Path()
          ..moveTo(-40, h * 0.09)
          ..quadraticBezierTo(w * 0.5, h * 0.21, w + 40, h * 0.05),
        1.0,
        0.5,
      ),
      (
        Path()
          ..moveTo(-40, h * 0.87)
          ..quadraticBezierTo(w * 0.5, h * 1.05, w + 40, h * 0.91),
        1.0,
        0.5,
      ),
      (
        Path()
          ..moveTo(w * 0.07, -40)
          ..cubicTo(w * 0.0, h * 0.2, w * 0.1, h * 0.4, w * 0.03, h * 0.66),
        0.8,
        0.3,
      ),
      (
        Path()
          ..moveTo(w * 0.96, h * 0.32)
          ..cubicTo(w * 1.02, h * 0.55, w * 0.92, h * 0.75, w * 0.98, h + 40),
        0.8,
        0.3,
      ),
    ];
  }

  @override
  void paint(Canvas canvas, Size size) {
    var seed = 11;
    for (final (path, scale, alpha) in _chains(size)) {
      final link = _Link(scale);
      final glyphs = _glyphPainters(color.withValues(alpha: alpha), link.glyphSize);
      var index = 0;
      for (final metric in path.computeMetrics()) {
        for (var d = 0.0; d < metric.length; d += link.pitch) {
          final t = metric.getTangentForOffset(d)!;
          _paintLink(canvas, link, glyphs, index.isEven, t.position, -t.angle, seed);
          seed += 97;
          index++;
        }
      }
      for (final p in glyphs) {
        p.dispose();
      }
    }
  }

  @override
  bool shouldRepaint(_ChainsPainter old) => old.color != color;
}

class _RingPainter extends CustomPainter {
  static const _links = 12;

  final Color color;

  _RingPainter(this.color);

  @override
  void paint(Canvas canvas, Size size) {
    final radius = size.width / 2 - _linkWidth * 0.4;
    final pitch = 2 * math.pi * radius / _links;
    final link = _Link(pitch / (_linkLength * _linkPitch));
    final glyphs = _glyphPainters(color, link.glyphSize);
    final center = size.center(Offset.zero);
    for (var i = 0; i < _links; i++) {
      final theta = 2 * math.pi * i / _links;
      _paintLink(
        canvas,
        link,
        glyphs,
        i.isEven,
        center + Offset(math.cos(theta), math.sin(theta)) * radius,
        theta + math.pi / 2,
        i * 131 + 5,
      );
    }
    for (final p in glyphs) {
      p.dispose();
    }
  }

  @override
  bool shouldRepaint(_RingPainter old) => old.color != color;
}
