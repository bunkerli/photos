import 'dart:io' show Platform;

import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_text.dart';
import 'package:bunkerli_photos/widgets/app_switch.dart';
import 'package:bunkerli_photos/widgets/item_group.dart';
import 'package:bunkerli_photos/widgets/screen_header.dart';

export 'package:bunkerli_photos/widgets/item_group.dart';

/// The side margin of a settings-style page.
EdgeInsets get settingsPagePadding =>
    EdgeInsets.symmetric(horizontal: ScreenHeader.inline ? AppSpacing.xxl : AppSpacing.lg);

/// A page whose content sits in a box: the same margin at the top as at the sides. Used inside
/// a scroll view, so it moves the content and not the scroll bar.
EdgeInsets get settingsBoxPadding => settingsPagePadding.copyWith(top: settingsPagePadding.left);

EdgeInsets get settingsRowPadding => EdgeInsets.symmetric(vertical: Platform.isAndroid ? 15 : AppSpacing.md);

TextStyle settingsNote({Color? color}) => AppText.caption(color: color).copyWith(letterSpacing: 0);

class SettingsSwitchRow extends InteractiveItem {
  /// [enabled] false greys the row out and stops it responding.
  SettingsSwitchRow({
    super.key,
    required String title,
    String? subtitle,
    required bool value,
    required ValueChanged<bool> onChanged,
    super.enabled,
  }) : super(
         onTap: () => onChanged(!value),
         child: _SwitchRowContent(
           title: title,
           subtitle: subtitle,
           value: value,
           onChanged: onChanged,
           enabled: enabled,
         ),
       );
}

class _SwitchRowContent extends StatelessWidget {
  final String title;
  final String? subtitle;
  final bool value;
  final ValueChanged<bool> onChanged;
  final bool enabled;

  const _SwitchRowContent({
    required this.title,
    required this.subtitle,
    required this.value,
    required this.onChanged,
    required this.enabled,
  });

  @override
  Widget build(BuildContext context) {
    return Semantics(
      container: true,
      toggled: value,
      enabled: enabled,
      label: title,
      hint: subtitle,
      excludeSemantics: true,
      onTap: enabled ? () => onChanged(!value) : null,
      child: Padding(
        padding: settingsRowPadding,
        child: Row(
          crossAxisAlignment: subtitle == null ? CrossAxisAlignment.center : CrossAxisAlignment.start,
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(title, style: AppText.row()),
                  if (subtitle != null) ...[
                    const SizedBox(height: AppSpacing.xs),
                    Text(subtitle!, style: settingsNote()),
                  ],
                ],
              ),
            ),
            const SizedBox(width: AppSpacing.xxl),
            AppSwitch(value: value, onChanged: onChanged, enabled: enabled),
          ],
        ),
      ),
    );
  }
}
