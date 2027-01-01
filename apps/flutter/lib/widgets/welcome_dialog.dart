import 'package:flutter/material.dart' show AlertDialog, showDialog;
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';
import 'package:bunkerli_photos/theme/app_text.dart';
import 'package:bunkerli_photos/widgets/pill_button.dart';

/// One short point in the [showWelcomeDialog] list.
typedef WelcomePoint = ({AppIconType icon, String title, String text});

List<WelcomePoint> welcomePoints({required bool photos}) {
  final items = photos ? 'photos' : 'files';
  final item = photos ? 'photo' : 'file';
  return [
    (
      icon: AppIconType.lock,
      title: 'Experimental',
      text: 'Bunkerli aims to encrypt your $items before they are uploaded. It may lose or expose data.',
    ),
    (icon: AppIconType.history, title: 'Version history', text: 'Earlier versions of a $item are kept where possible.'),
    (
      icon: AppIconType.stack,
      title: 'Don\'t worry about duplicates',
      text: 'Bunkerli tries to store identical $items only once.',
    ),
    (
      icon: AppIconType.mirror,
      title: 'Want another copy?',
      text: 'Keep complete copies of your $items somewhere else too.',
    ),
  ];
}

/// The brief "how this app works" shown once, right after a first sign-in.
Future<bool?> showWelcomeDialog(
  BuildContext context, {
  required String title,
  required List<WelcomePoint> points,
  String buttonLabel = 'Get started',
}) => showDialog<bool>(
  context: context,
  builder: (context) => AlertDialog(
    backgroundColor: AppColors.raised,
    title: Text(title, style: AppText.heading()),
    content: SingleChildScrollView(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          for (final point in points)
            Padding(
              padding: const EdgeInsets.only(bottom: AppSpacing.lg),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Padding(
                    padding: const EdgeInsets.only(top: 2),
                    child: AppIcon(point.icon, size: 20, color: AppColors.cipher),
                  ),
                  const SizedBox(width: AppSpacing.md),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(point.title, style: AppText.weighted(AppText.body(), FontWeight.w500)),
                        Text(point.text, style: AppText.row(color: AppColors.inkDim)),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          SizedBox(
            width: double.infinity,
            child: PillButton(label: buttonLabel, onPressed: () => Navigator.of(context).pop(true)),
          ),
        ],
      ),
    ),
  ),
);
