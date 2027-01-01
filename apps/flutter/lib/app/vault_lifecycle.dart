import 'dart:async';

import 'package:flutter/foundation.dart';

import '../src/rust/api/bunkerli.dart';
import 'session_model.dart';
import '../ui/recovery_phrase.dart';
import 'session_dialogs.dart';
import 'session_store.dart';
import 'storage.dart';

enum VaultPhase { signedOut, signingIn, opening, ready }

/// The app's own part of opening and closing a vault, called by [VaultLifecycle].
abstract interface class VaultHost {
  /// The vault is open and adopted: set up the app's state and start its jobs.
  Future<void> vaultOpened(PhotosApp app);

  /// The vault is about to close (sign out, switching user): drop the app's state of it.
  void vaultClosing();

  /// A refresh from the server finished: whether anything changed, or the error.
  Future<void> vaultRefreshed(PhotosApp app, bool changed, Object? error);

  /// A first sign-in on this device (not a restore) finished.
  Future<void> vaultSignedIn();

  /// Whether the app has work of its own in progress, for the sync ring.
  bool readWork(PhotosApp app);
}

/// Opening, closing and following a vault: signing in, the remembered accounts, the importers'
/// secrets, sync status and the periodic refresh. The Photos model holds one and adds its domain
/// through [VaultHost].
class VaultLifecycle extends ChangeNotifier {
  VaultLifecycle({this.secretsAccount = 'immich.secrets'}) {
    session.signOutAction = signOut;
  }

  final String secretsAccount;
  final session = SessionModel();
  VaultHost? host;

  VaultPhase phase = VaultPhase.signedOut;
  String? error;
  PhotosApp? app;
  List<AccountMeta> accounts = SessionStore.accounts();
  Future<void>? _restoring;
  Future<void>? _leftovers;

  /// A mirror opened with its recovery phrase is still being read.
  bool readingMirror = false;
  Timer? _statusTimer;
  int _ticks = 0;
  bool _statusRunning = false;
  bool _statusAgain = false;
  DateTime? _syncSince;

  bool get signingIn => phase == VaultPhase.signingIn;
  bool get hasAccounts => accounts.isNotEmpty;

  void clearError() {
    if (error == null) return;
    error = null;
    notifyListeners();
  }

  void _set(VaultPhase p, {String? error}) {
    phase = p;
    this.error = error;
    notifyListeners();
  }

  /// Signs in, or makes the account first when [create] is set.
  Future<void> signIn({
    required String server,
    required String username,
    required String password,
    bool create = false,
    String? inviteCode,
  }) async {
    _set(VaultPhase.signingIn);
    final dir = AppStorage.directory;
    await _open(
      create
          ? PhotosApp.register(
              serverUrl: server,
              username: username,
              password: password,
              inviteCode: inviteCode,
              dataDir: dir,
            )
          : PhotosApp.signIn(serverUrl: server, username: username, password: password, dataDir: dir),
    );
    if (phase != VaultPhase.ready) return;
    if (create) await session.offerRecoveryPhrase(password);
    await host?.vaultSignedIn();
  }

  /// Gets back into an account with its recovery phrase, setting a new password.
  Future<void> recover({
    required String server,
    required String username,
    required String phrase,
    required String newPassword,
  }) async {
    _set(VaultPhase.signingIn);
    await _open(
      PhotosApp.recover(
        serverUrl: server,
        username: username,
        phrase: phrase,
        newPassword: newPassword,
        dataDir: AppStorage.directory,
      ),
    );
    if (phase != VaultPhase.ready) return;
    session.showToast('Password changed. Your recovery phrase still works.');
    await host?.vaultSignedIn();
  }

  /// Opens a mirror read-only with its storage details and the recovery phrase, without an account
  /// or the server. Nothing is remembered; closing it deletes what it kept.
  Future<void> openMirror(MirrorDestinationInfo destination, String phrase) async {
    _set(VaultPhase.signingIn);
    PhotosApp? opened;
    try {
      await _deleteLeftovers();
      final app = await PhotosApp.openMirrorWithPhrase(
        destination: destination,
        phrase: phrase,
        dataDir: AppStorage.directory,
      );
      final core = app.core();
      final info = await core.mirrorBrowseInfo();
      opened = app;
      readingMirror = true;
      await adoptMirror(app);
      session.mirrorInfo = info;
      notifyListeners();
      await core.showNewestMirror();
      if (!identical(this.app, app)) return;
      readingMirror = false;
      await refresh();
    } catch (e) {
      if (opened != null) {
        if (!identical(app, opened)) return;
        unawaited(closeMirror());
      }
      _set(VaultPhase.signedOut, error: SessionModel.describeStore(e));
    }
  }

  /// Closes a mirror opened with its recovery phrase and deletes what it kept on this device.
  Future<void> closeMirror() async {
    final core = session.core;
    close();
    try {
      await core?.deleteSignedOut();
    } catch (e) {
      debugPrint('deleting the closed mirror: $e');
    }
  }

  /// Deletes what is left of accounts signed out and mirrors opened earlier, once per launch.
  Future<void> _deleteLeftovers() => _leftovers ??= () async {
    await deleteOpenedMirrors(dataDir: AppStorage.directory, kind: AppKind.photos);
    await deleteSignedOutLeftovers(dataDir: AppStorage.directory);
  }();

