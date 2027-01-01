import 'dart:math' as math;

import 'package:flutter/material.dart' show MaterialScrollBehavior, Scrollbar, ScrollbarTheme, ScrollbarThemeData;
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_platform.dart';

const _thumb = 8.0;
const _thickThumb = 12.0;

/// How far down from the top of a scrollable's viewport its scroll bar's track starts: the height
/// of a floating header the content scrolls under. A list in a column below its header has none.
///
/// The track used to follow `MediaQuery.padding`, which is the safe area, not where the content
/// is: macOS's title-bar padding reached every list in the app, so a list already under its
/// header got a track 52 pt too short at the top, and a list under a floating header got one
/// too tall. [AppScrollBehavior] now takes the top only from here.
class ScrollInset extends InheritedWidget {
  final double top;

  const ScrollInset({super.key, required this.top, required super.child});

  static double of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<ScrollInset>()?.top ?? 0;

  @override
  bool updateShouldNotify(ScrollInset old) => top != old.top;
}

/// The scroll bars every scrollable gets on desktop, with the top of the track at [ScrollInset].
class AppScrollBehavior extends MaterialScrollBehavior {
  const AppScrollBehavior();

  @override
  Widget buildScrollbar(BuildContext context, Widget child, ScrollableDetails details) {
    if (axisDirectionToAxis(details.direction) != Axis.vertical) {
      return super.buildScrollbar(context, child, details);
    }
    final media = MediaQuery.of(context);
    return MediaQuery(
      data: media.copyWith(padding: media.padding.copyWith(top: ScrollInset.of(context))),
      child: super.buildScrollbar(context, child, details),
    );
  }
}

/// A list under a floating header, with the track starting below [topInset]. On touch screens
/// it is a scroll bar that can be dragged, with a translucent accent thumb so the content shows
/// through it, scrolling with the Scaffold's primary controller (so tapping the status bar
/// scrolls to the top) unless [controller] is given. On macOS the list keeps the platform's own
/// scroll bar, which [AppScrollBehavior] insets.
class AppScrollbar extends StatefulWidget {
  final Widget Function(ScrollController controller) builder;
  final ScrollController? controller;

  /// Distance from the top of the viewport to where the content starts, such as the height of a
  /// floating header over the list; the [ScrollInset] above by default, which an `AppScreen`
  /// sets for its sticky header.
  final double? topInset;

  /// Told when the scroll bar's thumb itself starts and stops being dragged (not a finger on the
  /// list, a trackpad or a wheel). Given, the bar can be dragged on every platform.
  final ValueChanged<bool>? onThumbDrag;

  const AppScrollbar({super.key, required this.builder, this.controller, this.topInset, this.onThumbDrag});

  /// The thumb's shortest length.
  static const minThumb = 36.0;

  @override
  State<AppScrollbar> createState() => _AppScrollbarState();
}

class _AppScrollbarState extends State<AppScrollbar> {
  final _own = ScrollController();
  bool _dragging = false;

  void _thumbDrag(bool dragging) {
    if (dragging == _dragging) return;
    setState(() => _dragging = dragging);
    widget.onThumbDrag?.call(dragging);
  }

  @override
  void dispose() {
    _own.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final touch = AppPlatform.isMobile;
    final controller = widget.controller ?? (touch ? PrimaryScrollController.maybeOf(context) : null) ?? _own;
    final inset = widget.topInset ?? ScrollInset.of(context);
    final list = widget.builder(controller);
    final media = MediaQuery.of(context);
    if (widget.onThumbDrag != null) {
      return ScrollInset(
        top: inset,
        child: _ThumbScrollbar(
          controller: controller,
          onThumbDrag: _thumbDrag,
          thumbColor: AppColors.cipher.withValues(alpha: _dragging ? 0.7 : 0.45),
          thickness: _dragging ? _thickThumb : _thumb,
          radius: const Radius.circular(AppRadius.full),
          minThumbLength: AppScrollbar.minThumb,
          thumbVisibility: !touch,
          padding: EdgeInsets.only(top: inset, bottom: media.padding.bottom),
          child: ScrollConfiguration(behavior: ScrollConfiguration.of(context).copyWith(scrollbars: false), child: list),
        ),
      );
    }
    if (!touch) return ScrollInset(top: inset, child: list);
    return ScrollbarTheme(
      data: ScrollbarThemeData(
        thumbColor: WidgetStateProperty.resolveWith(
          (states) => AppColors.cipher.withValues(
            alpha: states.contains(WidgetState.dragged) || states.contains(WidgetState.hovered) ? 0.7 : 0.45,
          ),
        ),
        thickness: WidgetStateProperty.resolveWith(
          (states) =>
              states.contains(WidgetState.hovered) || states.contains(WidgetState.dragged) ? _thickThumb : _thumb,
        ),
        radius: const Radius.circular(AppRadius.full),
        minThumbLength: 36,
      ),
      child: MediaQuery(
        data: media.copyWith(padding: media.padding.copyWith(top: math.max(media.padding.top, inset))),
        child: Scrollbar(controller: controller, interactive: true, child: list),
      ),
    );
  }
}

/// A [RawScrollbar] that says when its thumb is grabbed and let go.
class _ThumbScrollbar extends RawScrollbar {
  const _ThumbScrollbar({
    required super.child,
    required super.controller,
    required this.onThumbDrag,
    super.thumbColor,
    super.thickness,
    super.radius,
    super.minThumbLength,
    super.thumbVisibility,
    super.padding,
  }) : super(interactive: true);

  final ValueChanged<bool> onThumbDrag;

  @override
  RawScrollbarState<_ThumbScrollbar> createState() => _ThumbScrollbarState();
}

class _ThumbScrollbarState extends RawScrollbarState<_ThumbScrollbar> {
  @override
  void handleThumbPressStart(Offset localPosition) {
    super.handleThumbPressStart(localPosition);
    widget.onThumbDrag(true);
  }

  @override
  void handleThumbPressEnd(Offset localPosition, Velocity velocity) {
    super.handleThumbPressEnd(localPosition, velocity);
    widget.onThumbDrag(false);
  }
}
