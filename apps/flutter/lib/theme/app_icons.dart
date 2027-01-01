import 'dart:math' as math;

import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';

/// Custom stroke icons per design-system.md §6: viewBox 24x24, stroke-width
/// 1.5 (1.8 for check), round caps/joins, no fill except solid dots. Never
/// Flutter's Material/Cupertino icon sets — those read as platform chrome.
enum AppIconType {
  minus,
  folder,
  folderPlus,
  file,
  chevronLeft,
  plus,
  trash,
  download,
  upload,
  search,
  check,
  lock,
  more,
  pencil,
  shieldCheck,
  clock,
  alertCircle,
  history,
  signOut,
  share,
  archive,
  cloudOff,
  offline,
  settings,
  image,
  album,
  info,
  close,
  chevronRight,
  star,
  starFilled,
  play,
  livePhoto,
  mapPin,
  trip,
  people,
  profile,
  stack,
  pause,
  sort,
  arrowUp,
  arrowDown,
  grid,
  list,
  mirror,
  refresh,
  rotate,
  compare,
  volume,
  volumeOff,
}

class AppIcon extends StatelessWidget {
  final AppIconType type;
  final double size;
  final Color? color;

  const AppIcon(this.type, {super.key, this.size = 22, this.color});

  @override
  Widget build(BuildContext context) {
    return CustomPaint(
      size: Size(size, size),
      painter: _AppIconPainter(type: type, color: color ?? AppColors.paper),
    );
  }
}

class _AppIconPainter extends CustomPainter {
  final AppIconType type;
  final Color color;

  const _AppIconPainter({required this.type, required this.color});

