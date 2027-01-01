import 'dart:io';

import 'package:flutter/services.dart' show rootBundle;
import 'package:path_provider/path_provider.dart';

import '../src/rust/api/bunkerli.dart';

const _files = ['image.onnx', 'text.onnx', 'tokenizer.json'];

/// Hands the search models to the core, which runs them on ONNX Runtime (bunkerli-photos
/// `semantic_onnx`). They ship as assets and are copied to the app's support folder the first
/// time (and whenever an asset's size changes), since the core reads them from files. Android loads
/// the AAR's `libonnxruntime.so`, Linux and Windows the one bundled beside the app; macOS has ONNX
/// Runtime linked into the core.
Future<void> setUpSearchModels(PhotosApp app) async {
  if (Platform.isIOS) return;
  try {
    final dir = Directory(
      '${(await getApplicationSupportDirectory()).path}/semantic',
    );
    await dir.create(recursive: true);
    for (final name in _files) {
      final data = await rootBundle.load('assets/semantic/$name');
      final file = File('${dir.path}/$name');
      if (await file.exists() && await file.length() == data.lengthInBytes)
        continue;
      final partial = File('${file.path}.partial');
      await partial.writeAsBytes(
        data.buffer.asUint8List(data.offsetInBytes, data.lengthInBytes),
        flush: true,
      );
      await partial.rename(file.path);
    }
    await app.setSearchModels(
      dir: dir.path,
      runtime: Platform.isAndroid
          ? 'libonnxruntime.so'
          : Platform.isLinux
          ? bundledLibrary('libonnxruntime.so')
          : Platform.isWindows
          ? bundledLibrary('onnxruntime.dll')
          : '',
    );
  } catch (_) {}
}

/// A native library in the Linux or Windows bundle (tool/build_rust.sh): `lib/` beside the
/// executable on Linux, beside it on Windows.
String bundledLibrary(String name) {
  final dir = File(Platform.resolvedExecutable).parent.path;
  return Platform.isLinux ? '$dir/lib/$name' : '$dir\\$name';
}
