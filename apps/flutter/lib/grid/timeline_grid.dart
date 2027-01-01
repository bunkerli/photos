import 'dart:async';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/widgets.dart';
import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart' show Int64List;

import '../app/photos_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_text.dart';
import '../widgets/app_scrollbar.dart';
import '../widgets/job_refresh.dart';
import '../widgets/selectable_grid.dart';
import 'photo_tile.dart';
import 'slide_to_slot.dart';

const tileGap = 2.0;
const _headerExtent = 44.0;
const _preloadAtOnce = 48;

/// How long a grid goes without a scroll update before it counts as stopped: a few frames. Only for
/// a finger or the scroll bar held still, which report no end; every other stop is reported at once.
const scrollStall = Duration(milliseconds: 50);

/// The library's timeline: the core lays it out (in month groups when grouped by date) and
/// hands out each tile's photo and thumbnail by index. Tapping opens a photo, or toggles it once
/// anything is selected; a long press (or a right click) starts selecting.
class TimelineGrid extends StatefulWidget {
  const TimelineGrid({
    super.key,
    required this.model,
    required this.onOpen,
    this.topPadding = 0,
    this.bottomPadding = 0,
    this.visibleTitle,
  });

  final PhotosModel model;
  final void Function(int index, PhotoInfo photo) onOpen;
  final double topPadding;
  final double bottomPadding;

  /// Set as the grid scrolls to the month (or range of months) on screen, for the header.
  final ValueNotifier<String>? visibleTitle;

  @override
  State<TimelineGrid> createState() => _TimelineGridState();
}

class _TimelineGridState extends State<TimelineGrid> {
  final _fast = ValueNotifier(false);
  GridLayout _layout = const GridLayout(height: 0, sections: []);
  Object? _laidOutFor;
  int _columns = 1;
  double _cell = 0;
  double _header = 0;
  int _preloading = 0;
  final _scrubbing = ValueNotifier(false);
  Timer? _scrubFade;
  Timer? _stall;
  (GridLayout, double)? _markedFor;
  List<ScrubMark> _marks = const [];

  PhotosModel get model => widget.model;

