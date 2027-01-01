import 'package:flutter/services.dart';

import '../src/rust/api/bunkerli.dart';

/// The device's photo library for backup: Android's MediaStore, over the `bunkerli/device_photos`
/// channel (`DevicePhotos.kt`). The core's `DevicePhotosHost`; [changed] runs when the library
/// changes while it is observed.
class DevicePhotosHost {
  DevicePhotosHost({required this.changed}) {
    _channel.setMethodCallHandler((call) async {
      if (call.method == 'changed') changed();
    });
  }

  static const _channel = MethodChannel('bunkerli/device_photos');
  final void Function() changed;

  void dispose() => _channel.setMethodCallHandler(null);

  /// "authorized", "limited", "denied" or "notDetermined"; [ask] prompts when not asked yet.
  static Future<String> authorization({bool ask = false}) async {
    try {
      return await _channel.invokeMethod<String>('authorization', {'ask': ask}) ?? 'unavailable';
    } on MissingPluginException {
      return 'unavailable';
    }
  }

  Future<void> observe() => _channel.invokeMethod('observe');

  Future<List<DeviceAssetInfo>> changesSince(double? cursor) => _assets('changesSince', {'cursor': cursor});

  Future<List<DeviceAssetInfo>> allAssets(bool includeHidden) => _assets('allAssets', const {});

  Future<List<DeviceAssetInfo>> _assets(String method, Map<String, Object?> args) async {
    final rows = await _channel.invokeListMethod<Map<Object?, Object?>>(method, args) ?? const [];
    return [
      for (final r in rows)
        DeviceAssetInfo(
          id: r['id']! as String,
          fileName: r['fileName']! as String,
          createdSeconds: (r['createdSeconds']! as num).toDouble(),
          isVideo: r['isVideo']! as bool,
          isLivePhoto: false,
          favorite: r['favorite']! as bool,
          durationSeconds: (r['durationSeconds'] as num?)?.toDouble(),
          hidden: false,
        ),
    ];
  }

  Future<bool> materialize(String id, String destination, String resource) async =>
      await _channel.invokeMethod<bool>('materialize', {'id': id, 'destination': destination, 'resource': resource}) ?? false;

  Future<bool> thumbnail(String id, String destination) async =>
      await _channel.invokeMethod<bool>('thumbnail', {'id': id, 'destination': destination}) ?? false;

  Future<List<DeviceAlbumInfo>> albums() async {
    final rows = await _channel.invokeListMethod<Map<Object?, Object?>>('albums') ?? const [];
    return [for (final r in rows) DeviceAlbumInfo(id: r['id']! as String, title: r['title']! as String)];
  }

  Future<List<String>> albumAssetIds(String id) async =>
      await _channel.invokeListMethod<String>('albumAssetIds', {'id': id}) ?? const [];

  /// Moves the assets to the gallery's trash after the system's confirmation; false when they
  /// stayed (refused, or this Android cannot).
  static Future<bool> trash(List<String> ids) async {
    if (ids.isEmpty) return true;
    return await _channel.invokeMethod<bool>('trash', {'ids': ids}) ?? false;
  }

  Future<String> deviceName() async => await _channel.invokeMethod<String>('deviceName') ?? '';
}
