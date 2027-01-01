import 'search_models.dart';

import 'dart:async';
import 'dart:isolate';

import 'package:flutter/foundation.dart';

import '../models/selection.dart';
import '../widgets/app_dialog.dart';
import '../widgets/sheets.dart';
import '../widgets/upload_wait_dialog.dart';
import '../theme/app_icons.dart';
import '../src/rust/api/bunkerli.dart';
import '../ui/cover_dialog.dart';
import '../ui/welcome.dart';
import 'dev.dart';
import 'dev_face_analyzer.dart';
import 'device_photos.dart';
import 'backup_model.dart';
import 'hidden_lock.dart';
import 'build_flags.dart';
import 'search_model.dart';
import 'album_entries.dart';
import 'session_model.dart';
import 'vault_lifecycle.dart';

enum PhotoSection {
  library_(AppIconType.image, 'Library', 'All photos and videos'),
  favorites(AppIconType.star, 'Favorites', 'Photos and videos you starred'),
  albums(AppIconType.album, 'Albums', 'Photos and videos grouped by album'),
  map(AppIconType.mapPin, 'Map', 'Photos and videos on a map'),
  trips(AppIconType.trip, 'Trips', 'Trips away from home, by date'),
  people(AppIconType.people, 'People', 'Photos grouped by who is in them'),
  duplicates(AppIconType.stack, 'Duplicates', 'Photos stored more than once'),
  deleted(AppIconType.trash, 'Deleted', 'Photos and videos you deleted');

  const PhotoSection(this.icon, this.label, this.hint);

  final AppIconType icon;
  final String label;
  final String hint;

  /// The sections under a library in the sidebar.
  static const nested = [favorites, albums, map, trips, people, duplicates, deleted];

  bool get isTimeline => this == library_ || this == favorites;
  bool get inMirror => this != people && this != duplicates && this != deleted;
  bool get canAdd => this == library_ || this == favorites || this == albums;

  CatchUpScreen get catchUpScreen => switch (this) {
    library_ => CatchUpScreen.library_,
    favorites => CatchUpScreen.favorites,
    albums => CatchUpScreen.albums,
    map => CatchUpScreen.map,
    trips => CatchUpScreen.trips,
    people => CatchUpScreen.people,
    duplicates => CatchUpScreen.duplicates,
    deleted => CatchUpScreen.history,
  };
}

/// The pages outside the library, in the sidebar and under More.
enum PageKind {
  imports(AppIconType.download, 'Imports', 'Photos brought in from other services'),
  sharedLinks(AppIconType.share, 'Shared links', 'Links that open photos without an account'),
  sync(AppIconType.refresh, 'Sync', 'Sync settings and second copies of the vault in storage you own'),
  history(AppIconType.history, 'History', 'Every change made to the vault'),
  settings(AppIconType.settings, 'Settings', 'Settings, password and sign out');

  const PageKind(this.icon, this.title, this.hint);

  final AppIconType icon;
  final String title;
  final String hint;
}

extension LibraryNav on LibraryInfo {
  AppIconType get navIcon => isHidden
      ? AppIconType.lock
      : isSide
      ? AppIconType.archive
      : AppIconType.image;
}

/// The Photos app's state: the open library, what is on screen, the selection and the viewer.
/// Screens read it through a [ListenableBuilder] and call its methods; the core owns every fact
/// about photos, this only remembers which ones the person is looking at.
class PhotosModel extends ChangeNotifier implements VaultHost {
  PhotosModel() {
    vault.host = this;
    vault.addListener(notifyListeners);
    session.deviceSettingsChanged = (_) => notifyListeners();
  }

  final vault = VaultLifecycle();
  SessionModel get session => vault.session;
  PhotosApp? get app => vault.app;
  VaultPhase get phase => vault.phase;

  /// The photos in the current section, and a counter that moves whenever they change.
  int count = 0;
  int version = 0;
  List<LibraryInfo> libraries = const [];
  LibraryInfo? currentLibrary;
  List<AlbumInfo> albums = const [];
  AlbumSortInfo albumSort = const AlbumSortInfo(sort: 'latestPhoto', ascending: false);
  String albumLayout = 'tiles';

