import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../src/rust/api/bunkerli.dart';
import '../ui/password_check.dart';

/// The Hidden library shows only after the device's fingerprint, face or screen lock (Android) or
/// the account's password (desktop). One confirmation stays good for [grace], so coming straight
/// back doesn't ask again; [lock] ends it.
abstract final class HiddenLock {
  static const grace = Duration(minutes: 10);
  static const _device = MethodChannel('bunkerli/device_lock');
  static final _since = Stopwatch();

  static void lock() => _since
    ..stop()
    ..reset();

  static Future<bool> confirm(BuildContext context, VaultCore core) async {
    if (_since.isRunning && _since.elapsed < grace) return true;
    lock();
    final ok = defaultTargetPlatform == TargetPlatform.android
        ? await _confirmOnDevice()
        : await showPasswordCheck(context, core, title: 'Open Hidden');
    if (ok) _since.start();
    return ok;
  }

  static Future<bool> _confirmOnDevice() async {
    try {
      return await _device.invokeMethod<bool>('confirm', {'title': 'Open Hidden'}) ?? false;
    } on PlatformException {
      return false;
    }
  }
}
