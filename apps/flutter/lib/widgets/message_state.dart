import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';
import 'package:bunkerli_photos/theme/app_text.dart';

/// What a screen shows in place of its content when it could not load it: [message], centred.
/// Nothing being there is an [EmptyState]; a wait is a `DelayedLoadingIndicator`.
class MessageState extends StatelessWidget {
  final String message;
  final AppIconType? icon;

  const MessageState(this.message, {super.key, this.icon});

  @override
  Widget build(BuildContext context) => Center(
    child: Padding(
      padding: const EdgeInsets.all(AppSpacing.xxl),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          if (icon != null) ...[AppIcon(icon!, size: 30, color: AppColors.inkFaint), const SizedBox(height: 10)],
          Text(message, textAlign: TextAlign.center, style: AppText.body().copyWith(fontSize: 20, height: 1.25)),
        ],
      ),
    ),
  );
}
