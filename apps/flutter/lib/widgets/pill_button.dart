import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_text.dart';

import '../theme/app_platform.dart';

enum PillButtonKind { primary, secondary, tertiary, destructive }

/// Buttons per design-system.md §7: small rounded rectangles with no outline. Primary is filled
/// blue, secondary a soft gray fill, destructive a soft red tint, tertiary text-only in the accent
/// colour. Desktop buttons are shorter than the 44 pt touch size used elsewhere.
class PillButton extends StatefulWidget {
  final String label;
  final VoidCallback? onPressed;
  final PillButtonKind kind;
  final Widget? leading;

  /// Desktop-sized: a short, snug button sized to its label, for rows of actions.
  final bool compact;

  const PillButton({
    super.key,
    required this.label,
    required this.onPressed,
    this.kind = PillButtonKind.primary,
    this.leading,
    this.compact = false,
    this.testId,
  });

  /// The id the UI tests find the button by.
  final String? testId;

  @override
  State<PillButton> createState() => _PillButtonState();
}

class _PillButtonState extends State<PillButton> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final disabled = widget.onPressed == null;
    final hover = _hover && !disabled;
    final (background, textColor) = switch (widget.kind) {
      PillButtonKind.primary => (
        disabled
            ? AppColors.hairline
            : hover
            ? Color.alphaBlend(const Color(0x1FFFFFFF), AppColors.primary)
            : AppColors.primary,
        disabled ? AppColors.inkFaint : AppColors.onPrimary,
      ),
      PillButtonKind.secondary => (
        hover ? AppColors.hairlineStrong : AppColors.hairline,
        disabled ? AppColors.inkFaint : AppColors.paper,
      ),
      PillButtonKind.tertiary => (
        hover ? AppColors.cipherDim : const Color(0x00000000),
        disabled ? AppColors.inkFaint : AppColors.cipher,
      ),
      PillButtonKind.destructive => (
        AppColors.alert.withValues(alpha: hover ? 0.24 : 0.14),
        disabled ? AppColors.inkFaint : AppColors.alert,
      ),
    };

    final desktop = AppPlatform.isDesktop;
    final textStyle = AppText.weighted(
      AppText.row(color: textColor),
      desktop ? FontWeight.w500 : FontWeight.w600,
    ).copyWith(fontSize: widget.compact || desktop ? 13 : 14.5);
    return Semantics(
      identifier: widget.testId,
      child: MouseRegion(
        cursor: disabled ? MouseCursor.defer : SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          onTap: widget.onPressed,
          behavior: HitTestBehavior.opaque,
          child: Container(
            constraints: BoxConstraints(
              minHeight: widget.compact
                  ? 28
                  : desktop
                  ? 32
                  : 44,
            ),
            padding: widget.compact || desktop
                ? const EdgeInsets.symmetric(horizontal: AppSpacing.md, vertical: AppSpacing.xs)
                : const EdgeInsets.symmetric(horizontal: AppSpacing.xl, vertical: AppSpacing.md),
            decoration: BoxDecoration(color: background, borderRadius: BorderRadius.circular(AppRadius.s)),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                if (widget.leading != null) ...[widget.leading!, const SizedBox(width: AppSpacing.sm)],
                Text(widget.label, style: textStyle),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
