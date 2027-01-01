import 'dart:math' as math;

import 'package:flutter/widgets.dart';

import 'package:video_player/video_player.dart';

import '../grid/rotated_photo.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_icons.dart';
import '../theme/app_dimens.dart';
import '../theme/app_text.dart';
import 'live_clip.dart';

enum _Original { waiting, downloading, loaded, failed, withheld }

/// One page of the viewer: the thumbnail at once, the original when it has downloaded, zoomable.
/// The page on screen asks for its original first and holds back its neighbours' downloads
/// until it has it; a neighbour asks at low priority, or not at all when prefetching is off.
class ViewerPage extends StatefulWidget {
  const ViewerPage({
    super.key,
    required this.app,
    required this.photo,
    required this.current,
    required this.prefetch,
    required this.onTap,
    required this.onZoomChanged,
    this.tagTop,
  });

  final PhotosApp app;
  final PhotoInfo photo;
  final bool current;
  final bool prefetch;
  final VoidCallback onTap;
  final ValueChanged<bool> onZoomChanged;

  /// Where the Live tag goes (below the header), or null while the controls are hidden.
  final double? tagTop;

  @override
  State<ViewerPage> createState() => _ViewerPageState();
}

class _ViewerPageState extends State<ViewerPage> with SingleTickerProviderStateMixin {
  final _transform = TransformationController();
  late final _zoomAnimation = AnimationController(vsync: this, duration: const Duration(milliseconds: 300))
    ..addListener(_stepZoom);
  Matrix4Tween? _zoomTween;
  Offset _doubleTapAt = Offset.zero;
  String? _thumb;
  String? _original;
  String? _failure;
  var _state = _Original.waiting;
  TileTicket? _thumbTicket;
  TileTicket? _originalTicket;
  NeighbourHold? _hold;
  bool _askedHigh = false;
  bool _zoomed = false;
  LiveClip? _live;

  String get _key => widget.photo.key;

  @override
  void initState() {
    super.initState();
    _transform.addListener(_onTransform);
    if (widget.photo.isLive) _live = LiveClip(widget.app, _key)..addListener(_liveChanged);
    _thumbTicket = widget.app.requestThumbnailForKey(
      key: _key,
      sinkLoaded: (_, path) {
        if (mounted) setState(() => _thumb = path);
      },
      sinkDeferred: () {},
      sinkFailed: (_, _) {},
    );
    if (widget.current || widget.prefetch) _requestOriginal();
  }

  @override
  void didUpdateWidget(ViewerPage old) {
    super.didUpdateWidget(old);
    if (widget.current && !_askedHigh && _state != _Original.loaded) {
      _cancelOriginal();
      _requestOriginal();
    }
    if (!widget.current && _zoomed) _transform.value = Matrix4.identity();
    if (!widget.current) _live?.release();
    _prefetchLive();
  }

  @override
  void dispose() {
    _thumbTicket?.cancel();
    _cancelOriginal();
    _live?.removeListener(_liveChanged);
    _live?.dispose();
    _zoomAnimation.dispose();
    _transform.dispose();
    super.dispose();
  }

  void _onTransform() {
    final zoomed = _transform.value.getMaxScaleOnAxis() > 1.01;
    if (zoomed == _zoomed) return;
    _zoomed = zoomed;
    widget.onZoomChanged(zoomed);
  }

  void _liveChanged() {
    if (mounted) setState(() {});
  }

  /// The photo on show fetches its motion clip once its original is here.
  void _prefetchLive() {
    if (widget.current && widget.prefetch && _original != null) _live?.prefetch();
  }

  void _stepZoom() {
    final tween = _zoomTween;
    if (tween != null) _transform.value = tween.transform(Curves.easeOut.transform(_zoomAnimation.value));
  }

  /// Zoomed in: back to 1x. Otherwise 3x about the point tapped.
  void _doubleTapped() {
    const scale = 3.0;
    final at = _doubleTapAt;
    final end = _zoomed
        ? Matrix4.identity()
        : (Matrix4.identity()
            ..translateByDouble(-at.dx * (scale - 1), -at.dy * (scale - 1), 0, 1)
            ..scaleByDouble(scale, scale, 1, 1));
    _zoomTween = Matrix4Tween(begin: _transform.value.clone(), end: end);
    _zoomAnimation.forward(from: 0);
  }

