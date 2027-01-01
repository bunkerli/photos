import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:video_player/video_player.dart';

import '../src/rust/api/bunkerli.dart';

enum _Clip { undefined, loading, loaded, failed }

/// The motion clip of a live photo in the viewer: fetched ahead so a hold plays at once, played
/// from the start for as long as the photo is held.
class LiveClip extends ChangeNotifier {
  LiveClip(this.app, this.key);

  final PhotosApp app;
  final String key;
  var _clip = _Clip.undefined;
  String? _path;
  Future<String?>? _fetching;
  VideoPlayerController? player;
  bool showing = false;
  bool _held = false;
  bool _disposed = false;

  /// What the live tag says: nothing once the clip could not be had.
  String? get label {
    if (showing) return 'Playing';
    return switch (_clip) {
      _Clip.loaded => 'Live',
      _Clip.failed => null,
      _Clip.loading || _Clip.undefined => 'Loading live',
    };
  }

  /// Starts fetching the clip so a hold plays at once.
  void prefetch() {
    if (_path == null && _fetching == null) _fetch();
  }

  Future<String?> _fetch() {
    final path = _path;
    if (path != null) return Future.value(path);
    final fetching = _fetching;
    if (fetching != null) return fetching;
    _clip = _Clip.loading;
    _notify();
    final task = () async {
      String? found;
      try {
        found = await app.liveClip(key: key);
      } catch (_) {}
      _fetching = null;
      if (_disposed) return found;
      if (found != null) {
        _path = found;
        _clip = _Clip.loaded;
        _notify();
        await _playIfHeld();
      } else {
        _clip = _Clip.failed;
        _notify();
      }
      return found;
    }();
    _fetching = task;
    return task;
  }

  /// The photo is being held: play the clip from the start for as long as it is, as soon as it is here.
  void press() {
    _held = true;
    if (_path != null) {
      _playIfHeld();
    } else {
      _fetch();
    }
  }

  Future<void> _playIfHeld() async {
    final path = _path;
    if (!_held || showing || path == null) return;
    var player = this.player;
    if (player == null) {
      player = VideoPlayerController.file(File(path));
      this.player = player;
      try {
        await player.initialize();
      } catch (_) {
        this.player = null;
        await player.dispose();
        return;
      }
      player.addListener(_ended);
    }
    await player.seekTo(Duration.zero);
    if (_disposed || !_held || showing) return;
    await player.play();
    showing = true;
    _notify();
  }

  void _ended() {
    final v = player?.value;
    if (v == null || !showing) return;
    if (!v.isPlaying && v.duration > Duration.zero && v.position >= v.duration) {
      showing = false;
      _notify();
    }
  }

  /// The hold ended.
  void release() {
    _held = false;
    player?.pause();
    if (showing) {
      showing = false;
      _notify();
    }
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    player?.removeListener(_ended);
    player?.dispose();
    player = null;
    super.dispose();
  }
}
