import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';

/// The macOS window has no title bar of its own: the content runs underneath it and the traffic
/// lights sit on top, so everything starts below them. The band is the app's own background, which
/// is what makes the window look like one piece.
///
/// With [asSafeArea] the band becomes top safe-area padding instead, so a screen can draw under it
/// (with `SafeArea(top: false)`) and put its own header inline with the traffic lights. Both apps
/// do this, with [inlineHeight]: their windows centre the traffic lights in a 52 pt row
/// (an empty unified toolbar in `MainFlutterWindow` makes the title bar that tall); other screens start below that row.
class MacTitleBarInset extends StatelessWidget {
  static const height = 28.0;
  static const inlineHeight = 52.0;

  /// Where a header inline with the traffic lights can start.
  static const trafficLightsWidth = 96.0;

  final Widget? child;
  final bool asSafeArea;

  const MacTitleBarInset({super.key, this.child, this.asSafeArea = false});

  @override
  Widget build(BuildContext context) {
    final content = child ?? const SizedBox.shrink();
    if (!Platform.isMacOS) return content;
    if (asSafeArea) {
      final media = MediaQuery.of(context);
      return MediaQuery(
        data: media.copyWith(
          padding: media.padding.copyWith(top: inlineHeight),
          viewPadding: media.viewPadding.copyWith(top: inlineHeight),
        ),
        child: content,
      );
    }
    return ColoredBox(
      color: AppColors.void_,
      child: Padding(
        padding: const EdgeInsets.only(top: height),
        child: content,
      ),
    );
  }
}

/// Empty space in a header drawn where the title bar would be: dragging it moves the window. Needs the window's `bunkerli/window` channel.
class WindowDragArea extends StatelessWidget {
  static const _channel = MethodChannel('bunkerli/window');

  final Widget? child;

  const WindowDragArea({super.key, this.child});

  @override
  Widget build(BuildContext context) {
    if (!Platform.isMacOS) return child ?? const SizedBox.shrink();
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onPanStart: (_) => _channel.invokeMethod<void>('startDrag'),
      child: child,
    );
  }
}
