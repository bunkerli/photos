import 'package:flutter/foundation.dart';

import '../src/rust/api/bunkerli.dart';
import 'build_flags.dart';
import 'session_model.dart';

/// Photo search as the screens see it: its switches and whether the index is still being built,
/// read again whenever the core says they changed.
class SearchModel extends ChangeNotifier {
  SearchModel(this.session);

  final SessionModel session;
  PhotosApp? _app;
  PhotoSearchInfo? info;
  bool _reading = false;
  bool _again = false;

  bool get enabled => BuildFlags.semanticSearch && (info?.enabled ?? false);

  /// Follows search for the library on show; called again when another library is opened.
  void watch(PhotosApp app) {
    _app = app;
    app.watchPhotoSearch(listenerChanged: reload);
    reload();
  }

  void stop() {
    _app?.unwatchPhotoSearch();
    _app = null;
    if (info != null) {
      info = null;
      notifyListeners();
    }
  }

  Future<void> reload() async {
    final app = _app;
    if (app == null) return;
    if (_reading) {
      _again = true;
      return;
    }
    _reading = true;
    try {
      final read = await app.photoSearch();
      if (identical(app, _app) && read != info) {
        info = read;
        notifyListeners();
      }
    } catch (_) {}
    _reading = false;
    if (_again) {
      _again = false;
      reload();
    }
  }

  Future<void> setEnabled(bool on) async {
    final app = _app;
    if (app == null) return;
    try {
      await app.setPhotoSearch(enabled: on);
    } catch (e) {
      session.showToast("Couldn't save this setting: ${SessionModel.describe(e)}");
    }
    reload();
  }
}
