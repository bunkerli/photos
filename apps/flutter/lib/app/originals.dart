import 'dart:async';
import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import '../src/rust/api/bunkerli.dart';

/// Asks for the original of photo `key` (fetched if it is not on this device). [cancel] stops the
/// request; the future then completes with null.
class OriginalRequest {
  OriginalRequest(PhotosApp app, String key) {
    _ticket = app.requestOriginal(
      key: key,
      high: true,
      sinkStarted: () {},
      sinkLoaded: (path) => _finish(path),
      sinkFailed: (_) => _finish(null),
      sinkWithheld: () => _finish(null),
    );
  }

  final _done = Completer<String?>();
  TileTicket? _ticket;

  Future<String?> get path => _done.future;

  void _finish(String? path) {
    if (!_done.isCompleted) _done.complete(path);
  }

  void cancel() {
    _ticket?.cancel();
    _finish(null);
  }
}

/// A picture read from its original: what to draw and its pixels, orientation applied.
class LoadedPicture {
  LoadedPicture(this.path, this.image, this.rgba);

  final String path;
  final ui.Image image;
  final Uint8List rgba;

  int get width => image.width;
  int get height => image.height;
}

/// Decodes the picture at [path] with the platform's codec, at most [maxSide] on its longest side
/// when given. With [pixels], also reads its RGBA.
Future<(ui.Image, Uint8List?)?> decodeFile(String path, {int? maxSide, bool pixels = true}) async {
  try {
    final bytes = await File(path).readAsBytes();
    final buffer = await ui.ImmutableBuffer.fromUint8List(bytes);
    final descriptor = await ui.ImageDescriptor.encoded(buffer);
    int? width;
    int? height;
    if (maxSide != null && (descriptor.width > maxSide || descriptor.height > maxSide)) {
      if (descriptor.width >= descriptor.height) {
        width = maxSide;
      } else {
        height = maxSide;
      }
    }
    final codec = await descriptor.instantiateCodec(targetWidth: width, targetHeight: height);
    final frame = await codec.getNextFrame();
    codec.dispose();
    descriptor.dispose();
    buffer.dispose();
    final image = frame.image;
    if (!pixels) return (image, null);
    final data = await image.toByteData(format: ui.ImageByteFormat.rawStraightRgba);
    if (data == null) return null;
    return (image, data.buffer.asUint8List());
  } catch (_) {
    return null;
  }
}

Future<LoadedPicture?> decodePicture(String path) async {
  final decoded = await decodeFile(path);
  if (decoded == null) return null;
  return LoadedPicture(path, decoded.$1, decoded.$2!);
}

/// A picture made from RGBA pixels (a map the core drew).
Future<ui.Image> imageFromRgba(Uint8List rgba, int width, int height) {
  final done = Completer<ui.Image>();
  ui.decodeImageFromPixels(rgba, width, height, ui.PixelFormat.rgba8888, done.complete);
  return done.future;
}
