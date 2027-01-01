import 'dart:async';

import 'package:flutter/widgets.dart';

import '../src/rust/api/bunkerli.dart';

/// A short message shown over the screen, with an optional action.
class Toast {
  const Toast(this.text, {this.actionLabel, this.action});

  final String text;
  final String? actionLabel;
  final VoidCallback? action;
}

/// What every screen reads of the signed-in session: the core, who is signed in, toasts, sync
/// status and this device's settings. The Photos model holds one and adds its domain beside it.
class SessionModel extends ChangeNotifier {
  VaultCore? _core;
  VaultCore? get core => _core;
  String username = '';
  String vaultId = '';
  String serverName = '';

  /// Where model-made dialogs (the recovery phrase offer) are shown.
  final navigator = GlobalKey<NavigatorState>();

  Toast? toast;
  Timer? _toastTimer;
  int pending = 0;
  int failed = 0;

  /// The server answered the last time it was asked.
  bool online = true;

  /// Uploads may go now (not held for Wi-Fi).
  bool uploadsAllowed = true;

  /// The server refused an upload because the account's storage is full; uploads wait.
  bool storageFull = false;

  /// Whether changes have been on their way for a moment, for the sidebar's ring.
  bool syncActive = false;

  /// This device is fetching the vault for the first time ever.
  bool firstCatchUp = false;
  DeviceSettingsInfo? deviceSettings;

  /// This is a window onto a mirror: read-only, nothing from the server.
  bool isMirror = false;
  bool get prefetchAllowed => !isMirror;

  /// `bucket/folder on host` of the mirror this window shows.
  String mirrorLabel = '';
  MirrorBrowseInfo? mirrorInfo;

  /// The app's own handling of signing out and of changed device settings.
  VoidCallback signOutAction = () {};
  void Function(DeviceSettingsInfo) deviceSettingsChanged = (_) {};

  /// The app opened a vault: remembers who is signed in and reads this device's settings.
  void adopt(VaultCore core) {
    final c = core.credentials();
    _core = core;
    isMirror = core.isMirror();
    username = c.username;
    vaultId = c.vaultId;
    final uri = Uri.tryParse(c.serverUrl);
    serverName = uri == null || uri.host.isEmpty ? c.serverUrl : (uri.hasPort ? '${uri.host}:${uri.port}' : uri.host);
    deviceSettings = core.deviceSettings();
    notifyListeners();
  }

  /// The vault closed (signed out, or switching user).
  void close() {
    unawaited(_core?.closeMirror());
    _core = null;
    isMirror = false;
    mirrorInfo = null;
    vaultId = '';
    pending = 0;
    failed = 0;
    storageFull = false;
    syncActive = false;
    firstCatchUp = false;
    notifyListeners();
  }

  void signOut() => signOutAction();

  /// The lifecycle wrote new sync status into the fields above.
  void statusChanged() => notifyListeners();

  void showToast(String text, {String? actionLabel, VoidCallback? action}) {
    final t = Toast(text, actionLabel: actionLabel, action: action);
    toast = t;
    _toastTimer?.cancel();
    _toastTimer = Timer(Duration(seconds: action == null ? 4 : 8), () {
      if (identical(toast, t)) {
        toast = null;
        notifyListeners();
      }
    });
    notifyListeners();
  }

  void dismissToast() {
    _toastTimer?.cancel();
    toast = null;
    notifyListeners();
  }

  /// Changes a setting of this device; the app then shows what depends on it.
  Future<void> updateDeviceSettings(DeviceSettingsInfo next) async {
    final core = _core;
    if (core == null) return;
    deviceSettings = next;
    notifyListeners();
    deviceSettingsChanged(next);
    await core.setDeviceSettings(info: next);
  }

  /// Reads this device's settings again, which another app may have changed.
  Future<void> reloadDeviceSettings() async {
    final core = _core;
    if (core == null) return;
    final changed = await core.reloadDeviceSettings();
    if (!changed || !identical(_core, core)) return;
    final next = core.deviceSettings();
    deviceSettings = next;
    deviceSettingsChanged(next);
    notifyListeners();
  }

  /// What a mirror's store answered, in words.
  static String describeStore(Object error) {
    final text = describe(error);
    if (text.contains('403') || text.contains('SignatureDoesNotMatch')) return 'The store refused the keys.';
    if (text.contains('404') || text.contains('NoSuchBucket')) return 'No such bucket.';
    if (text.startsWith('network error')) return "Couldn't reach the store.";
    if (text.contains('too_many_mirrors')) return 'That is as many mirrors as an account can have.';
    return text.length > 160 ? '${text.substring(0, 160)}…' : text;
  }

  /// What the sign-in screen says of a failed sign-in or registration.
  static String describeSignIn(Object error) {
    final text = describe(error);
    final lower = text.toLowerCase();
    if (lower.contains('wrong username or recovery phrase')) return 'Wrong username or recovery phrase.';
    if (lower.contains('invalid_credentials') || lower.contains('wrong username or password')) {
      return 'Wrong username or password.';
    }
    if (lower.contains('login_locked') || lower.contains('too many')) {
      return 'Too many failed attempts. Try again in a few minutes.';
    }
    if (lower.contains('username_taken') || lower.contains('already taken')) return 'That username is already taken.';
    if (lower.contains('invalid_username')) return 'Usernames are 3-64 characters: letters, digits and . _ @ + -';
    if (lower.contains('invalid_invite_code') || lower.contains('invite code')) return "That invite code isn't valid.";
    if (lower.contains('registration_closed')) return 'This server is not accepting new accounts.';
    return 'Could not connect: $text';
  }

  static String describe(Object error) => switch (error) {
    ApiError_Failed(:final message) => message,
    ApiError_Cancelled() => 'Cancelled',
    _ => '$error',
  };
}
