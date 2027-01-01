import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../app/share.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_platform.dart';
import '../theme/app_text.dart';
import '../ui/formats.dart';
import '../widgets/anchored_menu.dart';
import '../widgets/app_header.dart';
import '../widgets/sheets.dart';
import '../widgets/mac_icon_button.dart';
import 'details_card.dart';
import 'photo_ticker.dart';
import 'video_page.dart';
import 'viewer_page.dart';

/// The viewer: the photos the grid it was opened from shows, a page each, swiped (or stepped
/// with the arrow keys) one to the next. Its header has the date taken and the photo's actions.
class PhotoViewer extends StatefulWidget {
  const PhotoViewer({super.key, required this.model});

  final PhotosModel model;

  @override
  State<PhotoViewer> createState() => _PhotoViewerState();
}

class _PhotoViewerState extends State<PhotoViewer> {
  late int _index = widget.model.viewerIndex;
  late final _pages = PageController(initialPage: _index);
  bool _zoomed = false;
  bool _chrome = true;
  bool _showDetails = false;
  PhotoDetails? _details;
  String? _detailsFor;

  PhotosModel get model => widget.model;

  int get _count => model.viewerKeys?.length ?? model.count;

  @override
  void initState() {
    super.initState();
    _loadShown();
  }

  void _loadShown() {
    final key = model.viewerPhoto(_index)?.key;
    if (key != null) _loadDetails(key);
  }

  @override
  void dispose() {
    _pages.dispose();
    model.closeViewer();
    super.dispose();
  }

  void _step(int by) {
    final next = _index + by;
    if (next < 0 || next >= _count) return;
    _pages.jumpToPage(next);
  }

  /// Reads the shown photo's details (its place for the title, the rest for the card); an answer
  /// for a photo no longer shown is dropped.
  Future<void> _loadDetails(String key) async {
    if (_detailsFor == key) return;
    _detailsFor = key;
    _details = null;
    try {
      final d = await model.app?.details(key: key);
      if (mounted && _detailsFor == key) setState(() => _details = d);
    } catch (_) {}
  }

  Future<void> _delete(String key) async {
    if (!await model.deletePhotos([key], fromAlbum: model.viewerAlbum) || !mounted) return;
    _afterRemoved(key);
  }

  void _afterRemoved(String key) {
    final next = model.afterRemoved(key, _index);
    if (next == null) {
      Navigator.of(context).maybePop();
      return;
    }
    setState(() => _index = next);
    if (_pages.hasClients) _pages.jumpToPage(next);
    _loadShown();
  }

  void _jump(int index) {
    if (index != _index && _pages.hasClients) _pages.jumpToPage(index);
  }

