import 'dart:ui' show ImageFilter;

import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/widgets/mac_title_bar.dart';

import '../theme/app_platform.dart';

/// The row at the top of a screen (back, title, actions). On macOS it is the 52 pt row level with
/// the traffic lights (which are over the sidebar), whose empty space drags the window as the
/// title bar it replaces would, so the screen's `SafeArea` must not add the top inset
/// (`top: !ScreenHeader.inline`); elsewhere a padded row at the top. [bottom] is the space below
/// it on every platform, below the hairline that separates it from the content (as in Photos).
/// A [floating] header sits over content that scrolls under it, on a blurred band, like Photos';
/// the content starts [extent] below the top.
class ScreenHeader extends StatelessWidget {
  static bool get inline => AppPlatform.isDesktop;

  final Widget child;
  final double bottom;
  final bool floating;

  const ScreenHeader({super.key, required this.child, this.bottom = 0, this.floating = false});

  /// A [floating] header's height.
  static double get extent =>
      inline ? MacTitleBarInset.inlineHeight : AppSpacing.lg + AppDimens.headerControl + AppSpacing.sm;

  static final _divider = BoxDecoration(
    border: Border(bottom: BorderSide(color: AppColors.hairline, width: 0.5)),
  );

  @override
  Widget build(BuildContext context) {
    if (!floating) return _header();
    return ClipRect(
      child: BackdropFilter(
        filter: ImageFilter.blur(sigmaX: 20, sigmaY: 20),
        child: ColoredBox(color: AppColors.void_.withValues(alpha: 0.7), child: _header()),
      ),
    );
  }

  Widget _header() {
    if (!inline) {
      return Padding(
        padding: EdgeInsets.only(bottom: bottom),
        child: DecoratedBox(
          decoration: _divider,
          child: Padding(
            padding: const EdgeInsets.fromLTRB(AppSpacing.lg, AppSpacing.lg, AppSpacing.lg, AppSpacing.sm),
            child: floating
                ? SizedBox(height: AppDimens.headerControl, child: child)
                : ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: AppDimens.headerControl),
                    child: child,
                  ),
          ),
        ),
      );
    }
    return Padding(
      padding: EdgeInsets.only(bottom: bottom),
      child: DecoratedBox(
        decoration: _divider,
        child: SizedBox(
          height: MacTitleBarInset.inlineHeight,
          child: Stack(
            fit: StackFit.expand,
            children: [
              const WindowDragArea(),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg),
                child: Align(alignment: Alignment.centerLeft, child: child),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
