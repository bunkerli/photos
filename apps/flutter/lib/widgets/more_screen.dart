import 'package:bunkerli_photos/widgets/app_header.dart';
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';
import 'package:bunkerli_photos/theme/app_text.dart';
import 'package:bunkerli_photos/widgets/app_screen.dart';
import 'package:bunkerli_photos/widgets/phone_tab_shell.dart';
import 'package:bunkerli_photos/widgets/settings_layout.dart';

class MoreEntry {
  final AppIconType icon;
  final String label;
  final String? hint;
  final bool selected;
  final void Function(BuildContext context) onTap;

  /// The id the UI tests find the row by (`nav.<screen>`).
  final String? id;

  const MoreEntry({
    required this.icon,
    required this.label,
    required this.onTap,
    this.hint,
    this.selected = false,
    this.id,
  });
}

class MoreSection {
  final String? title;
  final List<MoreEntry> entries;

  const MoreSection(this.entries, {this.title});
}

/// The last tab on iOS: everything that has no tab of its own, in rows grouped like Settings.
/// Each row opens its screen on this tab's navigator, so the tab bar stays.
class MoreScreen extends StatelessWidget {
  final List<MoreSection> sections;
  final Widget? footer;

  const MoreScreen({super.key, required this.sections, this.footer});

  @override
  Widget build(BuildContext context) {
    return AppScreen(
      header: const AppHeader(title: 'More'),
      body: ListView(
        padding: settingsBoxPadding.copyWith(bottom: AppSpacing.lg).underBar(context),
        children: [
          for (final section in sections)
            ItemGroup(section.title, [for (final entry in section.entries) _row(context, entry)]),
          if (footer case final footer?) footer,
        ],
      ),
    );
  }

  Widget _row(BuildContext context, MoreEntry entry) => InteractiveItem(
    onTap: () => entry.onTap(context),
    child: Semantics(
      identifier: entry.id,
      button: true,
      selected: entry.selected,
      label: entry.label,
      hint: entry.hint,
      excludeSemantics: true,
      child: Padding(
        padding: settingsRowPadding,
        child: Row(
          children: [
            AppIcon(entry.icon, size: 20, color: entry.selected ? AppColors.cipher : AppColors.inkDim),
            const SizedBox(width: AppSpacing.md),
            Expanded(
              child: Text(entry.label, style: AppText.row(color: entry.selected ? AppColors.cipher : null)),
            ),
            AppIcon(AppIconType.chevronRight, size: 18, color: AppColors.inkFaint),
          ],
        ),
      ),
    ),
  );
}
