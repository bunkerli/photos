import 'package:flutter/material.dart' show Dialog, showDialog;
import 'package:flutter/widgets.dart';

import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_text.dart';
import 'pill_button.dart';

/// Opens a centred modal: [builder] returns an [AppDialog] (usually a stateful widget around
/// one). The app has no bottom sheets.
Future<T?> showAppDialog<T>(BuildContext context, {required WidgetBuilder builder, bool barrierDismissible = true}) =>
    showDialog<T>(context: context, barrierDismissible: barrierDismissible, builder: builder);

/// The card of a dialog: solid `raised` with a hairline border and no glass. Build its
/// [children] from the panel rows (`PanelSegments`, `PanelToggle`), an `AppTextField` and
/// `PillButton`s, using [AppDialogTitle] and [AppDialogPadding] for the spacing.
class AppDialog extends StatelessWidget {
  final List<Widget> children;
  final double width;

  const AppDialog({super.key, required this.children, this.width = 340});

  @override
  Widget build(BuildContext context) => Dialog(
    backgroundColor: const Color(0x00000000),
    elevation: 0,
    insetPadding: const EdgeInsets.all(AppSpacing.xxl),
    child: ConstrainedBox(
      constraints: BoxConstraints(maxWidth: width),
      child: DecoratedBox(
        decoration: BoxDecoration(
          color: AppColors.raised,
          borderRadius: BorderRadius.circular(AppRadius.l),
          border: Border.all(color: AppColors.hairline),
          boxShadow: const [BoxShadow(color: Color(0x33000000), blurRadius: 32, offset: Offset(0, 10))],
        ),
        child: DefaultTextStyle(
          style: AppText.body(),
          child: SingleChildScrollView(
            padding: const EdgeInsets.symmetric(vertical: AppSpacing.md),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: children,
            ),
          ),
        ),
      ),
    ),
  );
}

/// The heading line of an [AppDialog].
class AppDialogTitle extends StatelessWidget {
  final String text;

  const AppDialogTitle(this.text, {super.key});

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.fromLTRB(AppSpacing.lg, AppSpacing.sm, AppSpacing.lg, AppSpacing.sm),
    child: Text(text, style: AppText.heading()),
  );
}

/// The side and vertical room a non-row child of an [AppDialog] (a field, buttons) keeps,
/// the same as the panel rows.
class AppDialogPadding extends StatelessWidget {
  final Widget child;

  const AppDialogPadding({super.key, required this.child});

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.sm),
    child: child,
  );
}

/// The bottom row of an [AppDialog]: a secondary Cancel on the left and the primary action on
/// the right, which is disabled while [onConfirm] is null.
class AppDialogButtons extends StatelessWidget {
  final String confirmLabel;
  final VoidCallback? onConfirm;
  final String cancelLabel;

  const AppDialogButtons({super.key, required this.confirmLabel, required this.onConfirm, this.cancelLabel = 'Cancel'});

  @override
  Widget build(BuildContext context) => AppDialogPadding(
    child: Row(
      children: [
        Expanded(
          child: PillButton(
            label: cancelLabel,
            kind: PillButtonKind.secondary,
            onPressed: () => Navigator.of(context).pop(),
          ),
        ),
        const SizedBox(width: AppSpacing.sm),
        Expanded(
          child: PillButton(label: confirmLabel, onPressed: onConfirm),
        ),
      ],
    ),
  );
}
