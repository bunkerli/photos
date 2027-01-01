import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_text.dart';

/// What every screen shows when it has nothing to list: the [CipherLandscape], with [label]
/// for screen readers, and an optional [action] (a button) under it.
class EmptyState extends StatelessWidget {
  final String label;
  final Widget? action;

  const EmptyState({super.key, required this.label, this.action});

  @override
  Widget build(BuildContext context) {
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(AppSpacing.lg),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            CipherLandscape(semanticLabel: label),
            const SizedBox(height: AppSpacing.lg),
            ExcludeSemantics(
              child: Text(
                'Nothing here',
                textAlign: TextAlign.center,
                style: AppText.body(color: AppColors.inkDim),
              ),
            ),
            if (action case final action?) ...[const SizedBox(height: AppSpacing.xl), action],
          ],
        ),
      ),
    );
  }
}

/// An outline landscape (sun, mountains, hills, pines, a lake) whose lines are strings of
/// ciphertext glyphs in the accent colour. Stands in for "nothing here" text.
///
/// The glyph font loads asynchronously, so nothing is drawn (or recorded) until it has; the
/// result is then recorded once per colour and replayed.
class CipherLandscape extends StatefulWidget {
  final String semanticLabel;
  final double maxWidth;

  const CipherLandscape({super.key, required this.semanticLabel, this.maxWidth = 300});

  @override
  State<CipherLandscape> createState() => _CipherLandscapeState();
}

class _CipherLandscapeState extends State<CipherLandscape> {
  static bool _fontReady = false;
  static Future<void>? _fontLoading;

  @override
  void initState() {
    super.initState();
    if (_fontReady) return;
    AppText.data();
    _fontLoading ??= Future<void>.value().whenComplete(() => _fontReady = true);
    _fontLoading!.whenComplete(() {
      if (mounted) setState(() {});
    });
  }

  @override
  Widget build(BuildContext context) {
    return Semantics(
      image: true,
      label: widget.semanticLabel,
      excludeSemantics: true,
      child: LayoutBuilder(
        builder: (context, constraints) {
          final width = math.min(widget.maxWidth, constraints.maxWidth - 48);
          if (width <= 0) return const SizedBox.shrink();
          return RepaintBoundary(
            child: CustomPaint(
              size: Size(width, width * _design.height / _design.width),
              painter: _fontReady ? _LandscapePainter(AppColors.cipher) : null,
            ),
          );
        },
      ),
    );
  }
}

const _design = Size(320, 190);
const _glyphs = '0123456789abcdef⊕';
const _glyphSize = 6.5;
const _step = 5.2;

class _LandscapePainter extends CustomPainter {
  final Color color;

  _LandscapePainter(this.color);

  static final _layers = <(double, List<Path>)>[
    (0.4, [_backRange()]),
    (0.25, _ripples()),
    (1.0, [_sun(), _frontRange(), _snow(), _hills(), ..._pines()]),
  ];

  static Path _sun() => Path()..addOval(Rect.fromCircle(center: const Offset(236, 46), radius: 19));

  static Path _backRange() => Path()
    ..moveTo(0, 112)
    ..lineTo(28, 98)
    ..lineTo(52, 106)
    ..lineTo(86, 80)
    ..lineTo(120, 102)
    ..lineTo(150, 90)
    ..lineTo(180, 104)
    ..lineTo(214, 84)
    ..lineTo(250, 100)
    ..lineTo(284, 88)
    ..lineTo(320, 102);

  static Path _frontRange() => Path()
    ..moveTo(70, 128)
    ..lineTo(84, 96)
    ..lineTo(104, 108)
    ..lineTo(138, 62)
    ..lineTo(176, 110)
    ..lineTo(196, 98)
    ..lineTo(232, 130);

  static Path _snow() => Path()
    ..moveTo(125, 80)
    ..lineTo(132, 76)
    ..lineTo(138, 82)
    ..lineTo(145, 77)
    ..lineTo(151, 80);

  static Path _hills() => Path()
    ..moveTo(0, 140)
    ..quadraticBezierTo(64, 114, 128, 138)
    ..quadraticBezierTo(176, 154, 228, 134)
    ..quadraticBezierTo(276, 116, 320, 136);

  static List<Path> _pines() => [
    for (final (x, base, h) in const [(38.0, 128.0, 26.0), (54.0, 125.0, 20.0), (268.0, 124.0, 24.0)])
      Path()
        ..moveTo(x, base - h)
        ..lineTo(x - h * 0.32, base)
        ..lineTo(x + h * 0.32, base)
        ..close(),
  ];

  static List<Path> _ripples() => [
    for (final (y, from, to) in const [(158.0, 70.0, 250.0), (168.0, 104.0, 216.0), (178.0, 136.0, 184.0)])
      Path()
        ..moveTo(from, y)
        ..lineTo(to, y),
  ];

  static final _recorded = <Color, ui.Picture>{};

  @override
  void paint(Canvas canvas, Size size) {
    canvas
      ..scale(size.width / _design.width)
      ..drawPicture(_recorded[color] ??= _record());
  }

  ui.Picture _record() {
    final recorder = ui.PictureRecorder();
    _draw(Canvas(recorder));
    return recorder.endRecording();
  }

  void _draw(Canvas canvas) {
    var seed = 7;
    for (final (alpha, paths) in _layers) {
      final painters = [
        for (final glyph in _glyphs.characters)
          TextPainter(
            text: TextSpan(
              text: glyph,
              style: AppText.data(color: color.withValues(alpha: alpha)).copyWith(fontSize: _glyphSize, height: 1),
            ),
            textDirection: TextDirection.ltr,
          )..layout(),
      ];
      for (final path in paths) {
        for (final metric in path.computeMetrics()) {
          for (var d = 0.0; d < metric.length; d += _step) {
            final tangent = metric.getTangentForOffset(d)!;
            seed = (seed * 1103515245 + 12345) & 0x7fffffff;
            final glyph = painters[(seed >> 16) % painters.length];
            canvas
              ..save()
              ..translate(tangent.position.dx, tangent.position.dy)
              ..rotate(-tangent.angle);
            glyph.paint(canvas, Offset(-glyph.width / 2, -glyph.height / 2));
            canvas.restore();
          }
        }
      }
      for (final p in painters) {
        p.dispose();
      }
    }
  }

  @override
  bool shouldRepaint(_LandscapePainter old) => old.color != color;
}
