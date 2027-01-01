import 'package:flutter/material.dart' show Tooltip;
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';

import '../theme/app_platform.dart';

/// The macOS header's icon button: the icon-only form of a secondary [PillButton], a rounded
/// square with a soft gray fill, no outline, and a stronger fill on hover.
class MacIconButton extends StatefulWidget {
  static const size = 32.0;
  static const iconSize = 17.0;

  final Widget icon;
  final String label;
  final VoidCallback? onTap;

  const MacIconButton({super.key, required this.icon, required this.label, required this.onTap});

  @override
  State<MacIconButton> createState() => _MacIconButtonState();
}

class _MacIconButtonState extends State<MacIconButton> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final enabled = widget.onTap != null;
    return Tooltip(
      message: widget.label,
      child: Semantics(
        button: true,
        enabled: enabled,
        label: widget.label,
        excludeSemantics: true,
        child: MouseRegion(
          cursor: enabled ? SystemMouseCursors.click : MouseCursor.defer,
          onEnter: (_) => setState(() => _hover = true),
          onExit: (_) => setState(() => _hover = false),
          child: GestureDetector(
            onTap: widget.onTap,
            behavior: HitTestBehavior.opaque,
            child: Container(
              width: MacIconButton.size,
              height: MacIconButton.size,
              decoration: BoxDecoration(
                color: _hover && enabled ? AppColors.hairlineStrong : AppColors.hairline,
                borderRadius: BorderRadius.circular(AppRadius.s),
              ),
              child: Center(child: widget.icon),
            ),
          ),
        ),
      ),
    );
  }
}

/// An icon action in a screen header: a [MacIconButton] on macOS, a bare icon elsewhere.
class HeaderIconAction extends StatelessWidget {
  final AppIconType icon;
  final String label;
  final VoidCallback? onTap;
  final Color? color;

  const HeaderIconAction({super.key, required this.icon, required this.label, required this.onTap, this.color});

  @override
  Widget build(BuildContext context) {
    if (AppPlatform.isDesktop) {
      return Padding(
        padding: const EdgeInsets.only(left: AppSpacing.xs),
        child: Opacity(
          opacity: onTap == null ? 0.35 : 1,
          child: MacIconButton(
            icon: AppIcon(icon, size: MacIconButton.iconSize, color: color),
            label: label,
            onTap: onTap,
          ),
        ),
      );
    }
    return Tooltip(
      message: label,
      child: Semantics(
        button: true,
        enabled: onTap != null,
        label: label,
        excludeSemantics: true,
        child: GestureDetector(
          onTap: onTap,
          behavior: HitTestBehavior.opaque,
          child: Opacity(
            opacity: onTap == null ? 0.35 : 1,
            child: Padding(
              padding: const EdgeInsets.all(AppSpacing.sm),
              child: AppIcon(icon, size: 22, color: color),
            ),
          ),
        ),
      ),
    );
  }
}
