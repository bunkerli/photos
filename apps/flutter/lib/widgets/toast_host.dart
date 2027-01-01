import 'package:flutter/material.dart';

import '../app/session_model.dart';
import '../theme/app_colors.dart';
import '../theme/app_platform.dart';
import 'adaptive_tab_bar.dart';
import '../theme/app_dimens.dart';
import '../theme/app_text.dart';

/// Shows the session's toast at the bottom of the window over [child].
class ToastHost extends StatelessWidget {
  const ToastHost({super.key, required this.session, required this.child});

  final SessionModel session;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    return Stack(
      children: [
        child,
        ListenableBuilder(
          listenable: session,
          builder: (context, _) {
            final toast = session.toast;
            return Positioned(
              left: 0,
              right: 0,
              bottom: AppPlatform.isDesktop ? AppSpacing.xxl : AdaptiveTabBar.extentOf(context) + AppSpacing.sm,
              child: SafeArea(
                top: false,
                bottom: AppPlatform.isDesktop,
                child: Center(
                  child: AnimatedSwitcher(
                    duration: const Duration(milliseconds: 200),
                    child: toast == null
                        ? const SizedBox.shrink()
                        : _ToastCard(key: ValueKey(toast), toast: toast, session: session),
                  ),
                ),
              ),
            );
          },
        ),
      ],
    );
  }
}

class _ToastCard extends StatelessWidget {
  const _ToastCard({super.key, required this.toast, required this.session});

  final Toast toast;
  final SessionModel session;

  @override
  Widget build(BuildContext context) {
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: () => session.dismissToast(),
      child: Container(
        constraints: const BoxConstraints(maxWidth: 480),
        padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.md),
        decoration: BoxDecoration(
          color: AppColors.raised,
          borderRadius: BorderRadius.circular(AppRadius.m),
          border: Border.all(color: AppColors.hairline, width: 1),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Flexible(child: Text(toast.text, style: AppText.body())),
            if (toast.actionLabel != null && toast.action != null) ...[
              const SizedBox(width: 16),
              _ToastActionButton(
                label: toast.actionLabel!,
                onPressed: () {
                  final action = toast.action;
                  if (action == null) return;
                  action();
                  session.dismissToast();
                },
              ),
            ],
          ],
        ),
      ),
    );
  }
}

class _ToastActionButton extends StatelessWidget {
  const _ToastActionButton({required this.label, required this.onPressed});

  final String label;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) => TextButton(
    onPressed: onPressed,
    child: Text(label, style: AppText.body(color: AppColors.primary)),
  );
}
