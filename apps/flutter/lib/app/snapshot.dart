import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import 'dev.dart';

/// The screenshot tests' capture on Linux, as the Mac runner's `Snapshot` (MainFlutterWindow.swift):
/// with `--snapshot-on-signal <dir>` in `BUNKERLI_DEV`, each SIGUSR1 writes the app's picture to
/// `<dir>/<n>.png` (n = 1, 2, …) at 1x. The window's size comes from `--snapshot-size`, which the
/// Linux runner reads (`tests/ui/screenshots/platforms/flutter_linux.mjs`).
abstract final class LinuxSnapshot {
  static final _boundary = GlobalKey();

  static String? get _dir {
    if (!Platform.isLinux) return null;
    final i = DevArgs.all.indexOf('--snapshot-on-signal');
    return i < 0 || i + 1 >= DevArgs.all.length ? null : DevArgs.all[i + 1];
  }

  static Widget wrap(Widget child) =>
      _dir == null ? child : RepaintBoundary(key: _boundary, child: child);

  static void start() {
    final dir = _dir;
    if (dir == null) return;
    var taken = 0;
    ProcessSignal.sigusr1.watch().listen((_) async {
      final path = '$dir/${++taken}.png';
      await Future<void>.delayed(const Duration(milliseconds: 500));
      // Right after a frame nothing waits to be painted, which toImage needs.
      await WidgetsBinding.instance.endOfFrame;
      final boundary =
          _boundary.currentContext?.findRenderObject()
              as RenderRepaintBoundary?;
      if (boundary == null) return;
      final image = await boundary.toImage();
      final png = await image.toByteData(format: ui.ImageByteFormat.png);
      image.dispose();
      if (png == null) return;
      await File('$path.partial')
          .writeAsBytes(png.buffer.asUint8List(), flush: true);
      await File('$path.partial').rename(path);
    });
  }
}
