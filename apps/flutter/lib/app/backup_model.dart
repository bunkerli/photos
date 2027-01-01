import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';

import '../src/rust/api/bunkerli.dart';
import 'device_photos.dart';
import 'session_model.dart';

/// Backing up this device's photos as the screens see it (`DeviceBackupController`): read again
/// whenever the core says it changed.
class BackupModel extends ChangeNotifier {
  BackupModel(this.session);

  final SessionModel session;
  PhotosApp? _app;
  DevicePhotosHost? _host;
  AppLifecycleListener? _lifecycle;
  DeviceBackupInfo? info;
  bool _reading = false;
  bool _again = false;

  /// Whether this platform backs up its photo library.
  static bool get supported => defaultTargetPlatform == TargetPlatform.android && !kIsWeb;

  bool get enabled => info?.enabled ?? false;

  /// Hands the device's library to the vault just opened and follows backup from then on.
  Future<void> start(PhotosApp app) async {
    _app = app;
    final host = DevicePhotosHost(changed: () => _app?.deviceLibraryChanged());
    _host = host;
    _lifecycle = AppLifecycleListener(onResume: foreground);
    app.watchDeviceBackup(listenerChanged: reload);
    final auth = await DevicePhotosHost.authorization();
    if (_app != app) return;
    unawaited(
      app.startDeviceBackup(
        hostChangesSince: host.changesSince,
        hostAllAssets: host.allAssets,
        hostMaterialize: host.materialize,
        hostThumbnail: host.thumbnail,
        hostAuthorization: (ask) => DevicePhotosHost.authorization(ask: ask),
        hostAlbums: host.albums,
        hostAlbumAssetIds: host.albumAssetIds,
        hostDeviceName: host.deviceName,
        auth: auth,
      ),
    );
    reload();
  }

  void stop() {
    _app?.unwatchDeviceBackup();
    _app = null;
    _host?.dispose();
    _host = null;
    _lifecycle?.dispose();
    _lifecycle = null;
    info = null;
    notifyListeners();
  }

  /// The app came to the front: access may have been changed in system settings, and photos
  /// taken meanwhile are looked for.
  Future<void> foreground() async {
    final app = _app;
    if (app == null) return;
    final auth = await DevicePhotosHost.authorization();
    await app.setDeviceAccess(auth: auth);
    await app.checkDeviceBackup();
  }

  Future<void> reload() async {
    final app = _app;
    if (app == null) return;
    if (_reading) {
      _again = true;
      return;
    }
    _reading = true;
    final read = await app.deviceBackup();
    if (_app == app) {
      if (info != read) {
        info = read;
        notifyListeners();
      }
      if (read.enabled && (read.auth == 'authorized' || read.auth == 'limited')) await _host?.observe();
    }
    _reading = false;
    if (_again) {
      _again = false;
      await reload();
    }
  }

  /// Turning it on asks for Photos access first; without it, it stays off.
  Future<void> setEnabled(bool value) async {
    final app = _app;
    if (app == null) return;
    final auth = await DevicePhotosHost.authorization(ask: value);
    try {
      await app.setDeviceBackup(enabled: value, auth: auth);
    } catch (e) {
      session.showToast("Couldn't change backup: ${SessionModel.describe(e)}");
    }
    await reload();
  }

  Future<void> setAskToCleanUp(bool value) async {
    final app = _app;
    if (app == null) return;
    try {
      await app.setAskToCleanUp(value: value);
    } catch (e) {
      session.showToast("Couldn't save this setting: ${SessionModel.describe(e)}");
    }
    await reload();
  }

  void dismissConflicts() => unawaited(_app?.dismissBackupConflicts());

  /// The status line: what backup is doing when there is something to say.
  String? get detail => switch (info?.status) {
    'needsPermission' => 'Waiting on Photos access',
    'waiting' => info?.waitingReason ?? 'Waiting for its turn',
    'syncing' => 'Backing up now…',
    _ => null,
  };

  String get statusLine => switch (info?.status) {
    'needsPermission' => 'Waiting on Photos access',
    'waiting' => info?.waitingReason ?? 'Waiting for its turn',
    'watching' => 'Watching for new photos',
    'syncing' => 'Backing up now…',
    _ => 'Off',
  };
}
