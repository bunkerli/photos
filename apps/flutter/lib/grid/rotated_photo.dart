import 'dart:io';

import 'package:flutter/widgets.dart';

/// [child] turned clockwise by [quarterTurns] quarter turns (a photo's rotation).
class RotatedPhoto extends StatelessWidget {
  final int quarterTurns;
  final Widget child;

  const RotatedPhoto({super.key, required this.quarterTurns, required this.child});

  @override
  Widget build(BuildContext context) =>
      quarterTurns & 3 == 0 ? child : RotatedBox(quarterTurns: quarterTurns & 3, child: child);
}

/// The one way a photo's picture file is drawn: decoded no larger than needed, gapless across file
/// changes, shown with the photo's own rotation (see `Photo.quarterTurns`), and empty if the file
/// can't be read. Every grid tile, cover, viewer page and thumbnail uses it so a change to how
/// photos are drawn is made here.
///
/// [cacheWidth] limits the decode to that width; [fitWithin] limits it to a box that size on the
/// long side instead (for a big original).
class PhotoPicture extends StatelessWidget {
  final String path;
  final int quarterTurns;
  final BoxFit fit;
  final int? cacheWidth;
  final int? fitWithin;
  final double? width;
  final double? height;
  final ImageFrameBuilder? frameBuilder;
  final ImageErrorWidgetBuilder? errorBuilder;

  const PhotoPicture({
    super.key,
    required this.path,
    this.quarterTurns = 0,
    this.fit = BoxFit.cover,
    this.cacheWidth,
    this.fitWithin,
    this.width,
    this.height,
    this.frameBuilder,
    this.errorBuilder,
  });

  @override
  Widget build(BuildContext context) {
    final file = File(path);
    final error = errorBuilder ?? (_, _, _) => const SizedBox.shrink();
    final Widget image = fitWithin == null
        ? Image.file(
            file,
            fit: fit,
            width: width,
            height: height,
            cacheWidth: cacheWidth,
            gaplessPlayback: true,
            frameBuilder: frameBuilder,
            errorBuilder: error,
          )
        : Image(
            image: ResizeImage(FileImage(file), width: fitWithin, height: fitWithin, policy: ResizeImagePolicy.fit),
            fit: fit,
            width: width,
            height: height,
            gaplessPlayback: true,
            frameBuilder: frameBuilder,
            errorBuilder: error,
          );
    return RotatedPhoto(quarterTurns: quarterTurns, child: image);
  }
}
