import 'dart:io';
import 'dart:typed_data';
import 'dart:ui' as ui;

import '../src/rust/api/bunkerli.dart';

/// Dev only (`--fake-faces`): one face in the middle of every picture, its vector the picture's
/// average colour, so the People screens can be looked at without photos of real people.
abstract final class DevFaceAnalyzer {
  static const model = 'dev-colour';

  static Future<FaceAnalysisInfo?> analyze(String? path, Uint8List? bytes, int maxSide) async {
    try {
      final data = bytes ?? (path == null ? null : await File(path).readAsBytes());
      if (data == null) return null;
      final codec = await ui.instantiateImageCodec(data, targetWidth: 1, targetHeight: 1);
      final frame = await codec.getNextFrame();
      final rgba = await frame.image.toByteData(format: ui.ImageByteFormat.rawRgba);
      frame.image.dispose();
      codec.dispose();
      if (rgba == null) return null;
      final vector = Float32List.fromList([
        rgba.getUint8(0) - 128.0,
        rgba.getUint8(1) - 128.0,
        rgba.getUint8(2) - 128.0,
        40,
      ]);
      return FaceAnalysisInfo(
        model: model,
        width: 100,
        height: 100,
        faces: [DetectedFaceInfo(x: 0.3, y: 0.25, w: 0.4, h: 0.5, quality: 0.9, embedding: vector)],
      );
    } catch (_) {
      return null;
    }
  }
}
