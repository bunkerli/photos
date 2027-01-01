import 'dart:async';
import 'dart:io';

import 'package:flutter/widgets.dart';
import 'package:video_player/video_player.dart';

import '../grid/rotated_photo.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_text.dart';

/// A video in the viewer: its poster with the controls already showing, the player over it once
/// it can draw. 250 ms after the page is on screen the clip is prefetched and opened paused, so
/// Play starts at once; Play before that opens it and plays when ready. A tap on the picture
/// pauses and resumes once there is a player, else it is [onTap].
class VideoPage extends StatefulWidget {
  const VideoPage({
    super.key,
    required this.app,
    required this.photo,
    required this.current,
    required this.bottomInset,
    required this.onTap,
  });

  final PhotosApp app;
  final PhotoInfo photo;
  final bool current;
  final double bottomInset;
  final VoidCallback onTap;

  @override
  State<VideoPage> createState() => _VideoPageState();
}

class _VideoPageState extends State<VideoPage> {
  VideoPlayerController? _player;
  TileTicket? _posterTicket;
  String? _poster;
  Timer? _prefetch;
  bool _prefetching = false;
  bool _preparing = false;
  bool _wantPlay = false;
  bool _muted = false;
  String? _error;
  int _generation = 0;

  String get _key => widget.photo.key;

  @override
  void initState() {
    super.initState();
    _posterTicket = widget.app.requestThumbnailForKey(
      key: _key,
      sinkLoaded: (_, path) {
        if (mounted) setState(() => _poster = path);
      },
      sinkDeferred: () {},
      sinkFailed: (_, _) {},
    );
    if (widget.current) _appear();
  }

  @override
  void didUpdateWidget(VideoPage old) {
    super.didUpdateWidget(old);
    if (widget.current && !old.current) _appear();
    if (!widget.current && old.current) _disappear();
  }

  @override
  void dispose() {
    _posterTicket?.cancel();
    _disappear();
    super.dispose();
  }

  void _appear() {
    if (!widget.app.core().prefetchAllowed()) return;
    _prefetch?.cancel();
    _prefetch = Timer(const Duration(milliseconds: 250), () {
      if (!mounted || !widget.current) return;
      _prefetching = true;
      widget.app.prefetchVideo(key: _key);
      _prepare();
    });
  }

  void _disappear() {
    _prefetch?.cancel();
    _prefetch = null;
    if (_prefetching) {
      _prefetching = false;
      widget.app.stopVideo(key: _key);
    }
    _release();
  }

  /// Lets go of the player of a page that is no longer on screen; it opens again when it is.
  void _release() {
    _generation++;
    _wantPlay = false;
    final player = _player;
    if (player == null) return;
    _player = null;
    player.removeListener(_changed);
    player.dispose();
    if (mounted) setState(() {});
  }

  void _changed() {
    final player = _player;
    if (player == null || !mounted) return;
    final failure = player.value.errorDescription;
    if (failure != null && _wantPlay && _error == null) _error = "This video can't be played: $failure";
    setState(() {});
  }

  bool get _playing => _player?.value.isPlaying ?? _wantPlay;

  void _toggle() {
    final player = _player;
    if (player != null) {
      if (player.value.isPlaying) {
        player.pause();
      } else {
        final v = player.value;
        if (v.duration > Duration.zero && v.position >= v.duration - const Duration(milliseconds: 50)) {
          player.seekTo(Duration.zero);
        }
        player.play();
      }
      return;
    }
    setState(() {
      _wantPlay = true;
      _error = null;
    });
    _prepare();
  }

  void _toggleMute() {
    setState(() => _muted = !_muted);
    _player?.setVolume(_muted ? 0 : 1);
  }

  /// Opens the clip without starting it, unless Play has been asked for meanwhile.
  Future<void> _prepare() async {
    if (_player != null || _preparing) return;
    _preparing = true;
    final generation = _generation;
    try {
      final source = await widget.app.videoSource(key: _key);
      if (!mounted || generation != _generation) return;
      await _open(source, generation);
    } catch (e) {
      if (mounted && _wantPlay) setState(() => _error = "This video can't be played: $e");
    } finally {
      _preparing = false;
    }
  }

  /// Plays [source]. If it is a stream that can't be opened, the whole file is downloaded and
  /// played instead.
  Future<void> _open(ClipSourceInfo source, int generation) async {
    var player = source.isUrl
        ? VideoPlayerController.networkUrl(Uri.parse(source.location))
        : VideoPlayerController.file(File(source.location));
    try {
      await player.initialize();
    } catch (e) {
      await player.dispose();
      if (!source.isUrl) rethrow;
      final path = await widget.app.original(key: _key);
      if (!mounted || generation != _generation) return;
      player = VideoPlayerController.file(File(path));
      await player.initialize();
    }
    if (!mounted || generation != _generation || _player != null) {
      await player.dispose();
      return;
    }
    await player.setVolume(_muted ? 0 : 1);
    player.addListener(_changed);
    setState(() => _player = player);
    if (_wantPlay) await player.play();
  }

