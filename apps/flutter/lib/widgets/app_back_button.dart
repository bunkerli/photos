import 'dart:io' show Platform;

import 'package:flutter/material.dart' show BackButtonIcon, IconButton, Tooltip;
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';

import '../theme/app_platform.dart';

/// The back control of a screen's header, drawn the platform's way: Material's back arrow on
/// Android, a plain chevron on iOS. On macOS the breadcrumb and title bar do the going back, so
/// nothing is drawn unless [showOnDesktop] says the screen has no other way back. [onPressed]
/// defaults to popping the route.
class AppBackButton extends StatelessWidget {
  final VoidCallback? onPressed;
  final bool showOnDesktop;
  final double size;

  const AppBackButton({super.key, this.onPressed, this.showOnDesktop = false, this.size = AppDimens.headerControl});

  @override
  Widget build(BuildContext context) {
    final onTap = onPressed ?? () => Navigator.of(context).maybePop();
    if (AppPlatform.isDesktop && !showOnDesktop) return const SizedBox.shrink();
    if (!AppPlatform.isDesktop && Platform.isAndroid) {
      return IconButton(tooltip: 'Back', onPressed: onTap, color: AppColors.paper, icon: const BackButtonIcon());
    }
    return Tooltip(
      message: 'Back',
      child: Semantics(
        button: true,
        label: 'Back',
        excludeSemantics: true,
        child: GestureDetector(
          onTap: onTap,
          behavior: HitTestBehavior.opaque,
          child: SizedBox(
            height: size,
            child: const Padding(
              padding: EdgeInsets.only(right: AppSpacing.sm),
              child: Center(child: AppIcon(AppIconType.chevronLeft, size: 22)),
            ),
          ),
        ),
      ),
    );
  }
}
