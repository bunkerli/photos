import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../app/session_model.dart';
import '../grid/photo_list_grid.dart';
import '../models/selection.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_icons.dart';
import '../widgets/job_refresh.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/message_state.dart';
import '../widgets/sheets.dart';

/// The Deleted section: the current library's deleted photos, newest deletion first, read from
/// the deletions index. Tapping selects; selected photos are restored or deleted for good, each as
/// one change.
class DeletedScreen extends StatefulWidget {
  const DeletedScreen({super.key, required this.model});

  final PhotosModel model;

  @override
  State<DeletedScreen> createState() => _DeletedScreenState();
}

class _DeletedScreenState extends State<DeletedScreen> {
  final _selection = SelectionController();
  DeletedPhotosHandle? _handle;
  List<PhotoInfo> _photos = const [];
  bool _loaded = false;
  String? _failed;
  bool _canPurge = false;
  bool _busy = false;
  int _generation = 0;
  bool _disposed = false;
  JobWatch? _watch;

  PhotosModel get model => widget.model;

  @override
  void initState() {
    super.initState();
    _open();
    _catchUp();
    _watch = model.session.core?.watchJob(
      job: BackgroundJob.deletedFiles,
      listenerProgressed: (_, _) {},
      listenerEnded: () {
        if (!_disposed) _open();
      },
    );
  }

  @override
  void dispose() {
    _disposed = true;
    _watch?.close();
    _generation++;
    _selection.dispose();
    super.dispose();
  }

  Future<void> _open() async {
    final app = model.app;
    if (app == null) return;
    final generation = ++_generation;
    bool live() => !_disposed && generation == _generation;
    try {
      final handle = await app.openDeletedPhotos();
      if (!live()) return;
      _handle = handle;
      await _read(handle);
      if (!live()) return;
      setState(() => _loaded = true);
      final canPurge = await handle.canPurge();
      if (!live()) return;
      setState(() => _canPurge = canPurge);
      while (live() && !await handle.exhausted()) {
        await handle.loadMore();
        if (!live()) return;
        await _read(handle);
      }
    } catch (e) {
      if (live()) setState(() => _failed = _describe(e));
    }
  }

  Future<void> _catchUp() async {
    final app = model.app;
    if (app == null) return;
    final moved = await app.deletedPhotosCatchUp();
    if (moved && !_disposed) await _open();
  }

  Future<void> _read(DeletedPhotosHandle handle) async {
    final read = await handle.photos();
    if (_disposed) return;
    setState(() => _photos = read);
    _selection.retainOnly({for (final p in read) p.key});
  }

  String _describe(Object error) {
    final text = SessionModel.describe(error);
    return text.toLowerCase().contains('network')
        ? "You're offline. Deleted photos are read from the vault's index on the server."
        : "Couldn't read deleted photos: $text";
  }

  List<String> get _selectedKeys => [
    for (final p in _photos)
      if (_selection.selected.contains(p.key)) p.key,
  ];

  Future<void> _restore(List<String> keys) async {
    final handle = _handle;
    if (handle == null || keys.isEmpty || _busy) return;
    setState(() => _busy = true);
    try {
      final n = (await handle.restore(keys: keys)).toInt();
      _selection.clear();
      await _read(handle);
      model.session.showToast(n == 1 ? 'Restored 1 photo' : 'Restored $n photos');
    } catch (e) {
      model.session.showToast("Couldn't restore: ${SessionModel.describe(e)}");
    } finally {
      if (!_disposed) setState(() => _busy = false);
    }
  }

  Future<void> _purge(List<String> keys) async {
    final handle = _handle;
    if (handle == null || keys.isEmpty || _busy) return;
    final ok = await showConfirmDialog(
      context,
      title: keys.length == 1 ? 'Delete 1 photo permanently?' : 'Delete ${keys.length} photos permanently?',
      message: "Every version is removed from the server. This can't be undone.",
      confirmLabel: 'Delete permanently',
      destructive: true,
    );
    if (!ok || _disposed) return;
    setState(() => _busy = true);
    try {
      await handle.purge(keys: keys);
      _selection.clear();
      await _read(handle);
    } catch (e) {
      model.session.showToast("Couldn't delete: ${SessionModel.describe(e)}");
    } finally {
      if (!_disposed) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _selection,
    builder: (context, _) {
      final keys = _selectedKeys;
      final n = keys.length;
      final all = _photos.length;
      return AppScreen(
        header: AppHeader(
          title: PhotoSection.deleted.label,
          secondaryText: _loaded && all > 0 ? '$all photo${all == 1 ? '' : 's'}' : null,
          onBack: Navigator.of(context).canPop() ? AppHeader.popOf(context) : null,
          selectionContext: n == 0
              ? null
              : SelectionContext(
                  onCancel: _selection.clear,
                  count: n,
                  noun: 'photo',
                  allSelected: n >= all,
                  onSelectAll: () =>
                      n >= all ? _selection.clear() : _selection.selectAll([for (final p in _photos) p.key]),
                  contextActions: [
                    const SheetAction(key: 'restore', label: 'Restore', icon: AppIconType.refresh),
                    if (_canPurge)
                      const SheetAction(
                        key: 'purge',
                        label: 'Delete permanently',
                        icon: AppIconType.trash,
                        destructive: true,
                      ),
                  ],
                  onAction: (action) {
                    if (action == 'restore') _restore(keys);
                    if (action == 'purge') _purge(keys);
                  },
                ),
        ),
        body: _failed != null
            ? MessageState(_failed!)
            : _photos.isEmpty
            ? (_loaded ? const MessageState('No deleted photos', icon: AppIconType.trash) : const SizedBox.shrink())
            : JobRefresh(
                core: model.session.core,
                job: BackgroundJob.deletedFiles,
                child: PhotoListGrid(
                  model: model,
                  photos: _photos,
                  selection: _selection,
                  onOpen: (i) {
                    if (i < _photos.length) _selection.toggle(_photos[i].key);
                  },
                ),
              ),
      );
    },
  );
}
