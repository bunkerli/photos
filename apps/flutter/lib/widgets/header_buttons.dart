import 'package:flutter/material.dart' show Tooltip;
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';
import 'package:bunkerli_photos/theme/app_platform.dart';
import 'package:bunkerli_photos/theme/app_text.dart';
import 'package:bunkerli_photos/widgets/mac_icon_button.dart';

class HeaderIconButton extends StatelessWidget {
  final AppIconType? icon;
  final Widget? child;
  final String label;
  final VoidCallback onTap;

  const HeaderIconButton({super.key, required this.icon, required this.label, required this.onTap}) : child = null;

  const HeaderIconButton.custom({super.key, required Widget this.child, required this.label, required this.onTap})
    : icon = null;

  @override
  Widget build(BuildContext context) {
    if (AppPlatform.isDesktop) {
      return MacIconButton(
        icon: child ?? AppIcon(icon!, size: MacIconButton.iconSize),
        label: label,
        onTap: onTap,
      );
    }
    return Tooltip(
      message: label,
      child: Semantics(
        button: true,
        label: label,
        excludeSemantics: true,
        child: GestureDetector(
          onTap: onTap,
          child: Container(
            width: AppDimens.headerControl,
            height: AppDimens.headerControl,
            decoration: BoxDecoration(
              color: AppColors.raised,
              borderRadius: BorderRadius.circular(AppRadius.full),
              border: Border.all(color: AppColors.hairlineStrong),
            ),
            child: Center(child: child ?? AppIcon(icon!, size: 17)),
          ),
        ),
      ),
    );
  }
}

class HeaderTextButton extends StatelessWidget {
  final String label;
  final VoidCallback onTap;

  const HeaderTextButton({super.key, required this.label, required this.onTap});

  @override
  Widget build(BuildContext context) {
    return GestureDetector(
      onTap: onTap,
      behavior: HitTestBehavior.opaque,
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: AppSpacing.sm),
        child: Text(label, style: AppText.row(color: AppColors.cipher)),
      ),
    );
  }
}

/// A header action as an icon: a [MacIconButton] on macOS, a glass button on iOS, [HeaderIconButton]
/// elsewhere. Disabled while [onTap] is null.
class HeaderActionButton extends StatelessWidget {
  final AppIconType icon;
  final String label;
  final VoidCallback? onTap;
  final bool destructive;

  const HeaderActionButton({
    super.key,
    required this.icon,
    required this.label,
    required this.onTap,
    this.destructive = false,
  });

  @override
  Widget build(BuildContext context) {
    final color = destructive ? AppColors.alert : null;
    final enabled = onTap != null;
    final glyph = AppIcon(icon, size: MacIconButton.iconSize, color: color);
    final Widget button;
    if (AppPlatform.isDesktop) {
      button = MacIconButton(icon: glyph, label: label, onTap: onTap);
    } else {
      button = HeaderIconButton.custom(label: label, onTap: onTap ?? () {}, child: glyph);
    }
    return Semantics(
      enabled: enabled,
      child: Opacity(opacity: enabled ? 1 : 0.35, child: button),
    );
  }
}
