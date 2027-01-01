import 'dart:async';
import 'dart:io';

import 'package:flutter/widgets.dart';

/// Dev runs only, the port of Swift's `StallWatch`: a timer on the UI isolate is due every 50 ms,
/// and when it fires `reportMs` or more late the isolate was blocked, so it prints
/// `STALL main thread blocked <ms> ms` for the UI tests to fail the step on. A wait that began
/// before the app was first resumed prints `STALL at launch <ms> ms`, which the tests do not fail
/// on. On the phones a wait that spans a stay in the background is not counted.
class StallWatch {
  static const reportMs = 100;
  static const _period = Duration(milliseconds: 50);
  static var _epoch = 0;
  static var _background = false;
  static var _launched = false;
  // ignore: unused_field
  static AppLifecycleListener? _listener;

  static void start() {
    final phone = Platform.isAndroid || Platform.isIOS;
    _listener = AppLifecycleListener(
      onStateChange: (state) {
        if (state == AppLifecycleState.resumed) _launched = true;
        if (!phone) return;
        _background =
            state == AppLifecycleState.paused ||
            state == AppLifecycleState.hidden ||
            state == AppLifecycleState.detached;
        _epoch++;
      },
    );
    _next();
  }

  static void _next() {
    final epoch = _epoch;
    final launched =
        _launched ||
        WidgetsBinding.instance.lifecycleState == AppLifecycleState.resumed;
    final clock = Stopwatch()..start();
    Timer(_period, () {
      final late = clock.elapsedMilliseconds - _period.inMilliseconds;
      if (late >= reportMs && epoch == _epoch && !_background) {
        debugPrint(
          launched
              ? 'STALL main thread blocked $late ms'
              : 'STALL at launch $late ms',
        );
      }
      _next();
    });
  }
}