  /// What was read of each album (its count, covers and newest photo), with the version and
  /// count it was read at, and the albums as the list shows them: sorted off the UI isolate
  /// whenever the albums, what was read of them or the sort change; null until the first sort.
  final Map<String, AlbumPreviewInfo> _albumPreviews = {};
  final Map<String, (int, int?)> _previewStamps = {};
  final Map<String, Future<void>> _previewLoads = {};
  List<AlbumEntry>? albumEntries;
  int _albumSortRun = 0;
  bool groupByDate = false;
  final Map<GridKind, int> zooms = {};
  WorkProgress? work;
  String? error;

  /// The section a wide window shows (the phone keeps one per tab in its screens).
  PhotoSection section = PhotoSection.library_;

  final selection = SelectionController();

  /// Backing up this device's photo library (Android).
  late final backup = BackupModel(session);
  late final search = SearchModel(session);
  bool get selecting => selection.isActive;

  /// The photo the viewer shows (its key), where it is in the grid, and the keys it pages over
  /// when it was opened from something other than the timeline.
  String? viewing;
  int viewerIndex = 0;
  List<String>? viewerKeys;
  String? viewerAlbum;

  bool _reloading = false;
  bool _reloadAgain = false;
  final List<Completer<void>> _reloadWaiters = [];

  String get scrollKey => '${currentLibrary?.id ?? ''}|$favouritesOnly';

  // Reading

  /// The photos changed: read them again, without the network. Changes that arrive while one is
  /// read are read in one more pass, which a caller arriving during a read waits for, so an edit's
  /// caller sees the edit when this returns.
  Future<void> reloadLocal() async {
    final app = this.app;
    if (app == null) return;
    if (_reloading) {
      _reloadAgain = true;
      final c = Completer<void>();
      _reloadWaiters.add(c);
      return c.future;
    }
    _reloading = true;
    try {
      do {
        _reloadAgain = false;
        try {
          if (await app.reload()) _absorb(app);
        } catch (e) {
          error = SessionModel.describe(e);
        }
        unawaited(vault.updateStatus());
      } while (_reloadAgain);
    } finally {
      _reloading = false;
      for (final c in _reloadWaiters) {
        c.complete();
      }
      _reloadWaiters.clear();
    }
  }

  void _absorb(PhotosApp app) {
    count = app.count();
    albums = app.albums();
    version++;
    unawaited(_sortAlbums());
    selection.retainWhere((k) => app.photoByKey(key: k) != null);
    if (viewing != null && app.photoByKey(key: viewing!) == null) viewing = null;
    notifyListeners();
  }

  // Navigation

  void select(PhotoSection s) {
    section = s;
    selection.clear();
    notifyListeners();
  }

  /// Whether the core's timeline holds only favourites; the timeline screens set it as they show.
  bool favouritesOnly = false;

  Future<void> showFavourites(bool only) async {
    final app = this.app;
    if (app == null || only == favouritesOnly) return;
    favouritesOnly = only;
    await app.setFavouritesOnly(only: only);
    count = app.count();
    version++;
    notifyListeners();
  }

  Future<void> selectLibrary(LibraryInfo library) async {
    final app = this.app;
    if (app == null || library.id == currentLibrary?.id) return;
    if (library.isHidden) {
      final context = session.navigator.currentContext;
      if (context == null || !await HiddenLock.confirm(context, app.core()) || this.app != app) return;
    }
    try {
      currentLibrary = await app.selectLibrary(id: library.id);
      selection.clear();
      viewing = null;
      _absorb(app);
    } catch (e) {
      session.showToast(SessionModel.describe(e));
    }
  }

  /// Hidden is locked again whenever the app is hidden: the main library is shown instead.
  void lockHidden() {
    HiddenLock.lock();
    final main = libraries.where((l) => l.isMain).firstOrNull;
    if (currentLibrary?.isHidden != true || main == null) return;
    session.navigator.currentState?.popUntil((r) => r.isFirst);
    unawaited(selectLibrary(main));
  }

  // Albums

