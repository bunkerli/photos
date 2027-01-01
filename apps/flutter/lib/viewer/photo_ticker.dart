import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../grid/rotated_photo.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';

const _width = 26.0;
const _normal = 30.0;
const _tall = 42.0;
const _pitch = _width + 2;

/// The viewer's ticker (iOS Photos' scrubber): a row of small thumbnails with the photo on show
/// centred and taller than the rest; dragging it scrubs through the photos, a tap jumps to one.
/// Each thumbnail is asked for at low priority while it is built and the request dropped as it
/// scrolls away.
class PhotoTicker extends StatefulWidget {
  const PhotoTicker({
    super.key,
    required this.model,
    required this.count,
    required this.current,
    required this.onScrub,
    required this.onSelect,
  });

  static const height = 44.0;

  final PhotosModel model;
  final int count;
  final int current;
  final ValueChanged<int> onScrub;
  final ValueChanged<int> onSelect;

  @override
  State<PhotoTicker> createState() => _PhotoTickerState();
}

class _PhotoTickerState extends State<PhotoTicker> {
  late final _scroll = ScrollController(initialScrollOffset: widget.current * _pitch);
  late int _highlighted = widget.current;
  bool _dragging = false;
  bool _settling = false;

  @override
  void didUpdateWidget(PhotoTicker old) {
    super.didUpdateWidget(old);
    if (_dragging || _settling || widget.current == _highlighted) return;
    _highlighted = widget.current;
    _centre(widget.current, animated: true);
  }

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  void _centre(int index, {required bool animated}) {
    if (!_scroll.hasClients || widget.count == 0) return;
    final x = index.clamp(0, widget.count - 1) * _pitch;
    if ((_scroll.offset - x).abs() <= 0.5) return;
    if (animated) {
      _scroll.animateTo(x, duration: const Duration(milliseconds: 250), curve: Curves.easeOut);
    } else {
      _scroll.jumpTo(x);
    }
  }

  bool _onScroll(ScrollNotification n) {
    if (n is ScrollStartNotification && n.dragDetails != null) {
      _dragging = true;
      _settling = true;
    } else if (n is ScrollUpdateNotification && _settling && widget.count > 0) {
      final index = (n.metrics.pixels / _pitch).round().clamp(0, widget.count - 1);
      if (index != _highlighted) {
        setState(() => _highlighted = index);
        HapticFeedback.selectionClick();
        widget.onScrub(index);
      }
    } else if (n is ScrollEndNotification) {
      _dragging = false;
      _settling = false;
    }
    return false;
  }

  void _select(int index) {
    setState(() => _highlighted = index);
    _centre(index, animated: true);
    widget.onSelect(index);
  }

  @override
  Widget build(BuildContext context) {
    final app = widget.model.app;
    return SizedBox(
      height: PhotoTicker.height,
      child: LayoutBuilder(
        builder: (context, constraints) {
          final inset = ((constraints.maxWidth - _width) / 2).clamp(0.0, double.infinity);
          return NotificationListener<ScrollNotification>(
            onNotification: _onScroll,
            child: ListView.builder(
              controller: _scroll,
              scrollDirection: Axis.horizontal,
              physics: const _SnapPhysics(),
              padding: EdgeInsets.symmetric(horizontal: inset),
              itemExtent: _pitch,
              itemCount: widget.count,
              itemBuilder: (context, i) {
                final photo = widget.model.viewerPhoto(i);
                return Semantics(
                  label: 'tick $i',
                  button: true,
                  child: GestureDetector(
                    behavior: HitTestBehavior.opaque,
                    onTap: () => _select(i),
                    child: Center(
                      child: SizedBox(
                        width: _width,
                        height: i == _highlighted ? _tall : _normal,
                        child: ClipRRect(
                          borderRadius: BorderRadius.circular(3),
                          child: app == null || photo == null
                              ? ColoredBox(color: AppColors.sunken)
                              : _TickThumb(key: ValueKey(photo.key), app: app, photo: photo),
                        ),
                      ),
                    ),
                  ),
                );
              },
            ),
          );
        },
      ),
    );
  }
}

/// Stops a fling on a whole photo, so the one under the centre is the one shown.
class _SnapPhysics extends ScrollPhysics {
  const _SnapPhysics({super.parent});

  @override
  _SnapPhysics applyTo(ScrollPhysics? ancestor) => _SnapPhysics(parent: buildParent(ancestor));

  @override
  Simulation? createBallisticSimulation(ScrollMetrics position, double velocity) {
    final free = super.createBallisticSimulation(position, velocity);
    final end = free?.x(double.infinity) ?? position.pixels;
    final target = ((end / _pitch).round() * _pitch).clamp(position.minScrollExtent, position.maxScrollExtent);
    if ((target - position.pixels).abs() < 0.5) return null;
    return ScrollSpringSimulation(spring, position.pixels, target, velocity, tolerance: toleranceFor(position));
  }
}

class _TickThumb extends StatefulWidget {
  const _TickThumb({super.key, required this.app, required this.photo});

  final PhotosApp app;
  final PhotoInfo photo;

  @override
  State<_TickThumb> createState() => _TickThumbState();
}

class _TickThumbState extends State<_TickThumb> {
  TileTicket? _ticket;
  String? _path;

  @override
  void initState() {
    super.initState();
    _ticket = widget.app.requestBrowseThumbnail(
      key: widget.photo.key,
      high: false,
      sinkLoaded: (_, path) {
        if (mounted) setState(() => _path = path);
      },
      sinkDeferred: () {},
      sinkFailed: (_, _) {},
    );
  }

  @override
  void dispose() {
    _ticket?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final path = _path;
    final side = (_tall * 2 * MediaQuery.devicePixelRatioOf(context)).ceil();
    return ColoredBox(
      color: AppColors.sunken,
      child: path == null ? null : PhotoPicture(path: path, quarterTurns: widget.photo.quarterTurns, cacheWidth: side),
    );
  }
}