  void _release() {
    _hold?.release();
    _hold = null;
  }

  void _cancelOriginal() {
    _originalTicket?.cancel();
    _originalTicket = null;
    _release();
  }

  void _requestOriginal() {
    if (widget.photo.isVideo) return;
    final high = widget.current;
    _askedHigh = high;
    if (high && widget.prefetch) _hold = widget.app.holdNeighbours();
    setState(() {
      _state = _Original.waiting;
      _failure = null;
    });
    _originalTicket = widget.app.requestOriginal(
      key: _key,
      high: high,
      sinkStarted: () {
        if (mounted && _state == _Original.waiting) setState(() => _state = _Original.downloading);
      },
      sinkLoaded: (path) {
        _release();
        if (mounted) {
          setState(() {
            _original = path;
            _state = _Original.loaded;
          });
          _prefetchLive();
        }
      },
      sinkFailed: (message) {
        _release();
        if (mounted) {
          setState(() {
            _failure = message;
            _state = _Original.failed;
          });
        }
      },
      sinkWithheld: () {
        _release();
        if (mounted) setState(() => _state = _Original.withheld);
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final photo = widget.photo;
    if (_state == _Original.withheld) {
      return Semantics(
        label: 'In Hidden',
        child: Center(child: AppIcon(AppIconType.lock, size: 34, color: AppColors.inkFaint)),
      );
    }
    return LayoutBuilder(
      builder: (context, constraints) {
        final dpr = MediaQuery.devicePixelRatioOf(context);
        final fit = (math.max(constraints.maxWidth, constraints.maxHeight) * dpr * 2).ceil();
        return GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: widget.onTap,
          onDoubleTapDown: (d) => _doubleTapAt = d.localPosition,
          onLongPressStart: _live == null ? null : (_) => _live?.press(),
          onLongPressEnd: _live == null ? null : (_) => _live?.release(),
          onLongPressCancel: _live == null ? null : () => _live?.release(),
          onDoubleTap: _doubleTapped,
          child: Stack(
            fit: StackFit.expand,
            children: [
              if (_thumb != null && _original == null)
                PhotoPicture(path: _thumb!, quarterTurns: photo.quarterTurns, fit: BoxFit.contain),
              if (_original != null)
                InteractiveViewer(
                  transformationController: _transform,
                  maxScale: 6,
                  child: PhotoPicture(
                    path: _original!,
                    quarterTurns: photo.quarterTurns,
                    fit: BoxFit.contain,
                    fitWithin: fit,
                    width: constraints.maxWidth,
                    height: constraints.maxHeight,
                  ),
                ),
              if (_live?.showing == true && _live?.player?.value.isInitialized == true)
                Positioned.fill(
                  child: IgnorePointer(
                    child: ColoredBox(
                      color: AppColors.void_,
                      child: Center(
                        child: AspectRatio(
                          aspectRatio: _live!.player!.value.aspectRatio,
                          child: VideoPlayer(_live!.player!),
                        ),
                      ),
                    ),
                  ),
                ),
              if (widget.tagTop != null && widget.current && _live?.label != null)
                Positioned(
                  top: widget.tagTop,
                  left: AppSpacing.sm,
                  child: StatusTag(icon: AppIconType.livePhoto, label: _live!.label!),
                ),
              if (_failure != null)
                Center(
                  child: GestureDetector(
                    onTap: () {
                      _cancelOriginal();
                      _requestOriginal();
                    },
                    child: Padding(
                      padding: const EdgeInsets.all(24),
                      child: Text(
                        _failure!,
                        style: AppText.body(color: AppColors.inkDim),
                        textAlign: TextAlign.center,
                      ),
                    ),
                  ),
                ),
            ],
          ),
        );
      },
    );
  }
}

/// A small label over the top of the photo: Live.
class StatusTag extends StatelessWidget {
  const StatusTag({super.key, this.icon, required this.label});

  final AppIconType? icon;
  final String label;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
    decoration: const ShapeDecoration(color: AppColors.scrim, shape: StadiumBorder()),
    child: Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        if (icon != null) ...[AppIcon(icon!, size: 11, color: const Color(0xFFFFFFFF)), const SizedBox(width: 4)],
        Text(label, style: AppText.weighted(AppText.caption(color: const Color(0xFFFFFFFF)), FontWeight.w600).copyWith(fontSize: 11)),
      ],
    ),
  );
}