  @override
  void dispose() {
    _scrubFade?.cancel();
    _stall?.cancel();
    _scrubbing.dispose();
    _fast.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, constraints) => ListenableBuilder(
      listenable: Listenable.merge([model, model.selection]),
      builder: (context, _) => Stack(
        children: [
          _build(context, constraints.maxWidth),
          if (_layout.sections.isNotEmpty) _scrubMarks(context, constraints.maxHeight),
        ],
      ),
    ),
  );

  void _relayout(PhotosApp app, double width) {
    final columns = math.max(1, app.gridColumns(width: width, zoom: model.zoom(GridKind.timeline)));
    final cell = (width - tileGap * (columns - 1)) / columns + tileGap;
    final header = model.groupByDate ? _headerExtent : 0.0;
    final key = (columns, cell, header, model.version);
    if (key == _laidOutFor) return;
    _laidOutFor = key;
    _columns = columns;
    _cell = cell;
    _header = header;
    _layout = app.setLayout(columns: columns, cell: cell, header: header);
  }

  Widget _build(BuildContext context, double width) {
    final app = model.app;
    if (app == null || width <= 0) return const SizedBox.shrink();
    _relayout(app, width);
    final decodeWidth = math.max(1, ((_cell - tileGap) * MediaQuery.devicePixelRatioOf(context)).ceil());
    if (widget.visibleTitle != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _reportTitle(app, null);
      });
    }
    final sections = _layout.sections;
    return JobRefresh.server(
      core: model.session.core,
      fromServer: model.vault.refresh,
      child: AppScrollbar(
        topInset: widget.topPadding,
        onThumbDrag: _thumbDrag,
        builder: (controller) => NotificationListener<ScrollNotification>(
          onNotification: (n) {
            if (n.depth == 0) _scrolled(app, n, decodeWidth);
            return false;
          },
          child: SelectableGrid(
            selection: model.selection,
            ordered: () => [for (final p in app.window(start: 0, len: model.count)) p.key],
            topInset: widget.topPadding,
            child: CustomScrollView(
              key: ValueKey(model.scrollKey),
              controller: controller,
              physics: const AlwaysScrollableScrollPhysics(),
              slivers: [
                if (widget.topPadding > 0) SliverToBoxAdapter(child: SizedBox(height: widget.topPadding)),
                if (sections.isEmpty)
                  _grid(app, 0, model.count, 0, decodeWidth)
                else
                  for (final s in sections) ...[
                    SliverToBoxAdapter(child: _groupHeader(s)),
                    _grid(app, s.start, s.len, s.top + _header, decodeWidth),
                  ],
                SliverToBoxAdapter(child: SizedBox(height: widget.bottomPadding)),
              ],
            ),
          ),
        ),
      ),
    );
  }

  /// Shown at once when the scroll bar is grabbed; kept for a moment after it is let go.
  void _thumbDrag(bool dragging) {
    _scrubFade?.cancel();
    if (dragging) {
      _scrubbing.value = true;
    } else {
      _scrubFade = Timer(const Duration(milliseconds: 800), () => _scrubbing.value = false);
    }
  }

  /// The month labels beside the scroll bar while it is dragged, each where the middle of the
  /// thumb is when that month's first photos reach the top of the screen (`scrub_marks`).
  Widget _scrubMarks(BuildContext context, double height) {
    final app = model.app;
    if (app == null) return const SizedBox.shrink();
    final top = widget.topPadding;
    final track = height - top - MediaQuery.paddingOf(context).bottom;
    final total = top + _layout.height + widget.bottomPadding;
    if (_markedFor != (_layout, height) && track > 0 && total > 0) {
      _markedFor = (_layout, height);
      final knob = math.max(AppScrollbar.minThumb, track * math.min(1.0, height / total));
      _marks = app.scrubMarks(viewport: height - top - widget.bottomPadding, track: track, knob: knob, gap: 24);
    }
    return Positioned.fill(
      child: IgnorePointer(
        child: ExcludeSemantics(
          child: ValueListenableBuilder<bool>(
            valueListenable: _scrubbing,
            builder: (context, on, _) => AnimatedOpacity(
              opacity: on ? 1 : 0,
              duration: Duration(milliseconds: on ? 150 : 300),
              curve: Curves.easeOut,
              child: Stack(
                children: [
                  for (final m in _marks)
                    Positioned(
                      right: 14,
                      top: top + m.at,
                      child: FractionalTranslation(
                        translation: const Offset(0, -0.5),
                        child: Container(
                          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                          decoration: BoxDecoration(
                            color: AppColors.raised.withValues(alpha: 0.92),
                            borderRadius: BorderRadius.circular(AppRadius.full),
                          ),
                          child: Text(m.label, style: AppText.weighted(AppText.caption(), FontWeight.w600)),
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _groupHeader(GridSection s) => SizedBox(
    height: _header,
    child: Padding(
      padding: const EdgeInsets.fromLTRB(AppSpacing.lg, 0, AppSpacing.lg, AppSpacing.sm),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.end,
        children: [
          Expanded(child: Text(s.title.toUpperCase(), style: AppText.caption())),
          Text('${s.len}', style: AppText.data()),
        ],
      ),
    ),
  );

  Widget _grid(PhotosApp app, int start, int len, double top, int decodeWidth) => SliverPadding(
    padding: const EdgeInsets.only(bottom: tileGap),
    sliver: SliverGrid(
      gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
        crossAxisCount: _columns,
        mainAxisSpacing: tileGap,
        crossAxisSpacing: tileGap,
      ),
      delegate: SliverChildBuilderDelegate(
        childCount: len,
        addAutomaticKeepAlives: false,
        findChildIndexCallback: (key) {
          if (key is! ValueKey<String>) return null;
          final i = app.indexOf(key: key.value);
          return i == null || i < start || i >= start + len ? null : i - start;
        },
        (context, i) {
          final index = start + i;
          final photo = app.photo(index: index);
          if (photo == null) return const SizedBox.shrink();
          return SlideToSlot(
            key: ValueKey(photo.key),
            columns: _columns,
            slot: Offset((i % _columns) * _cell, top + (i ~/ _columns) * _cell),
            child: SelectableItem(
              id: photo.key,
              onOpen: () => widget.onOpen(index, photo),
              child: Semantics(
                label: photo.name,
                child: PhotoTile(
                  photo: photo,
                  cached: () => app.cachedThumbnail(index: index),
                  load: ({required high, required loaded, required deferred}) => app.requestThumbnail(
                    index: index,
                    high: high,
                    sinkLoaded: (_, path) => loaded(path),
                    sinkDeferred: deferred,
                    sinkFailed: (_, _) {},
                  ),
                  fast: _fast,
                  selecting: model.selection.isActive,
                  selected: model.selection.contains(photo.key),
                  stacked: photo.stack != null && photo.stackSize > 1,
                  decodeWidth: decodeWidth,
                ),
              ),
            ),
          );
        },
      ),
    ),
  );

  void _scrolled(PhotosApp app, ScrollNotification n, int decodeWidth) {
    if (n is ScrollUpdateNotification) {
      final u = app.scroll(
        pixels: n.metrics.pixels - widget.topPadding,
        viewport: n.metrics.viewportDimension,
        delta: n.scrollDelta ?? 0,
        nowMicros: DateTime.now().microsecondsSinceEpoch,
      );
      if (u.fastChanged) _fast.value = u.fast;
      _preload(app, u.preload, decodeWidth);
      _stall?.cancel();
      _stall = Timer(scrollStall, () => _stopped(app));
    } else if (n is ScrollEndNotification) {
      _stopped(app);
    }
    _reportTitle(app, n.metrics);
  }

  void _stopped(PhotosApp app) {
    _stall?.cancel();
    _stall = null;
    app.scrollEnded();
    _fast.value = false;
  }

  /// Decodes the thumbnails already on this device of the tiles the core says are about to
  /// scroll into view, under the key their tiles will ask for; never asks the network.
  void _preload(PhotosApp app, Int64List indices, int decodeWidth) {
    for (final index in indices) {
      if (_preloading >= _preloadAtOnce) return;
      final path = app.cachedThumbnail(index: index.toInt());
      if (path == null) continue;
      _preloading++;
      precacheImage(
        ResizeImage.resizeIfNeeded(decodeWidth, null, FileImage(File(path))),
        context,
        onError: (_, _) {},
      ).whenComplete(() => _preloading--);
    }
  }

  void _reportTitle(PhotosApp app, ScrollMetrics? metrics) {
    final title = widget.visibleTitle;
    if (title == null || model.count == 0) return;
    final pixels = metrics?.pixels ?? 0;
    final viewport = metrics?.viewportDimension ?? 0;
    final top = pixels + 1;
    final bottom = math.max(top, pixels + viewport - widget.topPadding - 1);
    title.value = app.headerTitle(top: _indexAt(top), bottom: _indexAt(bottom));
  }

  /// The index of the photo drawn at content offset [y].
  int _indexAt(double y) {
    final sections = _layout.sections;
    var start = 0, len = model.count;
    var top = 0.0;
    if (sections.isNotEmpty) {
      var low = 0, high = sections.length - 1;
      while (low < high) {
        final mid = (low + high + 1) ~/ 2;
        sections[mid].top <= y ? low = mid : high = mid - 1;
      }
      final s = sections[low];
      start = s.start;
      len = s.len;
      top = s.top + _header;
    }
    final row = math.max(0, ((y - top) / _cell).floor());
    return start + math.max(0, math.min(row * _columns, len - 1));
  }
}
