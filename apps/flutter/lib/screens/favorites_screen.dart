import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../widgets/first_catch_up.dart';
import '../widgets/zoom_row.dart';
import '../widgets/app_header.dart';
import 'photo_list_screen.dart';

/// Favorites on the phone, opened from More: the starred photos in the shared grid, newest
/// first, read again whenever the photos change.
class FavoritesScreen extends StatefulWidget {
  const FavoritesScreen({super.key, required this.model});

  final PhotosModel model;

  @override
  State<FavoritesScreen> createState() => _FavoritesScreenState();
}

class _FavoritesScreenState extends State<FavoritesScreen> {
  List<PhotoInfo> _photos = const [];
  bool _loaded = false;
  int _readVersion = -1;

  PhotosModel get model => widget.model;

  @override
  void initState() {
    super.initState();
    model.addListener(_changed);
    _changed();
  }

  @override
  void dispose() {
    model.removeListener(_changed);
    super.dispose();
  }

  Future<void> _changed() async {
    final app = model.app;
    final version = model.version;
    if (app == null || version == _readVersion) return;
    _readVersion = version;
    final photos = await app.favoritePhotos();
    if (!mounted || version != _readVersion) return;
    setState(() {
      _photos = photos;
      _loaded = true;
    });
  }

  @override
  Widget build(BuildContext context) => FirstCatchUp(session: model.session, title: 'Favorites', child: _list());

  Widget _list() => PhotoListScreen(
    model: model,
    photos: _photos,
    loaded: _loaded,
    empty: 'No favorites yet',
    header: AppHeader(
      title: 'Favorites',
      onBack: AppHeader.popOf(context),
      baseContextActions: zoomActions(model, GridKind.timeline),
    ),
  );
}
