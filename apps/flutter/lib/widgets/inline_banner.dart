import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';
import 'package:bunkerli_photos/theme/app_text.dart';

/// Inline banner per design-system.md §7 — used here for the outbox/sync
/// status: what's pending, whether we're offline, and a tap-to-retry link
/// when something failed. This is the visible half of the outbox pattern at
/// the app-wide level (per-row badges cover the per-item half).
class InlineBanner extends StatelessWidget {
  final AppIconType icon;
  final String text;
  final String? actionLabel;
  final VoidCallback? onAction;
  final Color? accent;

  /// An amber box with no outline, for something worth acting on but not an error.
  final bool warning;

  const InlineBanner({
    super.key,
    required this.icon,
    required this.text,
    this.actionLabel,
    this.onAction,
    this.accent,
    this.warning = false,
  });

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.md),
      decoration: BoxDecoration(
        color: warning ? AppColors.warningFill : AppColors.raised,
        borderRadius: BorderRadius.circular(AppRadius.m),
        border: warning ? null : Border.all(color: AppColors.hairlineStrong),
      ),
      child: Row(
        children: [
          AppIcon(icon, size: 17, color: warning ? AppColors.warningInk : accent ?? AppColors.inkDim),
          const SizedBox(width: AppSpacing.md),
          Expanded(
            child: Text(text, style: AppText.body(color: warning ? AppColors.warningInk : AppColors.inkDim)),
          ),
          if (actionLabel != null)
            GestureDetector(
              onTap: onAction,
              child: Padding(
                padding: const EdgeInsets.only(left: AppSpacing.md),
                child: Text(actionLabel!, style: AppText.row(color: AppColors.cipher)),
              ),
            ),
        ],
      ),
    );
  }
}