  Future<void> _sortAlbums() async {
    final run = ++_albumSortRun;
    final albums = this.albums, previews = Map.of(_albumPreviews), sort = albumSort;
    final sorted = await Isolate.run(() => sortedAlbumEntries(albums, previews, sort));
    if (run != _albumSortRun) return;
    albumEntries = sorted;
    notifyListeners();
  }

  bool _previewIsFresh(AlbumInfo album) {
    final stamp = _previewStamps[album.name];
    return stamp != null && stamp.$2 != null && stamp.$1 == version && stamp.$2 == album.count;
  }

  /// Reads every album without an up-to-date preview, four at a time, stopping between rounds
  /// once [cancelled] (the album list went off screen). What was read stays.
  Future<void> loadAlbumPreviews(bool Function() cancelled) async {
    final pending = albums.where((a) => !_previewIsFresh(a)).toList();
    var lastTick = DateTime.now();
    for (var round = 0; round < pending.length; round += 4) {
      if (cancelled()) return;
      await Future.wait([for (final a in pending.skip(round).take(4)) _loadAlbumPreview(a)]);
      if (DateTime.now().difference(lastTick) > const Duration(milliseconds: 250)) {
        unawaited(_sortAlbums());
        lastTick = DateTime.now();
      }
    }
    if (pending.isNotEmpty) unawaited(_sortAlbums());
  }

  Future<void> _loadAlbumPreview(AlbumInfo album) {
    final running = _previewLoads[album.name];
    if (running != null) return running;
    final app = this.app;
    if (app == null) return Future.value();
    final stamp = (version, album.count);
    final load = () async {
      try {
        _albumPreviews[album.name] = await app.albumPreview(album: album.name);
        _previewStamps[album.name] = stamp;
      } catch (_) {}
      _previewLoads.remove(album.name);
    }();
    _previewLoads[album.name] = load;
    return load;
  }

  Future<void> setAlbumSort(String sort, bool ascending) async {
    albumSort = AlbumSortInfo(sort: sort, ascending: ascending);
    unawaited(_sortAlbums());
    await runEdit("Couldn't sort", (a) => a.setAlbumSort(sort: sort, ascending: ascending));
  }

  Future<void> setAlbumLayout(String layout) async {
    albumLayout = layout;
    notifyListeners();
    await app?.setAlbumLayout(layout: layout);
  }

  // Grids

  int zoom(GridKind grid) => zooms[grid] ?? 0;

  void setZoom(GridKind grid, int zoom) {
    zooms[grid] = zoom;
    app?.setGridZoom(grid: grid, zoom: zoom);
    notifyListeners();
  }

  /// Columns of a grid with [base] columns at zoom 0.
  int columns(GridKind grid, int base) => app?.zoomColumns(base: base, zoom: zoom(grid)) ?? base;

  Future<void> setGroupByDate(bool grouped) async {
    groupByDate = grouped;
    notifyListeners();
    await app?.setGroupByDate(grouped: grouped);
    await reloadLocal();
  }

  // Selection

  void clearSelection() => selection.clear();

  // Viewer

  void openPhoto(int index, String key, {List<String>? keys, String? album}) {
    viewing = key;
    viewerIndex = index;
    viewerKeys = keys == null ? null : [...keys];
    viewerAlbum = album;
    notifyListeners();
  }

  void closeViewer() {
    viewing = null;
    viewerKeys = null;
    viewerAlbum = null;
    notifyListeners();
  }

  /// The photo at [index] of what the viewer pages over.
  PhotoInfo? viewerPhoto(int index) {
    final app = this.app;
    if (app == null) return null;
    final keys = viewerKeys;
    if (keys == null) return app.photo(index: index);
    return index >= 0 && index < keys.length ? app.photoByKey(key: keys[index]) : null;
  }

  // Edits

  /// Runs an edit; a failure shows as a toast starting with [failure].
  Future<T?> runEdit<T>(String failure, Future<T> Function(PhotosApp app) work) async {
    final app = this.app;
    if (app == null) return null;
    try {
      final r = await work(app);
      await reloadLocal();
      return r;
    } catch (e) {
      session.showToast('$failure: ${SessionModel.describe(e)}');
      return null;
    }
  }