  void _shown(int index) {
    setState(() => _index = index);
    final key = model.viewerPhoto(index)?.key;
    if (key != null) model.viewing = key;
    model.viewerIndex = index;
    _loadShown();
  }

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    if (e is! KeyDownEvent) return KeyEventResult.ignored;
    if (e.logicalKey == LogicalKeyboardKey.arrowRight) {
      _step(1);
    } else if (e.logicalKey == LogicalKeyboardKey.arrowLeft) {
      _step(-1);
    } else if (e.logicalKey == LogicalKeyboardKey.escape) {
      Navigator.of(context).maybePop();
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    return Focus(
      autofocus: true,
      onKeyEvent: _key,
      child: DefaultTextStyle(
        style: AppText.body(),
        child: ColoredBox(
          color: AppColors.void_,
          child: ListenableBuilder(
            listenable: model,
            builder: (context, _) {
              final app = model.app;
              final photo = model.viewerPhoto(_index);
              if (app == null) return const SizedBox.shrink();
              final place = _detailsFor == photo?.key ? _details?.place : null;
              return Stack(
                children: [
                  PageView.builder(
                    controller: _pages,
                    allowImplicitScrolling: true,
                    physics: _zoomed ? const NeverScrollableScrollPhysics() : null,
                    itemCount: _count,
                    onPageChanged: _shown,
                    itemBuilder: (context, i) {
                      final p = model.viewerPhoto(i);
                      if (p == null) return const SizedBox.shrink();
                      if (p.isVideo) {
                        return VideoPage(
                          key: ValueKey('video/${p.key}'),
                          app: app,
                          photo: p,
                          current: i == _index,
                          bottomInset: _bottomRoom(context),
                          onTap: () => setState(() => _chrome = !_chrome),
                        );
                      }
                      return ViewerPage(
                        key: ValueKey('${p.key}/${p.quarterTurns}'),
                        app: app,
                        photo: p,
                        current: i == _index,
                        prefetch: model.session.prefetchAllowed,
                        onTap: () => setState(() => _chrome = !_chrome),
                        onZoomChanged: (z) => setState(() => _zoomed = z),
                        tagTop: _chrome ? AppHeader.extentOf(context) + AppSpacing.sm : null,
                      );
                    },
                  ),
                  if (_chrome)
                    Positioned(
                      top: 0,
                      left: 0,
                      right: 0,
                      child: SafeArea(
                        top: !AppHeader.floats,
                        bottom: false,
                        child: AppHeader(
                          onBack: AppHeader.popOf(context),
                          title: [takenLabel(photo?.wallMs), ?place].join('  ·  '),
                          baseContextActions: photo == null
                              ? const []
                              : AppPlatform.isDesktop
                              ? _actions(photo)
                              : [_moreMenu(photo)],
                        ),
                      ),
                    ),
                  if (_chrome && photo != null && !AppPlatform.isDesktop)
                    Positioned(
                      left: 0,
                      right: 0,
                      bottom: 0,
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          if (_count > 1)
                            PhotoTicker(model: model, count: _count, current: _index, onScrub: _jump, onSelect: _jump),
                          _toolbar(context, photo),
                        ],
                      ),
                    ),
                  if (_chrome && _showDetails && photo != null)
                    Positioned(
                      top: AppHeader.extentOf(context) + AppSpacing.sm,
                      right: AppSpacing.md,
                      child: DetailsCard(photo: photo, details: _detailsFor == photo.key ? _details : null),
                    ),
                ],
              );
            },
          ),
        ),
      ),
    );
  }

  /// How much of the bottom of the screen the phone's ticker and toolbar take while they show.
  double _bottomRoom(BuildContext context) {
    final safe = MediaQuery.viewPaddingOf(context).bottom;
    if (!_chrome || AppPlatform.isDesktop) return safe;
    return (_count > 1 ? PhotoTicker.height : 0) + AppSpacing.md + AppDimens.headerControl + AppSpacing.sm + safe;
  }

  /// The phone's actions that do not fit the toolbar, in a menu at the right of the top bar.
  Widget _moreMenu(PhotoInfo photo) {
    final editable = !model.session.isMirror;
    final album = model.viewerAlbum;
    return ActionMenuButton(
      semanticLabel: 'More actions',
      actions: () => [
        if (!photo.isVideo && editable && !photo.isPending)
          const SheetAction(key: 'rotate', label: 'Rotate', icon: AppIconType.rotate),
        if (editable)
          SheetAction(
            key: 'remove',
            label: album == null ? 'Delete' : 'Remove from album',
            icon: album == null ? AppIconType.trash : AppIconType.close,
            destructive: true,
            separatorBefore: !photo.isVideo,
          ),
      ],
      onSelected: (choice) {
        if (choice == 'rotate') model.rotate([photo.key]);
        if (choice == 'remove') _delete(photo.key);
      },
      builder: (context, open) => HeaderIconAction(icon: AppIconType.more, label: 'More actions', onTap: open),
    );
  }

  /// The phone's toolbar: Add to album, Info and Move together, Favorite at the right.
  Widget _toolbar(BuildContext context, PhotoInfo photo) {
    final editable = !model.session.isMirror;
    final targets = model.moveTargets;
    final key = photo.key;
    return Padding(
      padding: EdgeInsets.fromLTRB(
        AppSpacing.lg,
        AppSpacing.md,
        AppSpacing.lg,
        MediaQuery.viewPaddingOf(context).bottom + AppSpacing.sm,
      ),
      child: Row(
        children: [
          SizedBox(
            width: AppDimens.headerControl,
            child: HeaderIconAction(icon: AppIconType.share, label: 'Share', onTap: () => model.share([key])),
          ),
          const Spacer(),
          if (editable)
            ActionMenuButton(
              semanticLabel: 'Add to album',
              actions: () => model.addToAlbumActions,
              onSelected: (choice) => model.addToAlbum([key], choice: choice),
              builder: (context, open) => HeaderIconAction(icon: AppIconType.album, label: 'Add to album', onTap: open),
            ),
          HeaderIconAction(
            icon: AppIconType.info,
            label: 'Info',
            color: _showDetails ? AppColors.cipher : null,
            onTap: () => setState(() => _showDetails = !_showDetails),
          ),
          if (editable && targets.isNotEmpty)
            ActionMenuButton(
              semanticLabel: 'Move',
              actions: () => [
                for (final t in targets)
                  SheetAction(
                    key: t.id,
                    label: 'Move to ${t.navLabel}',
                    icon: t.name == 'Archived'
                        ? AppIconType.archive
                        : t.isHidden
                        ? AppIconType.lock
                        : AppIconType.image,
                  ),
              ],
              onSelected: (id) async {
                final target = targets.where((t) => t.id == id).firstOrNull;
                if (target != null && await model.move([key], target) > 0 && mounted) _afterRemoved(key);
              },
              builder: (context, open) => HeaderIconAction(icon: AppIconType.archive, label: 'Move', onTap: open),
            ),
          const Spacer(),
          SizedBox(
            width: AppDimens.headerControl,
            child: editable
                ? HeaderIconAction(
                    icon: photo.favourite ? AppIconType.starFilled : AppIconType.star,
                    label: photo.favourite ? 'Unfavorite' : 'Favorite',
                    color: photo.favourite ? AppColors.cipher : null,
                    onTap: () => model.setFavorite([key], !photo.favourite),
                  )
                : null,
          ),
        ],
      ),
    );
  }

  List<Widget> _actions(PhotoInfo photo) {
    final editable = !model.session.isMirror;
    final key = photo.key;
    final favourite = photo.favourite;
    final album = model.viewerAlbum;
    return [
      HeaderIconAction(icon: AppIconType.share, label: 'Share', onTap: () => model.share([key])),
      if (editable)
        HeaderIconAction(
          icon: favourite ? AppIconType.starFilled : AppIconType.star,
          label: favourite ? 'Unfavorite' : 'Favorite',
          color: favourite ? AppColors.cipher : null,
          onTap: () => model.setFavorite([key], !favourite),
        ),
      if (!photo.isVideo && editable)
        HeaderIconAction(
          icon: AppIconType.rotate,
          label: 'Rotate',
          onTap: photo.isPending ? null : () => model.rotate([key]),
        ),
      HeaderIconAction(
        icon: AppIconType.info,
        label: 'Details',
        color: _showDetails ? AppColors.cipher : null,
        onTap: () => setState(() => _showDetails = !_showDetails),
      ),
      if (editable)
        ActionMenuButton(
          semanticLabel: 'Add to album',
          actions: () => model.addToAlbumActions,
          onSelected: (choice) => model.addToAlbum([key], choice: choice),
          builder: (context, open) => HeaderIconAction(icon: AppIconType.album, label: 'Add to album', onTap: open),
        ),
      if (editable)
        HeaderIconAction(
          icon: album == null ? AppIconType.trash : AppIconType.close,
          label: album == null ? 'Delete' : 'Remove from album',
          color: AppColors.alert,
          onTap: () => _delete(key),
        ),
    ];
  }
}
