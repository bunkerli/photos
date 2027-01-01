import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../grid/photo_list_grid.dart';
import '../models/selection.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_route.dart';
import '../viewer/photo_viewer.dart';
import '../widgets/app_screen.dart';
import '../theme/app_icons.dart';
import '../widgets/job_refresh.dart';
import '../widgets/message_state.dart';

/// Given photos in the shared grid under [header], with a selection of its own. Opening one
/// pages the viewer over these photos; in an album ([album]) deleting takes them out of it.
class PhotoListScreen extends StatefulWidget {
  const PhotoListScreen({
    super.key,
    required this.model,
    required this.photos,
    required this.loaded,
    required this.empty,
    required this.header,
    this.album,
    this.refreshJob,
  });

  final PhotosModel model;
  final List<PhotoInfo> photos;

  /// False until the photos were first read, so nothing is called empty early.
  final bool loaded;
  final String empty;
  final Widget header;
  final String? album;

  /// The index these photos come from: pulling down on the phone runs it now.
  final BackgroundJob? refreshJob;

  @override
  State<PhotoListScreen> createState() => _PhotoListScreenState();
}

class _PhotoListScreenState extends State<PhotoListScreen> {
  final _selection = SelectionController();

  @override
  void didUpdateWidget(PhotoListScreen old) {
    super.didUpdateWidget(old);
    if (!identical(old.photos, widget.photos)) {
      final keys = {for (final p in widget.photos) p.key};
      _selection.retainWhere(keys.contains);
    }
  }

  @override
  void dispose() {
    _selection.dispose();
    super.dispose();
  }

  void _open(int index) {
    final photos = widget.photos;
    if (index >= photos.length) return;
    widget.model.openPhoto(index, photos[index].key, keys: [for (final p in photos) p.key], album: widget.album);
    Navigator.of(context, rootNavigator: true).push(AppRoute(builder: (_) => PhotoViewer(model: widget.model)));
  }

  @override
  Widget build(BuildContext context) => AppScreen(
    header: widget.header,
    body: widget.photos.isEmpty
        ? (widget.loaded ? MessageState(widget.empty, icon: AppIconType.image) : const SizedBox.shrink())
        : _refreshing(PhotoListGrid(model: widget.model, photos: widget.photos, selection: _selection, onOpen: _open)),
  );

  Widget _refreshing(Widget grid) {
    final job = widget.refreshJob;
    return job == null ? grid : JobRefresh(core: widget.model.session.core, job: job, child: grid);
  }
}