  Future<void> setFavorite(List<String> keys, bool on) =>
      runEdit('Could not change favourites', (a) => a.setFavorite(keys: keys, on_: on));

  /// The device assets [keys] were backed up from, by key; empty unless this device backs up.
  Future<Map<String, String>> _deviceAssets(PhotosApp app, List<String> keys) async {
    if (!BackupModel.supported) return const {};
    final matches = await app.deviceAssetsFor(keys: keys);
    return {for (final m in matches.reversed) m.key: m.assetId};
  }

  /// Every photo of the library on screen selected.
  void selectAll() {
    final app = this.app;
    if (app == null) return;
    selection.selectAll([for (final p in app.window(start: 0, len: count)) p.key]);
  }

  /// Stacks [keys] (and the stacks they are in) under a cover the person picks. True when made.
  Future<bool> stack(List<String> keys) async {
    final app = this.app;
    if (app == null) return false;
    final members = <String, PhotoInfo>{};
    for (final key in keys) {
      for (final p in await app.stackMembers(key: key)) {
        if (p.recordKey != null && !p.isPending) members[p.key] = p;
      }
    }
    final sorted = members.values.toList()..sort((a, b) => (b.capturedMs ?? 0).compareTo(a.capturedMs ?? 0));
    if (sorted.length < 2) {
      session.showToast('Choose at least two photos that have finished uploading.');
      return false;
    }
    final context = session.navigator.currentContext;
    if (context == null) return false;
    final cover = await showCoverDialog(context, app, sorted);
    if (cover == null) return false;
    final all = [for (final p in sorted) p.key];
    final n = await runEdit("Couldn't stack those photos", (a) => a.stackPhotos(keys: all, cover: cover));
    if (n == null) return false;
    if (n == 0) session.showToast("Couldn't stack those photos.");
    return n > 0;
  }

  /// Deletes [keys] from the library (or takes them out of the album [fromAlbum]) once the
  /// person confirms. True when they went. With backup on, the ones backed up from this device
  /// go to its gallery's trash too; the ones not backed up yet keep their originals there.
  Future<bool> deletePhotos(List<String> keys, {String? fromAlbum}) async {
    final app = this.app;
    if (keys.isEmpty || app == null) return false;
    final deviceAssets = fromAlbum == null ? await _deviceAssets(app, keys) : const <String, String>{};
    final pending = {
      for (final k in keys)
        if (app.photoByKey(key: k)?.isPending == true) k,
    };
    final unbacked = pending.where(deviceAssets.containsKey).length;
    final many = keys.length > 1;
    final unbackedNote = unbacked == 0
        ? ''
        : unbacked == 1
        ? 'This photo is not backed up yet. Its original stays on this device. '
        : '$unbacked photos are not backed up yet. Their originals stay on this device. ';
    final context = session.navigator.currentContext;
    if (context == null || !context.mounted) return false;
    final ok = await showConfirmDialog(
      context,
      title: fromAlbum != null
          ? (many ? 'Remove ${keys.length} photos?' : 'Remove this photo?')
          : (many ? 'Delete ${keys.length} photos?' : 'Delete this photo?'),
      message: fromAlbum != null
          ? "They stay in your library; they're only taken out of \"$fromAlbum\"."
          : "${unbackedNote}They're removed from your library and albums, but earlier versions stay in the vault's history."
                "${deviceAssets.length > unbacked ? ' Backed-up photos will also be deleted from this device.' : ''}",
      confirmLabel: fromAlbum != null ? 'Remove' : 'Delete',
      destructive: true,
    );
    if (!ok) return false;
    if (fromAlbum != null) {
      return await runEdit("Couldn't remove", (a) async {
            await a.removeFromAlbum(album: fromAlbum, keys: keys);
            return true;
          }) ??
          false;
    }
    final deleted =
        await runEdit("Couldn't delete", (a) async {
          await a.deletePhotos(keys: keys);
          return true;
        }) ??
        false;
    if (!deleted) return false;
    final onDevice = {
      for (final k in keys)
        if (!pending.contains(k) && deviceAssets[k] != null) deviceAssets[k]!,
    }.toList();
    if (!await DevicePhotosHost.trash(onDevice)) {
      session.showToast('Deleted from your library. The photos remain on this device.');
    }
    return true;
  }