  /// Opens the account this device stayed signed in to, if there is one. A second call while it
  /// opens waits for the same opening.
  Future<void> restore() {
    unawaited(_deleteLeftovers());
    return _restoring ??= () async {
      try {
        if (phase != VaultPhase.signedOut) return;
        final credentials = await SessionStore.load();
        if (credentials == null) return;
        _set(VaultPhase.opening);
        await _open(PhotosApp.resume(credentials: credentials, dataDir: AppStorage.directory));
      } finally {
        _restoring = null;
      }
    }();
  }

  /// "Add user": closes this account, keeps it remembered, and shows sign-in.
  void addAccount() => close();

  /// Closes this account, keeps it remembered, and opens another remembered one.
  Future<void> switchAccount(String id) async {
    if (id == session.vaultId) return;
    final credentials = await SessionStore.load(id);
    if (credentials == null) return;
    close();
    _set(VaultPhase.opening);
    await _open(PhotosApp.resume(credentials: credentials, dataDir: AppStorage.directory));
  }

  /// Forgets the account, closes the vault and deletes its data on this device.
  Future<void> signOut() async {
    if (session.isMirror) return closeMirror();
    final id = session.vaultId;
    final core = session.core;
    close();
    await SessionStore.remove(id);
    accounts = SessionStore.accounts();
    notifyListeners();
    try {
      await core?.deleteSignedOut();
    } catch (e) {
      debugPrint('deleting the signed-out vault: $e');
      session.showToast(
        'Signed out. Some of its data could not be deleted yet; that is tried again when the app next opens.',
      );
    }
  }

  Future<void> _open(Future<PhotosApp> making) async {
    try {
      final app = await making;
      final core = app.core();
      await SessionStore.save(core.credentials());
      accounts = SessionStore.accounts();
      this.app = app;
      session.adopt(core);
      unawaited(
        app.setSecretVault(
          vaultRead: () => AppStorage.readSecret(secretsAccount),
          vaultWrite: (v) => AppStorage.writeSecret(secretsAccount, v),
        ),
      );
      await host?.vaultOpened(app);
      _set(VaultPhase.ready);
      _startRefreshing();
    } catch (e) {
      _set(VaultPhase.signedOut, error: SessionModel.describeSignIn(e));
    }
  }

  /// Takes over an app opened onto a mirror: nothing is remembered and nothing is refreshed; its
  /// reads pause for the user after every so many requests.
  Future<void> adoptMirror(PhotosApp app) async {
    final core = app.core();
    core.watchMirrorReads(listenerPaused: (requests) => session.askToKeepReading(core, requests));
    this.app = app;
    session.adopt(core);
    await host?.vaultOpened(app);
    _set(VaultPhase.ready);
  }

  /// Closes the vault (signed out, switching or adding a user); it stays remembered.
  void close() {
    _statusTimer?.cancel();
    _statusTimer = null;
    _syncSince = null;
    readingMirror = false;
    host?.vaultClosing();
    app = null;
    session.close();
    _set(VaultPhase.signedOut);
  }

  /// Reads the sync status into the session; calls that come while a read runs make one more.
  Future<void> updateStatus() async {
    final app = this.app;
    final core = session.core;
    if (app == null || core == null) return;
    if (_statusRunning) {
      _statusAgain = true;
      return;
    }
    _statusRunning = true;
    try {
      do {
        _statusAgain = false;
        final status = core.syncStatus();
        final notice = await core.takeMergeNotice();
        if (!identical(this.app, app)) return;
        _show(status, notice, app);
      } while (_statusAgain);
    } finally {
      _statusRunning = false;
    }
  }

  void _show(SyncStatus status, String? notice, PhotosApp app) {
    final s = session;
    s.pending = status.pending;
    s.failed = status.failed;
    s.online = status.online;
    s.uploadsAllowed = status.uploadsAllowed;
    s.storageFull = status.storageFull;
    s.firstCatchUp = status.firstCatchUp;
    final working = host?.readWork(app) ?? false;
    if (status.pending > 0 || working) {
      _syncSince ??= DateTime.now();
      s.syncActive = DateTime.now().difference(_syncSince!) >= const Duration(seconds: 2);
    } else {
      _syncSince = null;
      s.syncActive = false;
    }
    s.statusChanged();
    if (notice != null) s.showToast(notice);
  }

  /// Asks the server for changes, then reads status.
  Future<void> refresh() async {
    final app = this.app;
    if (app == null) return;
    bool changed = false;
    Object? failure;
    try {
      changed = await app.refresh();
    } catch (e) {
      failure = e;
    }
    if (!identical(this.app, app)) return;
    await host?.vaultRefreshed(app, changed, failure);
    await updateStatus();
  }

  /// Refreshes at once, then reads status every 2 s and refreshes every 10 s.
  void _startRefreshing() {
    _statusTimer?.cancel();
    _ticks = 0;
    unawaited(updateStatus());
    unawaited(refresh());
    _statusTimer = Timer.periodic(const Duration(seconds: 2), (_) {
      _ticks++;
      if (_ticks % 5 == 0) {
        unawaited(refresh());
      } else {
        unawaited(updateStatus());
      }
    });
  }
}
