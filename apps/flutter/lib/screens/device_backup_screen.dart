import 'package:flutter/widgets.dart';

import '../app/backup_model.dart';
import '../app/photos_model.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_text.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/app_switch.dart';
import '../widgets/pill_button.dart';
import '../widgets/settings_layout.dart';

/// Backing up in Settings → This device (`photosDeviceRows`): the switch with what it is doing,
/// whether to offer clean-up, the last pass's problem, and the photos not backed up.
List<Widget> deviceBackupRows(BuildContext context, PhotosModel model) {
  final backup = model.backup;
  final info = backup.info;
  return [
    Semantics(
      identifier: 'settings.backup',
      child: SettingsSwitchRow(
        title: 'Back up this device',
        subtitle: backup.detail,
        value: backup.enabled,
        onChanged: backup.setEnabled,
      ),
    ),
    if (backup.enabled)
      SettingsSwitchRow(
        title: 'Ask to clean up local photos',
        value: info?.askToCleanUp ?? true,
        onChanged: backup.setAskToCleanUp,
      ),
    if (info?.error != null)
      Padding(
        padding: const EdgeInsets.only(bottom: AppSpacing.md),
        child: Text(
          'The last backup pass had a problem: ${info!.error}',
          style: AppText.caption(color: AppColors.alert),
        ),
      ),
    if (info != null && info.conflicts.isNotEmpty)
      InteractiveItem(
        onTap: () =>
            Navigator.of(context).push(PageRouteBuilder(pageBuilder: (_, _, _) => DeviceBackupScreen(backup: backup))),
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 12),
          child: Text('Not backed up (${info.conflicts.length})', style: AppText.row(color: AppColors.alert)),
        ),
      ),
  ];
}

/// Back up this device (`DeviceBackupScreen`): one switch, and a line that says exactly what
/// state backup is in, since there is nothing else to look at once it is on.
class DeviceBackupScreen extends StatelessWidget {
  const DeviceBackupScreen({super.key, required this.backup});

  final BackupModel backup;

  @override
  Widget build(BuildContext context) => AppScreen(
    header: AppHeader(title: 'Back up this device', onBack: AppHeader.popOf(context)),
    body: ListenableBuilder(
      listenable: backup,
      builder: (context, _) {
        final info = backup.info;
        Widget note(String text, TextStyle style) => Padding(
          padding: const EdgeInsets.only(top: AppSpacing.md),
          child: Text(text, style: style),
        );
        return SingleChildScrollView(
          padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.md),
          child: Center(
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 520),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    "New photos and videos from this device's library are encrypted and uploaded in the background when the system allows it. Don't rely on this as your only copy.",
                    style: AppText.body(color: AppColors.inkDim),
                  ),
                  Padding(
                    padding: const EdgeInsets.only(top: AppSpacing.xl + AppSpacing.md, bottom: AppSpacing.md),
                    child: Row(
                      children: [
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            spacing: 2,
                            children: [
                              Text('Back up automatically', style: AppText.row()),
                              Text(backup.statusLine, style: AppText.caption(color: AppColors.inkFaint)),
                            ],
                          ),
                        ),
                        AppSwitch(value: backup.enabled, onChanged: backup.setEnabled),
                      ],
                    ),
                  ),
                  if (info?.auth == 'denied')
                    note(
                      'Photos access was denied, so nothing is being backed up. Turn it on for Bunkerli Photos in this device\'s system settings, then switch this back on.',
                      AppText.body(color: AppColors.alert),
                    ),
                  if (info?.auth == 'limited')
                    note(
                      "Only a limited selection of photos is shared with Bunkerli Photos. To back up everything, allow full access in this device's system settings.",
                      AppText.caption(color: AppColors.inkFaint),
                    ),
                  if (info != null && (info.found > 0 || info.status == 'syncing'))
                    Padding(
                      padding: const EdgeInsets.only(top: AppSpacing.lg),
                      child: Text(
                        '${info.found} on this device · ${info.imported} imported'
                        '${info.skipped == 0 ? '' : ' · ${info.skipped} already there'}'
                        '${info.failed == 0 ? '' : ' · ${info.failed} failed'}',
                        style: AppText.data(color: AppColors.inkDim),
                      ),
                    ),
                  if (info != null && info.conflicts.isNotEmpty) ...[
                    Padding(
                      padding: const EdgeInsets.only(top: AppSpacing.xl),
                      child: Text(
                        'Not backed up (${info.conflicts.length})',
                        style: AppText.row(color: AppColors.alert),
                      ),
                    ),
                    Padding(
                      padding: const EdgeInsets.only(top: AppSpacing.xs),
                      child: Text(
                        'These are already in your vault, but with different details, so they were left alone rather than added a second time.',
                        style: AppText.caption(color: AppColors.inkFaint),
                      ),
                    ),
                    for (final conflict in info.conflicts)
                      Padding(
                        padding: const EdgeInsets.only(top: AppSpacing.sm),
                        child: Text(conflict.message, style: AppText.caption()),
                      ),
                    Padding(
                      padding: const EdgeInsets.only(top: AppSpacing.md),
                      child: PillButton(
                        label: 'Dismiss',
                        kind: PillButtonKind.secondary,
                        onPressed: backup.dismissConflicts,
                      ),
                    ),
                  ],
                  if (info?.error != null)
                    note('The last backup pass had a problem: ${info!.error}', AppText.body(color: AppColors.alert)),
                ],
              ),
            ),
          ),
        );
      },
    ),
  );
}