  /// The viewer's photo [key] was deleted or removed: drop it from what the viewer pages over.
  /// The index the viewer should show next, or null when nothing is left.
  int? afterRemoved(String key, int index) {
    viewerKeys?.remove(key);
    final remaining = viewerKeys?.length ?? count - 1;
    if (remaining <= 0) return null;
    final next = index < remaining ? index : remaining - 1;
    viewing = viewerPhoto(next)?.key;
    viewerIndex = next;
    return next;
  }

  Future<void> rotate(List<String> keys, {int turns = 1}) =>
      runEdit('Could not rotate', (a) => a.rotate(keys: keys, turns: turns));

  /// Waits for [keys] to reach the server, showing how many are left; null when cancelled.
  Future<UploadsLeft?> waitForUploads(List<String> keys) async {
    final app = this.app;
    if (app == null) return null;
    final first = UploadsLeft(app, keys);
    if (first.uploading == 0) return first;
    final context = session.navigator.currentContext;
    if (context == null) return null;
    return showAppDialog<UploadsLeft>(
      context,
      barrierDismissible: false,
      builder: (_) => UploadWaitDialog(app: app, keys: keys, changes: this, total: first.uploading),
    );
  }

  /// The libraries photos in the current one can be moved to.
  List<LibraryInfo> get moveTargets {
    final wantsHidden = session.deviceSettings?.showHiddenLibrary ?? true;
    return libraries
        .where((l) => l.id != currentLibrary?.id && (l.isMain || l.name == 'Archived' || (l.isHidden && wantsHidden)))
        .toList();
  }

  /// Moves [keys] to [target] once they have reached the server. How many moved.
  Future<int> move(List<String> keys, LibraryInfo target) async {
    final left = await waitForUploads(keys);
    if (left == null) return 0;
    final many = keys.length > 1;
    final app = this.app;
    final deviceAssets = !target.isMain && app != null ? await _deviceAssets(app, keys) : const <String, String>{};
    final moved = await runEdit("Couldn't move", (a) => a.moveToLibrary(keys: keys, target: target.id));
    if (moved == null) return 0;
    final skipped = keys.length - moved.length;
    final why = left.failed > 0 ? '${left.failed} failed to upload' : "$skipped couldn't be moved";
    session.showToast(
      moved.isEmpty
          ? "Couldn't move ${many ? 'those photos' : 'this photo'}${left.failed > 0 ? ': ${many ? 'they' : 'it'} failed to upload' : ''}."
          : 'Moved ${moved.length == 1 ? '1 photo' : '${moved.length} photos'} to ${target.navLabel}${skipped > 0 ? ' ($why)' : ''}',
    );
    final onDevice = {
      for (final k in moved)
        if (deviceAssets[k] != null) deviceAssets[k]!,
    }.toList();
    if (onDevice.isNotEmpty) await _offerDeviceDelete(onDevice, target);
    return moved.length;
  }

  /// After moving photos into Archive or Hidden: offers to delete the ones backed up from this
  /// device from its gallery.
  Future<void> _offerDeviceDelete(List<String> onDevice, LibraryInfo target) async {
    final context = session.navigator.currentContext;
    if (context == null) return;
    final many = onDevice.length > 1;
    final ok = await showConfirmDialog(
      context,
      title: many ? 'Delete ${onDevice.length} photos from this device?' : 'Delete from this device?',
      message:
          "${many ? 'These photos are' : 'This photo is'} still in this device's gallery. ${many ? 'They stay' : 'It stays'} in ${target.navLabel}.",
      confirmLabel: 'Delete',
      destructive: true,
      cancelLabel: 'Keep',
    );
    if (!ok) return;
    if (!await DevicePhotosHost.trash(onDevice)) session.showToast("Couldn't delete from this device.");
  }

