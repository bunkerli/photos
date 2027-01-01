import 'package:flutter/widgets.dart';

import '../app/device_photos.dart';
import '../app/photos_model.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_text.dart';
import 'pill_button.dart';
import 'sheets.dart';

/// The timeline's offer to delete photos backed up from this device (`CleanUpNotice`). It looks
/// once the device is up to date and shows when enough qualify, at most once a day.
class CleanUpNotice extends StatefulWidget {
  const CleanUpNotice({super.key, required this.model});

  final PhotosModel model;

  @override
  State<CleanUpNotice> createState() => _CleanUpNoticeState();
}

class _CleanUpNoticeState extends State<CleanUpNotice> {
  List<String>? _assets;
  bool _deleting = false;

  @override
  void initState() {
    super.initState();
    widget.model.backup.addListener(_changed);
    _changed();
  }

  @override
  void dispose() {
    widget.model.backup.removeListener(_changed);
    super.dispose();
  }

  void _changed() {
    final info = widget.model.backup.info;
    if (_assets == null && info?.cleanUpDue == true && mounted) setState(() => _assets = info!.cleanUpAssets);
  }

  Future<void> _hide() async {
    final app = widget.model.app;
    if (app == null) return;
    try {
      await app.markCleanUpDismissed();
    } catch (_) {}
    if (mounted) setState(() => _assets = null);
  }

  Future<void> _never() async {
    await _hide();
    await widget.model.backup.setAskToCleanUp(false);
  }

  Future<void> _delete() async {
    final app = widget.model.app;
    if (_assets == null || _deleting || app == null) return;
    setState(() => _deleting = true);
    final ids = await app.findCleanUpAssets();
    var confirmed = false;
    if (ids.isNotEmpty && mounted) {
      confirmed = await showConfirmDialog(
        context,
        title: 'Delete ${ids.length} from this device?',
        message: 'They stay in your vault. Android keeps them in the trash for 30 days.',
        confirmLabel: 'Delete',
        destructive: true,
      );
    }
    if (!confirmed) {
      if (mounted) setState(() => _deleting = false);
      return;
    }
    final deleted = await DevicePhotosHost.trash(ids);
    try {
      await app.markCleanUpDismissed();
    } catch (_) {}
    if (mounted) {
      setState(() {
        _deleting = false;
        _assets = null;
      });
    }
    if (!deleted) widget.model.session.showToast('The photos were left on this device.');
  }

  @override
  Widget build(BuildContext context) {
    final assets = _assets;
    if (assets == null) return const SizedBox.shrink();
    final count = assets.length;
    return Semantics(
      container: true,
      liveRegion: true,
      identifier: 'cleanUp.notice',
      child: Container(
        margin: const EdgeInsets.fromLTRB(AppSpacing.lg, 0, AppSpacing.lg, AppSpacing.lg),
        padding: const EdgeInsets.all(AppSpacing.lg),
        decoration: BoxDecoration(
          color: AppColors.raised,
          borderRadius: BorderRadius.circular(AppRadius.m),
          border: Border.all(color: AppColors.hairlineStrong),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: AppSpacing.md,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: AppSpacing.md,
              children: [
                SizedBox(width: 20, child: AppIcon(AppIconType.image, size: 18, color: AppColors.inkDim)),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    spacing: 2,
                    children: [
                      Text('Free up space on this device?', style: AppText.row()),
                      Text(
                        '$count photos are backed up and still in this device\'s gallery.',
                        style: AppText.caption(color: AppColors.inkDim),
                      ),
                    ],
                  ),
                ),
              ],
            ),
            Row(
              spacing: AppSpacing.sm,
              children: [
                PillButton(
                  label: 'Not now',
                  kind: PillButtonKind.secondary,
                  compact: true,
                  onPressed: _deleting ? null : _hide,
                ),
                PillButton(
                  label: 'Never',
                  kind: PillButtonKind.tertiary,
                  compact: true,
                  onPressed: _deleting ? null : _never,
                ),
                const Spacer(),
                PillButton(
                  label: _deleting ? 'Deleting…' : 'Delete $count',
                  kind: PillButtonKind.destructive,
                  testId: 'cleanUp.delete',
                  compact: true,
                  onPressed: _deleting ? null : _delete,
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
