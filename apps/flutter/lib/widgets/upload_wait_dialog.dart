import 'package:flutter/widgets.dart';

import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_text.dart';
import 'app_dialog.dart';
import 'pill_button.dart';

/// How many of some photos are still on their way to the server, and how many failed to get there.
class UploadsLeft {
  UploadsLeft(PhotosApp app, List<String> keys) {
    for (final key in keys) {
      final photo = app.photoByKey(key: key);
      if (photo == null || (photo.recordKey != null && !photo.isPending)) continue;
      if (photo.pendingStatus == 'failed' || photo.pendingStatus == 'conflicted') {
        failed++;
      } else {
        uploading++;
      }
    }
  }

  int uploading = 0;
  int failed = 0;
}

/// "Uploading photos": open until [keys] have reached the server (checked whenever [changes]
/// fires), then pops with what is left; Cancel pops with null.
class UploadWaitDialog extends StatefulWidget {
  const UploadWaitDialog({
    super.key,
    required this.app,
    required this.keys,
    required this.changes,
    required this.total,
  });

  final PhotosApp app;
  final List<String> keys;
  final Listenable changes;
  final int total;

  @override
  State<UploadWaitDialog> createState() => _UploadWaitDialogState();
}

class _UploadWaitDialogState extends State<UploadWaitDialog> {
  late int _waiting = widget.total;

  @override
  void initState() {
    super.initState();
    widget.changes.addListener(_check);
  }

  @override
  void dispose() {
    widget.changes.removeListener(_check);
    super.dispose();
  }

  void _check() {
    final left = UploadsLeft(widget.app, widget.keys);
    if (left.uploading == 0) {
      widget.changes.removeListener(_check);
      Navigator.of(context).pop(left);
      return;
    }
    setState(() => _waiting = left.uploading);
  }

  @override
  Widget build(BuildContext context) => AppDialog(
    children: [
      const AppDialogTitle('Uploading photos'),
      AppDialogPadding(
        child: Text(
          '$_waiting photo${_waiting == 1 ? '' : 's'} waiting to upload',
          style: AppText.caption(color: AppColors.inkDim),
        ),
      ),
      AppDialogPadding(
        child: PillButton(
          label: 'Cancel',
          kind: PillButtonKind.secondary,
          onPressed: () => Navigator.of(context).pop(),
        ),
      ),
    ],
  );
}