  @override
  Widget build(BuildContext context) {
    final player = _player;
    final ready = player != null && player.value.isInitialized;
    final value = player?.value;
    final duration = value?.duration ?? Duration.zero;
    return Stack(
      fit: StackFit.expand,
      children: [
        GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: player != null ? _toggle : widget.onTap,
          child: Stack(
            fit: StackFit.expand,
            children: [
              if (_poster != null) PhotoPicture(path: _poster!, quarterTurns: widget.photo.quarterTurns, fit: BoxFit.contain),
              if (ready)
                Center(
                  child: AspectRatio(aspectRatio: value!.aspectRatio, child: VideoPlayer(player)),
                ),
            ],
          ),
        ),
        Positioned(
          left: AppSpacing.lg,
          right: AppSpacing.lg,
          bottom: widget.bottomInset + AppSpacing.lg,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (_error != null)
                Padding(
                  padding: const EdgeInsets.only(bottom: AppSpacing.sm),
                  child: Text(_error!, textAlign: TextAlign.center, style: AppText.caption(color: AppColors.alert)),
                ),
              VideoControls(
                playing: _playing,
                position: value?.position ?? Duration.zero,
                duration: duration,
                buffered: _buffered(value),
                muted: _muted,
                onToggle: _toggle,
                onMute: _toggleMute,
                onSeek: (to) => player?.seekTo(to),
              ),
            ],
          ),
        ),
      ],
    );
  }

  /// How far into the clip what has loaded reaches from the playing position.
  Duration _buffered(VideoPlayerValue? value) {
    if (value == null || value.buffered.isEmpty) return Duration.zero;
    final at = value.position;
    for (final r in value.buffered) {
      if (r.start <= at + const Duration(milliseconds: 500) && at <= r.end) return r.end;
    }
    return value.buffered.last.end;
  }
}

/// A video's controls: play/pause, the time played and a scrubber, on a dark bar over the bottom
/// of the picture, then the length and mute. Dragging the scrubber seeks as it goes; what has
/// loaded is drawn in a lighter shade behind the played part.
class VideoControls extends StatefulWidget {
  const VideoControls({
    super.key,
    required this.playing,
    required this.position,
    required this.duration,
    required this.buffered,
    required this.muted,
    required this.onToggle,
    required this.onMute,
    required this.onSeek,
  });

  final bool playing;
  final Duration position;
  final Duration duration;
  final Duration buffered;
  final bool muted;
  final VoidCallback onToggle;
  final VoidCallback onMute;
  final ValueChanged<Duration> onSeek;

  static String time(Duration d) {
    final total = d.isNegative ? 0 : d.inSeconds;
    final s = (total % 60).toString().padLeft(2, '0');
    final m = (total ~/ 60) % 60;
    final h = total ~/ 3600;
    return h > 0 ? '$h:${m.toString().padLeft(2, '0')}:$s' : '$m:$s';
  }

  @override
  State<VideoControls> createState() => _VideoControlsState();
}

class _VideoControlsState extends State<VideoControls> {
  double? _scrub;

  double _fraction(Duration d) {
    final total = widget.duration.inMicroseconds;
    return total <= 0 ? 0 : (d.inMicroseconds / total).clamp(0.0, 1.0);
  }

  void _seek(double x, double width) {
    if (width <= 0) return;
    final to = (x / width).clamp(0.0, 1.0);
    setState(() => _scrub = to);
    widget.onSeek(widget.duration * to);
  }

  @override
  Widget build(BuildContext context) {
    final fraction = _scrub ?? _fraction(widget.position);
    final loaded = _fraction(widget.buffered);
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: Container(
          height: 40,
          padding: const EdgeInsets.only(right: AppSpacing.xs),
          decoration: const ShapeDecoration(
            color: AppColors.scrim,
            shape: StadiumBorder(side: BorderSide(color: AppColors.onScrimHairline)),
          ),
          child: Row(
            children: [
              _button(
                widget.playing ? AppIconType.pause : AppIconType.play,
                widget.playing ? 'Pause' : 'Play',
                widget.onToggle,
              ),
              Text(VideoControls.time(widget.duration * fraction), style: AppText.data(color: AppColors.onScrim)),
              const SizedBox(width: AppSpacing.md),
              Expanded(
                child: LayoutBuilder(
                  builder: (context, box) {
                    final width = box.maxWidth;
                    return GestureDetector(
                      behavior: HitTestBehavior.opaque,
                      onHorizontalDragStart: (d) => _seek(d.localPosition.dx, width),
                      onHorizontalDragUpdate: (d) => _seek(d.localPosition.dx, width),
                      onHorizontalDragEnd: (_) => setState(() => _scrub = null),
                      onTapDown: (d) => _seek(d.localPosition.dx, width),
                      onTapUp: (_) => setState(() => _scrub = null),
                      child: SizedBox(
                        height: 40,
                        child: Center(
                          child: SizedBox(
                            height: 4,
                            child: Stack(
                              children: [
                                _bar(width, AppColors.onScrimHairline),
                                _bar(width * loaded, AppColors.onScrim.withValues(alpha: 0.4)),
                                _bar(width * fraction, AppColors.cipher),
                              ],
                            ),
                          ),
                        ),
                      ),
                    );
                  },
                ),
              ),
              const SizedBox(width: AppSpacing.md),
              Text(
                VideoControls.time(widget.duration),
                style: AppText.data(color: AppColors.onScrim.withValues(alpha: 0.7)),
              ),
              _button(
                widget.muted ? AppIconType.volumeOff : AppIconType.volume,
                widget.muted ? 'Unmute' : 'Mute',
                widget.onMute,
              ),
            ],
          ),
        ),
      ),
    );
  }

  Widget _bar(double width, Color color) => Container(
    width: width,
    decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(2)),
  );

  Widget _button(AppIconType icon, String label, VoidCallback onTap) => Semantics(
    button: true,
    label: label,
    child: GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: onTap,
      child: SizedBox(width: 40, height: 40, child: Center(child: AppIcon(icon, size: 15, color: AppColors.onScrim))),
    ),
  );
}
