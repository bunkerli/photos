import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../app/share.dart';
import '../screens/shared_links_screen.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_icons.dart';
import 'app_header.dart';
import 'sheets.dart';

/// What the selection's actions depend on, read from the core over the selected photos.
class _SelectionFacts {
  _SelectionFacts(PhotosApp app, Iterable<String> keys) {
    var favorite = true, uploaded = true, videos = false;
    for (final key in keys) {
      final photo = app.photoByKey(key: key);
      if (photo == null) continue;
      count += 1;
      favorite = favorite && photo.favourite;
      uploaded = uploaded && !photo.isPending;
      videos = videos || photo.isVideo;
      firstName ??= photo.name;
    }
    allFavorite = count > 0 && favorite;
    allUploaded = count > 0 && uploaded;
    noVideos = count > 0 && !videos;
  }

  int count = 0;
  bool allFavorite = false;
  bool allUploaded = false;
  bool noVideos = false;
  String? firstName;
}

/// The header's controls while photos of the timeline are selected: Cancel, how many, and the
/// selection's actions (Share link, Favorite, Add to album, Move, Rotate, Delete), all in the
/// header (the phone's ⋯ menu), never a bottom bar.
SelectionContext? photoSelectionContext(BuildContext context, PhotosModel model) {
  final selected = model.selection.selected;
  final app = model.app;
  if (selected.isEmpty || app == null) return null;
  final keys = selected.toList();
  final facts = _SelectionFacts(app, keys);
  final mirror = model.session.isMirror;
  return SelectionContext(
    onCancel: model.clearSelection,
    count: keys.length,
    noun: 'photo',
    allSelected: keys.length >= model.count,
    onSelectAll: model.selectAll,
    contextActions: [
      const SheetAction(key: 'share', label: 'Share', icon: AppIconType.share),
      if (!mirror) ...[
        if (facts.allUploaded) const SheetAction(key: 'link', label: 'Share link', icon: AppIconType.share),
        SheetAction(
          key: 'favorite',
          label: facts.allFavorite ? 'Unfavorite' : 'Favorite',
          icon: facts.allFavorite ? AppIconType.starFilled : AppIconType.star,
        ),
        const SheetAction(key: 'album', label: 'Add to album', icon: AppIconType.album),
        if (keys.length > 1) const SheetAction(key: 'stack', label: 'Stack', icon: AppIconType.stack),
        for (final target in model.moveTargets)
          SheetAction(
            key: 'move:${target.id}',
            label: 'Move to ${target.navLabel}',
            icon: target.name == 'Archived'
                ? AppIconType.archive
                : (target.isHidden ? AppIconType.lock : AppIconType.image),
          ),
        if (facts.noVideos) const SheetAction(key: 'rotate', label: 'Rotate', icon: AppIconType.rotate),
        const SheetAction(key: 'delete', label: 'Delete', icon: AppIconType.trash, destructive: true),
      ],
    ],
    onAction: (action) => _run(context, model, action, keys, facts),
  );
}

Future<void> _run(
  BuildContext context,
  PhotosModel model,
  String action,
  List<String> keys,
  _SelectionFacts facts,
) async {
  switch (action) {
    case 'share':
      await model.share(keys);
    case 'link':
      var title = '${keys.length} photos';
      final app = model.app;
      if (facts.count == 1 && app != null) {
        try {
          title = (await app.details(key: keys.first)).name;
        } catch (_) {
          title = facts.firstName ?? '1 photo';
        }
      }
      if (!context.mounted || app == null) return;
      await showShareLinkDialog(
        context,
        target: ShareTargetInfo.photos(keys: keys),
        defaultTitle: title,
        create: (request, ticket) => app.sharedLinkCreate(request: request, ticket: ticket),
      );
      model.clearSelection();
    case 'favorite':
      await model.setFavorite(keys, !facts.allFavorite);
      model.clearSelection();
    case 'album':
      if (await model.addToAlbum(keys)) model.clearSelection();
    case 'stack':
      if (await model.stack(keys)) model.clearSelection();
    case 'rotate':
      await model.rotate(keys);
    case 'delete':
      if (await model.deletePhotos(keys)) model.clearSelection();
    default:
      if (action.startsWith('move:')) {
        final id = action.substring(5);
        final target = model.moveTargets.where((t) => t.id == id).firstOrNull;
        if (target != null && await model.move(keys, target) > 0) model.clearSelection();
      }
  }
}
