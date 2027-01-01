import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_icons.dart';
import '../theme/app_platform.dart';
import '../widgets/anchored_menu.dart';
import '../widgets/app_header.dart';
import '../widgets/mac_icon_button.dart';
import '../widgets/sheets.dart';
import 'photo_list_screen.dart';

const _sortChoices = [
  ('taken', false, 'Newest first'),
  ('taken', true, 'Oldest first'),
  ('name', true, 'Name, A to Z'),
  ('name', false, 'Name, Z to A'),
];

/// One album: its photos in the order it asks for, under a header with its name and count.
class AlbumScreen extends StatefulWidget {
  const AlbumScreen({super.key, required this.model, required this.album});

  final PhotosModel model;
  final String album;

  @override
  State<AlbumScreen> createState() => _AlbumScreenState();
}

class _AlbumScreenState extends State<AlbumScreen> {
  List<PhotoInfo> _photos = const [];
  bool _loaded = false;
  int _readVersion = -1;
  AlbumOrderInfo _order = const AlbumOrderInfo(by: 'taken', ascending: false);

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

  void _changed() {
    if (model.version != _readVersion) _load();
  }

  Future<void> _load() async {
    final app = model.app;
    if (app == null) return;
    final version = _readVersion = model.version;
    try {
      final photos = await app.albumPhotos(album: widget.album);
      if (!mounted || version != _readVersion) return;
      setState(() {
        _photos = photos;
        _loaded = true;
        _order = app.albumPhotoOrder(album: widget.album);
      });
    } catch (_) {}
  }

  Future<void> _setOrder(String by, bool ascending) async {
    setState(() => _order = AlbumOrderInfo(by: by, ascending: ascending));
    await model.runEdit(
      "Couldn't sort",
      (a) => a.setAlbumPhotoOrder(album: widget.album, by: by, ascending: ascending),
    );
    _readVersion = -1;
    await _load();
  }

  Future<void> _deleteAlbum() async {
    final ok = await showConfirmDialog(
      context,
      title: 'Delete "${widget.album}"?',
      message: 'The photos stay in your library; only the album is removed.',
      confirmLabel: 'Delete',
      destructive: true,
    );
    if (!ok) return;
    await model.runEdit("Couldn't delete", (a) => a.deleteAlbum(name: widget.album));
    if (mounted) Navigator.of(context).maybePop();
  }

  List<SheetAction> _sortActions() => [
    for (final (by, ascending, label) in _sortChoices)
      SheetAction(
        key: '$by:$ascending',
        label: label,
        icon: ascending ? AppIconType.arrowUp : AppIconType.arrowDown,
        selected: _order.by == by && _order.ascending == ascending,
      ),
  ];

  void _chosen(String key) {
    if (key == 'delete') {
      _deleteAlbum();
      return;
    }
    final parts = key.split(':');
    _setOrder(parts[0], parts[1] == 'true');
  }

  List<Widget> _actions() {
    final sortable = _photos.length >= 2;
    if (AppPlatform.isDesktop) {
      return [
        if (sortable)
          ActionMenuButton(
            semanticLabel: 'Sort photos',
            actions: _sortActions,
            onSelected: _chosen,
            builder: (context, open) => HeaderIconAction(icon: AppIconType.sort, label: 'Sort photos', onTap: open),
          ),
        HeaderIconAction(icon: AppIconType.trash, label: 'Delete album', color: AppColors.alert, onTap: _deleteAlbum),
      ];
    }
    return [
      ActionMenuButton(
        semanticLabel: 'More',
        actions: () => [
          if (sortable) ..._sortActions(),
          SheetAction(
            key: 'delete',
            label: 'Delete album',
            icon: AppIconType.trash,
            destructive: true,
            separatorBefore: sortable,
          ),
        ],
        onSelected: _chosen,
        builder: (context, open) => HeaderIconAction(icon: AppIconType.more, label: 'More', onTap: open),
      ),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final n = _photos.length;
    return PhotoListScreen(
      model: model,
      photos: _photos,
      loaded: _loaded,
      album: widget.album,
      empty: 'This album is empty',
      header: AppHeader(
        title: widget.album,
        secondaryText: '$n photo${n == 1 ? '' : 's'}',
        onBack: AppHeader.popOf(context),
        baseContextActions: _actions(),
      ),
    );
  }
}