  @override
  void paint(Canvas canvas, Size size) {
    canvas.save();
    canvas.scale(size.width / 24, size.height / 24);

    final stroke = Paint()
      ..color = color
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;

    switch (type) {
      case AppIconType.folder:
        final path = Path()
          ..moveTo(3, 6)
          ..lineTo(9, 6)
          ..lineTo(11, 8.4)
          ..lineTo(21, 8.4)
          ..lineTo(21, 18)
          ..lineTo(3, 18)
          ..close();
        canvas.drawPath(path, stroke);

      case AppIconType.folderPlus:
        final path = Path()
          ..moveTo(3, 6)
          ..lineTo(9, 6)
          ..lineTo(11, 8.4)
          ..lineTo(21, 8.4)
          ..lineTo(21, 18)
          ..lineTo(3, 18)
          ..close();
        canvas.drawPath(path, stroke);
        canvas.drawLine(const Offset(12, 11.5), const Offset(12, 16.5), stroke);
        canvas.drawLine(const Offset(9.5, 14), const Offset(14.5, 14), stroke);

      case AppIconType.file:
        final path = Path()
          ..moveTo(6, 3)
          ..lineTo(14, 3)
          ..lineTo(18, 7)
          ..lineTo(18, 21)
          ..lineTo(6, 21)
          ..close();
        canvas.drawPath(path, stroke);
        canvas.drawLine(const Offset(14, 3), const Offset(14, 7), stroke);
        canvas.drawLine(const Offset(14, 7), const Offset(18, 7), stroke);

      case AppIconType.chevronLeft:
        canvas.drawPath(
          Path()
            ..moveTo(15, 5)
            ..lineTo(9, 12)
            ..lineTo(15, 19),
          stroke,
        );

      case AppIconType.minus:
        canvas.drawLine(const Offset(5, 12), const Offset(19, 12), stroke);

      case AppIconType.plus:
        canvas.drawLine(const Offset(12, 5), const Offset(12, 19), stroke);
        canvas.drawLine(const Offset(5, 12), const Offset(19, 12), stroke);

      case AppIconType.trash:
        canvas.drawLine(const Offset(4, 7), const Offset(20, 7), stroke);
        canvas.drawPath(
          Path()
            ..moveTo(6, 7)
            ..lineTo(7, 20)
            ..lineTo(17, 20)
            ..lineTo(18, 7),
          stroke,
        );
        canvas.drawLine(const Offset(9, 4), const Offset(15, 4), stroke);
        canvas.drawLine(const Offset(9, 4), const Offset(9, 7), stroke);
        canvas.drawLine(const Offset(15, 4), const Offset(15, 7), stroke);
        canvas.drawLine(const Offset(10, 11), const Offset(10, 16), stroke);
        canvas.drawLine(const Offset(14, 11), const Offset(14, 16), stroke);

      case AppIconType.download:
        canvas.drawLine(const Offset(12, 3), const Offset(12, 14), stroke);
        canvas.drawPath(
          Path()
            ..moveTo(7, 10)
            ..lineTo(12, 15)
            ..lineTo(17, 10),
          stroke,
        );
        canvas.drawLine(const Offset(4, 19), const Offset(20, 19), stroke);

      case AppIconType.upload:
        canvas.drawLine(const Offset(12, 4), const Offset(12, 15), stroke);
        canvas.drawPath(
          Path()
            ..moveTo(7, 9)
            ..lineTo(12, 4)
            ..lineTo(17, 9),
          stroke,
        );
        canvas.drawLine(const Offset(4, 19), const Offset(20, 19), stroke);

      case AppIconType.share:
        canvas.drawLine(const Offset(12, 3), const Offset(12, 15), stroke);
        canvas.drawPath(
          Path()
            ..moveTo(8, 7)
            ..lineTo(12, 3)
            ..lineTo(16, 7),
          stroke,
        );
        canvas.drawPath(
          Path()
            ..moveTo(8.5, 10)
            ..lineTo(5.5, 10)
            ..lineTo(5.5, 20.5)
            ..lineTo(18.5, 20.5)
            ..lineTo(18.5, 10)
            ..lineTo(15.5, 10),
          stroke,
        );

      case AppIconType.archive:
        canvas.drawRRect(
          RRect.fromRectAndRadius(const Rect.fromLTWH(3, 4.5, 18, 4.5), const Radius.circular(1)),
          stroke,
        );
        canvas.drawPath(
          Path()
            ..moveTo(4.5, 9)
            ..lineTo(4.5, 19.5)
            ..lineTo(19.5, 19.5)
            ..lineTo(19.5, 9),
          stroke,
        );
        canvas.drawLine(const Offset(10, 13), const Offset(14, 13), stroke);

      case AppIconType.cloudOff:
        canvas.drawPath(
          Path()
            ..moveTo(7, 18.5)
            ..cubicTo(3.5, 18.5, 2.5, 13.5, 6, 12.5)
            ..cubicTo(6.2, 8.5, 12, 6.8, 14.2, 10.3)
            ..cubicTo(18.3, 9.6, 21.3, 13.3, 19.2, 16.3)
            ..cubicTo(18.6, 17.6, 17.5, 18.5, 16, 18.5)
            ..lineTo(7, 18.5),
          stroke,
        );
        canvas.drawLine(const Offset(4, 3.5), const Offset(20, 20.5), stroke);

      case AppIconType.offline:
        canvas.drawCircle(const Offset(12, 12), 8.75, stroke);
        canvas.drawLine(const Offset(12, 7.5), const Offset(12, 15.5), stroke);
        canvas.drawPath(
          Path()
            ..moveTo(8.5, 12.25)
            ..lineTo(12, 15.75)
            ..lineTo(15.5, 12.25),
          stroke,
        );

      case AppIconType.settings:
        canvas.drawCircle(const Offset(12, 12), 3.25, stroke);
        for (var i = 0; i < 8; i++) {
          final angle = i * 3.141592653589793 / 4;
          final dx = math.cos(angle);
          final dy = math.sin(angle);
          canvas.drawLine(Offset(12 + dx * 6.6, 12 + dy * 6.6), Offset(12 + dx * 9, 12 + dy * 9), stroke);
        }
        canvas.drawCircle(const Offset(12, 12), 6.2, stroke);

      case AppIconType.search:
        canvas.drawCircle(const Offset(10.5, 10.5), 6.5, stroke);
        canvas.drawLine(const Offset(15.2, 15.2), const Offset(20.5, 20.5), stroke);

      case AppIconType.check:
        final emphatic = Paint()
          ..color = color
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.8
          ..strokeCap = StrokeCap.round
          ..strokeJoin = StrokeJoin.round;
        canvas.drawPath(
          Path()
            ..moveTo(4, 12.5)
            ..lineTo(9.5, 18)
            ..lineTo(20, 6),
          emphatic,
        );

      case AppIconType.lock:
        canvas.drawRRect(
          RRect.fromRectAndRadius(const Rect.fromLTWH(5, 11, 14, 10), const Radius.circular(2.5)),
          stroke,
        );
        canvas.drawPath(
          Path()
            ..moveTo(8, 11)
            ..lineTo(8, 7.5)
            ..arcToPoint(const Offset(16, 7.5), radius: const Radius.circular(4))
            ..lineTo(16, 11),
          stroke,
        );

      case AppIconType.more:
        final dot = Paint()
          ..color = color
          ..style = PaintingStyle.fill;
        canvas.drawCircle(const Offset(5, 12), 1.6, dot);
        canvas.drawCircle(const Offset(12, 12), 1.6, dot);
        canvas.drawCircle(const Offset(19, 12), 1.6, dot);

      case AppIconType.pencil:
        canvas.drawPath(
          Path()
            ..moveTo(4, 20)
            ..lineTo(4, 16)
            ..lineTo(15.5, 4.5)
            ..lineTo(19.5, 8.5)
            ..lineTo(8, 20)
            ..close(),
          stroke,
        );
        canvas.drawLine(const Offset(13, 6.5), const Offset(17, 10.5), stroke);

      case AppIconType.shieldCheck:
        canvas.drawPath(
          Path()
            ..moveTo(12, 3)
            ..lineTo(19, 6)
            ..lineTo(19, 12)
            ..cubicTo(19, 17, 15.5, 20, 12, 21)
            ..cubicTo(8.5, 20, 5, 17, 5, 12)
            ..lineTo(5, 6)
            ..close(),
          stroke,
        );
        canvas.drawPath(
          Path()
            ..moveTo(8.5, 12)
            ..lineTo(11, 14.5)
            ..lineTo(15.5, 9.5),
          stroke,
        );

      case AppIconType.clock:
        canvas.drawCircle(const Offset(12, 12), 8, stroke);
        canvas.drawLine(const Offset(12, 12), const Offset(12, 7.5), stroke);
        canvas.drawLine(const Offset(12, 12), const Offset(15.2, 14), stroke);

      case AppIconType.alertCircle:
        canvas.drawCircle(const Offset(12, 12), 8, stroke);
        canvas.drawLine(const Offset(12, 8), const Offset(12, 13), stroke);
        canvas.drawCircle(const Offset(12, 16), 0.9, Paint()..color = color);

      case AppIconType.history:
        canvas.drawArc(Rect.fromCircle(center: const Offset(12, 12.5), radius: 7.5), 0.6, 4.8, false, stroke);
        canvas.drawPath(
          Path()
            ..moveTo(4.2, 5.8)
            ..lineTo(4.6, 10.2)
            ..lineTo(8.8, 8.8),
          stroke,
        );
        canvas.drawLine(const Offset(12, 9), const Offset(12, 12.5), stroke);
        canvas.drawLine(const Offset(12, 12.5), const Offset(14.8, 14), stroke);

      case AppIconType.signOut:
        canvas.drawPath(
          Path()
            ..moveTo(13, 4)
            ..lineTo(6, 4)
            ..lineTo(6, 20)
            ..lineTo(13, 20),
          stroke,
        );
        canvas.drawLine(const Offset(10, 12), const Offset(20, 12), stroke);
        canvas.drawPath(
          Path()
            ..moveTo(16, 8)
            ..lineTo(20, 12)
            ..lineTo(16, 16),
          stroke,
        );

      case AppIconType.image:
        canvas.drawRRect(
          RRect.fromRectAndRadius(const Rect.fromLTWH(3.5, 4.5, 17, 15), const Radius.circular(3)),
          stroke,
        );
        canvas.drawCircle(const Offset(9, 10), 1.6, stroke);
        canvas.drawPath(
          Path()
            ..moveTo(4, 17.5)
            ..lineTo(9.5, 13)
            ..lineTo(13, 16)
            ..lineTo(15.5, 14)
            ..lineTo(20, 18),
          stroke,
        );

      case AppIconType.album:
        canvas.drawRRect(
          RRect.fromRectAndRadius(const Rect.fromLTWH(3.5, 8, 14, 12), const Radius.circular(2.5)),
          stroke,
        );
        canvas.drawPath(
          Path()
            ..moveTo(7, 5)
            ..lineTo(20.5, 5)
            ..lineTo(20.5, 16),
          stroke,
        );

      case AppIconType.stack:
        canvas.drawRRect(
          RRect.fromRectAndRadius(const Rect.fromLTWH(4, 9.5, 16, 11), const Radius.circular(2.5)),
          stroke,
        );
        canvas.drawLine(const Offset(6.5, 6.5), const Offset(17.5, 6.5), stroke);
        canvas.drawLine(const Offset(9, 3.5), const Offset(15, 3.5), stroke);

      case AppIconType.info:
        canvas.drawCircle(const Offset(12, 12), 8, stroke);
        canvas.drawLine(const Offset(12, 11), const Offset(12, 16.5), stroke);
        canvas.drawCircle(const Offset(12, 8), 0.9, Paint()..color = color);

      case AppIconType.close:
        canvas.drawLine(const Offset(6, 6), const Offset(18, 18), stroke);
        canvas.drawLine(const Offset(18, 6), const Offset(6, 18), stroke);

      case AppIconType.chevronRight:
        canvas.drawPath(
          Path()
            ..moveTo(9, 5)
            ..lineTo(15, 12)
            ..lineTo(9, 19),
          stroke,
        );

      case AppIconType.star:
        canvas.drawPath(_starPath(), stroke);

      case AppIconType.starFilled:
        canvas.drawPath(
          _starPath(),
          Paint()
            ..color = color
            ..style = PaintingStyle.fill,
        );
        canvas.drawPath(_starPath(), stroke);

      case AppIconType.volume:
        _speaker(canvas, stroke);
        canvas.drawArc(const Rect.fromLTRB(11, 8, 19, 16), -0.9, 1.8, false, stroke);
        canvas.drawArc(const Rect.fromLTRB(7, 4, 23, 20), -0.9, 1.8, false, stroke);

      case AppIconType.volumeOff:
        _speaker(canvas, stroke);
        canvas.drawLine(const Offset(15, 9.5), const Offset(20.5, 15), stroke);
        canvas.drawLine(const Offset(20.5, 9.5), const Offset(15, 15), stroke);

      case AppIconType.pause:
        final fill = Paint()
          ..color = color
          ..style = PaintingStyle.fill;
        canvas.drawRRect(RRect.fromRectAndRadius(const Rect.fromLTWH(7, 5.5, 3.5, 13), const Radius.circular(1)), fill);
        canvas.drawRRect(
          RRect.fromRectAndRadius(const Rect.fromLTWH(13.5, 5.5, 3.5, 13), const Radius.circular(1)),
          fill,
        );

      case AppIconType.play:
        canvas.drawPath(
          Path()
            ..moveTo(8, 5.5)
            ..lineTo(19, 12)
            ..lineTo(8, 18.5)
            ..close(),
          Paint()
            ..color = color
            ..style = PaintingStyle.fill,
        );

      case AppIconType.livePhoto:
        canvas.drawCircle(const Offset(12, 12), 9, stroke);
        canvas.drawCircle(
          const Offset(12, 12),
          3.5,
          Paint()
            ..color = color
            ..style = PaintingStyle.fill,
        );

      case AppIconType.trip:
        canvas.drawRRect(
          RRect.fromRectAndRadius(const Rect.fromLTWH(4, 8, 16, 11.5), const Radius.circular(2.5)),
          stroke,
        );
        canvas.drawPath(
          Path()
            ..moveTo(9, 8)
            ..lineTo(9, 5.5)
            ..lineTo(15, 5.5)
            ..lineTo(15, 8),
          stroke,
        );
        canvas.drawLine(const Offset(4, 13), const Offset(20, 13), stroke);

      case AppIconType.mapPin:
        canvas.drawPath(
          Path()
            ..moveTo(12, 21)
            ..cubicTo(12, 21, 6.5, 13.2, 6.5, 9)
            ..arcToPoint(const Offset(17.5, 9), radius: const Radius.circular(5.5))
            ..cubicTo(17.5, 13.2, 12, 21, 12, 21)
            ..close(),
          stroke,
        );
        canvas.drawCircle(const Offset(12, 9), 2, Paint()..color = color);

      case AppIconType.profile:
        canvas.drawCircle(const Offset(12, 7.5), 3.5, stroke);
        canvas.drawPath(
          Path()
            ..moveTo(4.5, 21)
            ..lineTo(4.5, 19)
            ..cubicTo(4.5, 12.5, 19.5, 12.5, 19.5, 19)
            ..lineTo(19.5, 21),
          stroke,
        );

      case AppIconType.people:
        canvas.drawCircle(const Offset(9.5, 8.5), 3.2, stroke);
        canvas.drawPath(
          Path()
            ..moveTo(3.5, 19.5)
            ..cubicTo(3.5, 15.6, 6.2, 13.6, 9.5, 13.6)
            ..cubicTo(12.8, 13.6, 15.5, 15.6, 15.5, 19.5),
          stroke,
        );
        canvas.drawPath(
          Path()
            ..moveTo(15.2, 5.6)
            ..arcToPoint(const Offset(15.2, 11.4), radius: const Radius.circular(2.9)),
          stroke,
        );
        canvas.drawPath(
          Path()
            ..moveTo(17, 13.9)
            ..cubicTo(19.2, 14.5, 20.5, 16.4, 20.5, 19.5),
          stroke,
        );

      case AppIconType.sort:
        canvas.drawLine(const Offset(4, 7), const Offset(20, 7), stroke);
        canvas.drawLine(const Offset(4, 12), const Offset(15, 12), stroke);
        canvas.drawLine(const Offset(4, 17), const Offset(10, 17), stroke);

      case AppIconType.arrowUp:
        canvas.drawLine(const Offset(12, 19), const Offset(12, 5), stroke);
        canvas.drawPath(
          Path()
            ..moveTo(6.5, 10.5)
            ..lineTo(12, 5)
            ..lineTo(17.5, 10.5),
          stroke,
        );

      case AppIconType.arrowDown:
        canvas.drawLine(const Offset(12, 5), const Offset(12, 19), stroke);
        canvas.drawPath(
          Path()
            ..moveTo(6.5, 13.5)
            ..lineTo(12, 19)
            ..lineTo(17.5, 13.5),
          stroke,
        );

      case AppIconType.grid:
        for (final (x, y) in const [(4.0, 4.0), (13.0, 4.0), (4.0, 13.0), (13.0, 13.0)]) {
          canvas.drawRRect(RRect.fromRectAndRadius(Rect.fromLTWH(x, y, 7, 7), const Radius.circular(1.5)), stroke);
        }

      case AppIconType.list:
        for (final y in const [6.0, 12.0, 18.0]) {
          canvas.drawCircle(Offset(4.5, y), 0.9, Paint()..color = color);
          canvas.drawLine(Offset(8.5, y), Offset(20, y), stroke);
        }

      case AppIconType.mirror:
        for (final top in const [3.5, 13.5]) {
          canvas.drawRRect(RRect.fromRectAndRadius(Rect.fromLTWH(4, top, 16, 7), const Radius.circular(2.5)), stroke);
          canvas.drawCircle(Offset(7.75, top + 3.5), 0.9, Paint()..color = color);
        }

      case AppIconType.refresh:
        canvas.drawPath(
          Path()
            ..moveTo(21, 12)
            ..arcToPoint(const Offset(12, 3), radius: const Radius.circular(9), largeArc: true)
            ..cubicTo(14.52, 3, 16.93, 4, 18.74, 5.74)
            ..lineTo(21, 8),
          stroke,
        );
        canvas.drawPath(
          Path()
            ..moveTo(21, 3)
            ..lineTo(21, 8)
            ..lineTo(16, 8),
          stroke,
        );

      case AppIconType.compare:
        canvas.drawRRect(RRect.fromRectAndRadius(const Rect.fromLTWH(3, 5, 8, 14), const Radius.circular(2)), stroke);
        canvas.drawRRect(RRect.fromRectAndRadius(const Rect.fromLTWH(13, 5, 8, 14), const Radius.circular(2)), stroke);

      case AppIconType.rotate:
        canvas.drawRRect(RRect.fromRectAndRadius(const Rect.fromLTWH(4, 11, 12, 9), const Radius.circular(2)), stroke);
        canvas.drawPath(
          Path()
            ..moveTo(9, 7)
            ..cubicTo(11, 3, 17, 3, 20, 8)
            ..moveTo(20, 3)
            ..lineTo(20, 8)
            ..lineTo(15, 8),
          stroke,
        );
    }

    canvas.restore();
  }

  static void _speaker(Canvas canvas, Paint stroke) {
    canvas.drawPath(
      Path()
        ..moveTo(4, 9.5)
        ..lineTo(7.5, 9.5)
        ..lineTo(12, 6)
        ..lineTo(12, 18)
        ..lineTo(7.5, 14.5)
        ..lineTo(4, 14.5)
        ..close(),
      stroke,
    );
  }

  static Path _starPath() {
    final path = Path();
    for (var k = 0; k < 10; k++) {
      final angle = -math.pi / 2 + k * math.pi / 5;
      final radius = k.isEven ? 9.0 : 4.0;
      final point = Offset(12 + radius * math.cos(angle), 12.5 + radius * math.sin(angle));
      k == 0 ? path.moveTo(point.dx, point.dy) : path.lineTo(point.dx, point.dy);
    }
    return path..close();
  }

  @override
  bool shouldRepaint(covariant _AppIconPainter oldDelegate) => oldDelegate.type != type || oldDelegate.color != color;
}
