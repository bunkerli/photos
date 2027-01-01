import 'dart:async';
import 'dart:io' show Platform;

import 'package:flutter/services.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';

const _channel = MethodChannel('bunkerli/window');

int _appearanceRevision = 0;

Future<T?> _optionalWindowCall<T>(String method, [Object? arguments]) async {
  try {
    return await _channel.invokeMethod<T>(method, arguments);
  } on MissingPluginException {
    return null;
  }
}

void listenMacAppearance(void Function(Brightness) onChange) {
  if (!Platform.isMacOS) return;
  _channel.setMethodCallHandler((call) async {
    if (call.method == 'appearanceChanged' && call.arguments is bool) {
      _appearanceRevision++;
      onChange((call.arguments as bool) ? Brightness.dark : Brightness.light);
    }
  });
  unawaited(refreshMacAppearance(onChange));
}

Future<void> refreshMacAppearance(void Function(Brightness) onChange) async {
  if (!Platform.isMacOS) return;
  final revision = ++_appearanceRevision;
  final dark = await _optionalWindowCall<bool>('isDark');
  if (revision == _appearanceRevision && dark != null) {
    onChange(dark ? Brightness.dark : Brightness.light);
  }
}

void stopListeningMacAppearance() {
  _appearanceRevision++;
  if (Platform.isMacOS) _channel.setMethodCallHandler(null);
}

/// macOS: the window (`MainFlutterWindow`) draws the system's own sidebar under the Flutter view
/// wherever `MacSidebar` is (see [setMacSidebar]), and the app's background is the system window
/// background, as in the system's own apps.
Future<void> initMacWindow() async {
  if (!Platform.isMacOS) return;
  final colors = await _optionalWindowCall<Map<Object?, Object?>>('backgroundColors');
  if (colors case {'light': final int light, 'dark': final int dark}) {
    AppColors.useSystemBackground(light: Color(light), dark: Color(dark));
  }
}

/// Sizes the window's sidebar; 0 hides it.
void setMacSidebar(double width) {
  if (!Platform.isMacOS) return;
  unawaited(_optionalWindowCall<void>('sidebarWidth', width));
}

void setMacLoginWindowSize(Size size) {
  if (!Platform.isMacOS) return;
  unawaited(_optionalWindowCall<void>('loginSize', {'width': size.width, 'height': size.height}));
}

void restoreMacWindowAfterLogin() {
  if (!Platform.isMacOS) return;
  unawaited(_optionalWindowCall<void>('endLogin'));
}