  /// The choices of "Add to album": a new album, then every album.
  List<SheetAction> get addToAlbumActions => [
    const SheetAction(key: 'new', label: 'New album', icon: AppIconType.plus),
    for (final a in albums) SheetAction(key: 'album:${a.name}', label: a.name, icon: AppIconType.album),
  ];

  /// Puts [keys] in the album [choice] names (from [addToAlbumActions]), or in one the person
  /// picks when there is no choice yet.
  Future<bool> addToAlbum(List<String> keys, {String? choice}) async {
    final context = session.navigator.currentContext;
    final app = this.app;
    if (context == null || app == null) return false;
    final picked = choice ?? await showActionDialog(context, addToAlbumActions);
    if (picked == null) return false;
    final String name;
    if (picked == 'new') {
      final ctx = session.navigator.currentContext;
      if (ctx == null) return false;
      final typed = await showTextPromptDialog(ctx, title: 'New album', confirmLabel: 'Create');
      if (typed == null) return false;
      if (typed.contains('/')) {
        session.showToast('An album name can\'t contain "/".');
        return false;
      }
      name = typed;
      if (!app.albumExists(name: name) &&
          await runEdit("Couldn't make the album", (a) async {
                await a.createAlbum(name: typed);
                return true;
              }) ==
              null) {
        return false;
      }
    } else {
      name = picked.substring('album:'.length);
    }
    final left = await waitForUploads(keys);
    if (left == null) return false;
    final added = await runEdit("Couldn't add", (a) => a.addToAlbum(album: name, keys: keys));
    if (added == null) return false;
    final skipped = keys.length - added;
    final why = left.failed > 0 ? 'failed to upload' : 'not added';
    session.showToast(
      added == 0
          ? 'Nothing was added${left.failed > 0 ? ': those photos failed to upload' : ''}.'
          : 'Added $added to "$name"${skipped > 0 ? ' ($skipped $why)' : ''}',
    );
    return true;
  }

  // VaultHost

  @override
  Future<void> vaultOpened(PhotosApp app) async {
    section = PhotoSection.library_;
    for (final g in GridKind.values) {
      zooms[g] = app.gridZoom(grid: g);
    }
    libraries = app.libraries();
    currentLibrary = app.currentLibrary();
    albumSort = app.albumSort();
    albumLayout = app.albumLayout();
    groupByDate = app.groupByDate();
    app.watch(listenerChanged: () => reloadLocal());
    try {
      await app.reload();
    } catch (_) {}
    _absorb(app);
    if (session.isMirror) return;
    if (BackupModel.supported) unawaited(backup.start(app));
    if (BuildFlags.semanticSearch) {
      search.watch(app);
      if (DevArgs.all.contains('--photo-search')) unawaited(search.setEnabled(true));
    }
    final fakeFaces = DevArgs.all.contains('--fake-faces');
    unawaited(() async {
      if (BuildFlags.semanticSearch) await setUpSearchModels(app);
      await app.startJobs(
        analyzerModel: () => fakeFaces ? DevFaceAnalyzer.model : null,
        analyzerAnalyze: (path, bytes, maxSide) => fakeFaces ? DevFaceAnalyzer.analyze(path, bytes, maxSide) : null,
      );
    }());
  }

  @override
  void vaultClosing() {
    backup.stop();
    search.stop();
    favouritesOnly = false;
    count = 0;
    viewing = null;
    selection.clear();
    libraries = const [];
    currentLibrary = null;
    _albumPreviews.clear();
    _previewStamps.clear();
    albumEntries = null;
  }

  @override
  Future<void> vaultRefreshed(PhotosApp app, bool changed, Object? failure) async {
    if (failure != null) {
      error = SessionModel.describe(failure);
      try {
        changed = await app.reload();
      } catch (_) {}
    }
    libraries = app.libraries();
    albumSort = app.albumSort();
    if (changed || version == 0) {
      _absorb(app);
    } else {
      notifyListeners();
    }
  }

  @override
  Future<void> vaultSignedIn() async => unawaited(showWelcomeIfNew());

  @override
  bool readWork(PhotosApp app) {
    work = app.workProgress();
    return work != null;
  }
}
