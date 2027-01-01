import 'dart:io' show Platform;

import 'package:flutter/foundation.dart' show kIsWeb, visibleForTesting;

enum DeviceClass { mobile, desktop }

/// Which kind of device lays the screens out: a phone-style layout or the desktop one. Layout
/// code asks this instead of [Platform], so a test can pick either on any host. Code that talks
/// to the operating system (channels, keychains, the macOS window) still asks
/// [Platform].
abstract final class AppPlatform {
  @visibleForTesting
  static DeviceClass? override;

  static bool get supportsSemanticSearch => kIsWeb || Platform.isIOS || Platform.isMacOS;

  /// Whether there is a Hidden library: it is opened with the device's own lock (Touch ID, Face ID or
  /// the password), which a browser has no way to ask for.
  static bool get supportsHiddenLibrary => !kIsWeb;

  static bool get isMobile => switch (override) {
    DeviceClass.mobile => true,
    DeviceClass.desktop => false,
    null => !kIsWeb && (Platform.isIOS || Platform.isAndroid),
  };

  static bool get isDesktop => switch (override) {
    DeviceClass.desktop => true,
    DeviceClass.mobile => false,
    null => kIsWeb || Platform.isMacOS || Platform.isWindows || Platform.isLinux,
  };
}
