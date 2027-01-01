import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../models/selection.dart';
import '../src/rust/api/bunkerli.dart';
import '../widgets/app_scrollbar.dart';
import '../widgets/selectable_grid.dart';
import 'photo_tile.dart';
import 'slide_to_slot.dart';
import 'timeline_grid.dart' show scrollStall, tileGap;

/// A grid of given photos (an album's, a trip's, a person's, the favourites): the timeline's
/// tiles, each asking for its thumbnail by key, ranked by where it is against where the grid is
/// scrolled ([ScrollFocus]).
class PhotoListGrid extends StatefulWidget {
  const PhotoListGrid({
    super.key,
    required this.model,
    required this.photos,
    required this.selection,
    required this.onOpen,
    this.topPadding = 0,
    this.bottomPadding = 0,
  });

  final PhotosModel model;
  final List<PhotoInfo> photos;
  final SelectionController selection;
  final ValueChanged<int> onOpen;
  final double topPadding;
  final double bottomPadding;

  @override
  State<PhotoListGrid> createState() => _PhotoListGridState();
}

class _PhotoListGridState extends State<PhotoListGrid> {
  final _focus = ScrollFocus();
  final _fast = ValueNotifier(false);
  Timer? _stall;

  PhotosModel get model => widget.model;

  @override
  void dispose() {
    _stall?.cancel();
    _fast.dispose();
    super.dispose();
  }

  void _stopped() {
    _stall?.cancel();
    _stall = null;
    _focus.ended();
    _fast.value = false;
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, constraints) => ListenableBuilder(
      listenable: Listenable.merge([model, widget.selection]),
      builder: (context, _) => _build(context, constraints.maxWidth),
    ),
  );

  Widget _build(BuildContext context, double width) {
    final app = model.app;
    if (app == null || width <= 0) return const SizedBox.shrink();
    final columns = math.max(1, app.gridColumns(width: width, zoom: model.zoom(GridKind.timeline)));
    final cell = (width - tileGap * (columns - 1)) / columns + tileGap;
    final decodeWidth = math.max(1, ((cell - tileGap) * MediaQuery.devicePixelRatioOf(context)).ceil());
    final photos = widget.photos;
    final selection = widget.selection;
    final indexByKey = {for (final (i, p) in photos.indexed) p.key: i};
    return AppScrollbar(
      topInset: widget.topPadding,
      builder: (controller) => NotificationListener<ScrollNotification>(
        onNotification: (n) {
          if (n.depth != 0) return false;
          if (n is ScrollUpdateNotification) {
            final changed = _focus.scroll(
              pixels: n.metrics.pixels,
              viewport: n.metrics.viewportDimension,
              delta: n.scrollDelta ?? 0,
              nowMicros: DateTime.now().microsecondsSinceEpoch,
            );
            if (changed) _fast.value = _focus.isFast();
            _stall?.cancel();
            _stall = Timer(scrollStall, _stopped);
          } else if (n is ScrollEndNotification) {
            _stopped();
          } else if (n is ScrollMetricsNotification) {
            _focus.set_(pixels: n.metrics.pixels, viewport: n.metrics.viewportDimension);
          }
          return false;
        },
        child: SelectableGrid(
          selection: selection,
          ordered: () => [for (final p in photos) p.key],
          topInset: widget.topPadding,
          child: CustomScrollView(
            controller: controller,
            slivers: [
              SliverToBoxAdapter(child: SizedBox(height: widget.topPadding)),
              SliverGrid(
                gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
                  crossAxisCount: columns,
                  mainAxisSpacing: tileGap,
                  crossAxisSpacing: tileGap,
                ),
                delegate: SliverChildBuilderDelegate(
                  childCount: photos.length,
                  addAutomaticKeepAlives: false,
                  findChildIndexCallback: (key) => key is ValueKey<String> ? indexByKey[key.value] : null,
                  (context, i) {
                    final photo = photos[i];
                    final top = widget.topPadding + (i ~/ columns) * cell;
                    final left = (i % columns) * cell;
                    return SlideToSlot(
                      key: ValueKey(photo.key),
                      columns: columns,
                      slot: Offset(left, top),
                      child: SelectableItem(
                        id: photo.key,
                        onOpen: () => widget.onOpen(i),
                        child: Semantics(
                          label: photo.name,
                          child: PhotoTile(
                            photo: photo,
                            cached: () => null,
                            load: ({required high, required loaded, required deferred}) => app.requestGridThumbnail(
                              key: photo.key,
                              high: high,
                              focus: _focus,
                              top: top,
                              left: left,
                              height: cell,
                              sinkLoaded: (_, path) => loaded(path),
                              sinkDeferred: deferred,
                              sinkFailed: (_, _) {},
                            ),
                            fast: _fast,
                            selecting: selection.isActive,
                            selected: selection.contains(photo.key),
                            stacked: photo.stack != null && photo.stackSize > 1,
                            decodeWidth: decodeWidth,
                          ),
                        ),
                      ),
                    );
                  },
                ),
              ),
              SliverToBoxAdapter(child: SizedBox(height: widget.bottomPadding)),
            ],
          ),
        ),
      ),
    );
  }
}
