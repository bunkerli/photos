import 'package:share_plus/share_plus.dart';

import 'photos_model.dart';
import 'session_dialogs.dart';
import 'session_model.dart';

extension SharePhotos on PhotosModel {
  /// Shares the photos' originals through the system share sheet, each as it came (fetched first
  /// when it is not on this device; from a mirror, after its read cost is allowed). Android has no
  /// Live Photo bundle, so a Live Photo goes as its still.
  Future<void> share(List<String> keys) async {
    final app = this.app;
    if (app == null) return;
    final photos = [for (final key in keys) ?app.photoByKey(key: key)];
    if (photos.isEmpty) return;
    final shown = [for (final p in photos) p.key];
    if (session.isMirror) {
      final cost = await app.mirrorCostOfOriginals(keys: shown);
      if (!await session.approveMirrorCost(cost)) return;
    }
    try {
      final title = photos.length == 1 ? 'Preparing to share' : 'Preparing ${photos.length} photos to share';
      final local = shown.every((key) => app.hasOriginalLocally(key: key));
      final paths = await session.runWithProgress(
        title,
        showAfter: local ? const Duration(seconds: 2) : const Duration(milliseconds: 250),
        (run) async {
          final out = <String>[];
          for (final key in shown) {
            if (run.isCancelled) break;
            out.add(await app.originalToShare(key: key));
          }
          return out;
        },
      );
      if (paths == null || paths.isEmpty) return;
      await SharePlus.instance.share(ShareParams(files: [for (final path in paths) XFile(path)]));
    } catch (e) {
      session.showToast("Couldn't share: ${SessionModel.describe(e)}");
    }
  }
}
