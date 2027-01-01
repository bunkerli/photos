import 'dart:async';

import 'package:flutter/widgets.dart';

import '../app/backup_model.dart';
import '../app/dev.dart';
import '../app/photos_model.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_text.dart';
import '../widgets/app_dialog.dart';
import '../widgets/app_switch.dart';
import '../widgets/pill_button.dart';

/// One point of the welcome: an icon, a title and, under it, a line of text or a control.
class WelcomePoint extends StatelessWidget {
  const WelcomePoint({super.key, required this.icon, required this.title, this.text, this.trailing});

  final AppIconType icon;
  final String title;
  final String? text;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) => Row(
    crossAxisAlignment: trailing == null ? CrossAxisAlignment.start : CrossAxisAlignment.center,
    children: [
      Padding(
        padding: const EdgeInsets.only(top: 2),
        child: AppIcon(icon, size: 20, color: AppColors.cipher),
      ),
      const SizedBox(width: AppSpacing.md),
      Expanded(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(title, style: AppText.weighted(AppText.body(), FontWeight.w500)),
            if (text != null) Text(text!, style: AppText.row(color: AppColors.inkDim)),
          ],
        ),
      ),
      if (trailing != null) ...[const SizedBox(width: AppSpacing.md), trailing!],
    ],
  );
}

/// The welcome shown once after a first sign-in: the shared points, then [extra].
class WelcomeDialog extends StatelessWidget {
  const WelcomeDialog({super.key, required this.noun, this.busy = false, this.extra = const [], required this.done});

  /// "file" or "photo".
  final String noun;
  final bool busy;
  final List<Widget> extra;
  final void Function(bool?) done;

  @override
  Widget build(BuildContext context) => AppDialog(
    width: 400,
    children: [
      const AppDialogTitle('Welcome to Bunkerli Photos'),
      AppDialogPadding(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: AppSpacing.lg,
          children: [
            WelcomePoint(
              icon: AppIconType.lock,
              title: 'Experimental',
              text: "Bunkerli aims to encrypt your ${noun}s on this device and sync them to your others. It hasn't been reviewed and may lose or expose data.",
            ),
            WelcomePoint(
              icon: AppIconType.mirror,
              title: 'Keep your own copy',
              text: "Don't rely on Bunkerli as a backup. Keep complete copies of your ${noun}s somewhere else.",
            ),
            ...extra,
          ],
        ),
      ),
      AppDialogPadding(
        child: PillButton(label: busy ? 'Saving…' : "Let's go", onPressed: busy ? null : () => done(true)),
      ),
    ],
  );
}

/// The Photos welcome: the shared points, then (where this device can offer it) the device
/// backup switch. It saves at once and is never turned on for the person.
class PhotosWelcomeDialog extends StatefulWidget {
  const PhotosWelcomeDialog({super.key, required this.model});

  final PhotosModel model;

  @override
  State<PhotosWelcomeDialog> createState() => _PhotosWelcomeDialogState();
}

class _PhotosWelcomeDialogState extends State<PhotosWelcomeDialog> {
  late bool _backupOn = widget.model.backup.enabled;
  bool _busy = false;
  String? _error;
  bool? _room;

  @override
  void initState() {
    super.initState();
    if (BackupModel.supported) unawaited(_readRoom());
  }

  Future<void> _readRoom() async {
    final core = widget.model.session.core;
    if (core == null) return;
    final full = await core.vaultFull();
    if (mounted) setState(() => _room = !full || _backupOn);
  }

  Future<void> _change(bool value) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    final backup = widget.model.backup;
    await backup.setEnabled(value);
    final app = widget.model.app;
    if (app != null) {
      final read = await app.deviceBackup();
      if (!mounted) return;
      _backupOn = read.enabled;
      if (value && !read.enabled) {
        _error = read.auth == 'unavailable'
            ? 'Device backup is unavailable on this device.'
            : 'Allow Photos access in system settings to enable device backup.';
      }
    }
    if (mounted) setState(() => _busy = false);
  }

  @override
  Widget build(BuildContext context) => WelcomeDialog(
    noun: 'photo',
    busy: _busy,
    done: (v) => Navigator.of(context).pop(v),
    extra: [
      if (_room == true)
        WelcomePoint(
          icon: AppIconType.image,
          title: 'Automatically back up this device?',
          trailing: Semantics(
            identifier: 'welcome.backup',
            label: 'Automatically back up this device?',
            child: AppSwitch(value: _backupOn, enabled: !_busy, onChanged: _change),
          ),
        ),
      if (_error != null) Text(_error!, style: AppText.row(color: AppColors.alert)),
    ],
  );
}

extension PhotosWelcome on PhotosModel {
  /// Shown once per device after a first sign-in (not with `--no-welcome`, for the UI tests).
  /// The flag is set before the dialog opens, so quitting with it open does not bring it back.
  Future<void> showWelcomeIfNew() async {
    final settings = session.deviceSettings;
    if (app == null || settings == null || settings.welcomedPhotos || DevArgs.noWelcome) return;
    await session.updateDeviceSettings(settings.copyWith(welcomedPhotos: true));
    final context = session.navigator.currentContext;
    if (context == null || !context.mounted) return;
    await showAppDialog<bool>(context, builder: (_) => PhotosWelcomeDialog(model: this));
  }
}
