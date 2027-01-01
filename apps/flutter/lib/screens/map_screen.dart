import 'dart:async';
import 'dart:io';

import 'package:flutter/widgets.dart';
import 'package:flutter_map/flutter_map.dart';
import 'package:latlong2/latlong.dart';

import '../app/photos_model.dart';
import '../app/session_model.dart';
import '../grid/key_thumb.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_route.dart';
import '../theme/app_text.dart';
import '../viewer/photo_viewer.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/message_state.dart';
import '../widgets/pill_button.dart';

bool _wraps(GeoBoundsInfo b) => b.west > b.east;

bool _boundsContains(GeoBoundsInfo b, double lat, double lon) {
  if (lat < b.south || lat > b.north) return false;
  return _wraps(b) ? lon >= b.west || lon <= b.east : lon >= b.west && lon <= b.east;
}

bool _containsBounds(GeoBoundsInfo b, GeoBoundsInfo other) =>
    _boundsContains(b, other.south, other.west) && _boundsContains(b, other.north, other.east);

GeoBoundsInfo _expanded(GeoBoundsInfo b, double fraction) {
  final height = b.north - b.south;
  final width = _wraps(b) ? b.east + 360 - b.west : b.east - b.west;
  double lon(double v) => v > 180 ? v - 360 : (v < -180 ? v + 360 : v);
  final grownWidth = width * (1 + 2 * fraction);
  return GeoBoundsInfo(
    south: (b.south - height * fraction).clamp(-90, 90),
    north: (b.north + height * fraction).clamp(-90, 90),
    west: grownWidth >= 360 ? -180 : lon(b.west - width * fraction),
    east: grownWidth >= 360 ? 180 : lon(b.east + width * fraction),
  );
}

/// The Map section: the located photos as round thumbnails with counts, grouped by the core for
/// the zoom, over OpenStreetMap tiles; a strip of the photos in view under it. Tapping a group
/// zooms in, or opens its photos once close in. The first visit asks before the tile service is
/// used.
class MapScreen extends StatefulWidget {
  const MapScreen({super.key, required this.model, this.fullBleed = false});

  final PhotosModel model;

  /// The phone's Map tab: the map under the status bar and the tab bar, no header or strip.
  final bool fullBleed;

  @override
  State<MapScreen> createState() => _MapScreenState();
}

class _MapScreenState extends State<MapScreen> {
  static const _stripSide = 36.0;

  final _controller = MapController();
  bool? _accepted;
  int _located = 0;
  int _unindexed = 0;
  GeoBoundsInfo? _extent;
  bool _counted = false;
  bool _indexing = false;
  MapCamera? _camera;
  List<GeoClusterInfo> _clusters = const [];
  List<PhotoInfo> _strip = const [];
  GeoBoundsInfo? _safe;
  int? _pushedLevel;
  int _generation = 0;
  int _count = -1;
  Timer? _stripTimer;
  bool _disposed = false;

  PhotosModel get model => widget.model;

  File? get _marker {
    final core = model.session.core;
    if (core == null) return null;
    return File('${Directory(core.localDataDir()).parent.parent.path}/map_notice_accepted');
  }

  @override
  void initState() {
    super.initState();
    _accepted = _marker?.existsSync() ?? false;
    model.addListener(_modelChanged);
    _modelChanged();
  }

  @override
  void dispose() {
    _disposed = true;
    _stripTimer?.cancel();
    model.removeListener(_modelChanged);
    _controller.dispose();
    super.dispose();
  }

  void _modelChanged() {
    if (model.count == _count) return;
    _count = model.count;
    _recount();
    if (_camera != null) _refresh(force: true);
  }

  Future<void> _recount() async {
    final app = model.app;
    if (app == null) return;
    final located = (await app.geoLocated()).toInt();
    final unindexed = (await app.unindexedLocations()).toInt();
    final extent = await app.geoExtent();
    if (_disposed) return;
    setState(() {
      _located = located;
      _unindexed = unindexed;
      _extent = extent;
      _counted = true;
    });
  }

  void _accept() {
    try {
      _marker?.writeAsBytesSync(const []);
    } catch (_) {}
    setState(() => _accepted = true);
  }

  GeoBoundsInfo _bounds(MapCamera camera) {
    final b = camera.visibleBounds;
    return GeoBoundsInfo(south: b.south, west: b.west, north: b.north, east: b.east);
  }

  void _open(List<PhotoInfo> photos, PhotoInfo photo) {
    final index = photos.indexWhere((p) => p.key == photo.key);
    model.openPhoto(index < 0 ? 0 : index, photo.key, keys: [for (final p in photos) p.key]);
    Navigator.of(context, rootNavigator: true).push(AppRoute(builder: (_) => PhotoViewer(model: model)));
  }

  Future<void> _tapped(GeoClusterInfo cluster) async {
    final app = model.app;
    final camera = _camera;
    if (app == null || camera == null) return;
    if (cluster.count <= 1) {
      _open([cluster.cover], cluster.cover);
      return;
    }
    if (camera.zoom >= 17) {
      const reach = 0.0004;
      final box = GeoBoundsInfo(
        south: cluster.latitude - reach,
        west: cluster.longitude - reach,
        north: cluster.latitude + reach,
        east: cluster.longitude + reach,
      );
      final here = await app.geoPhotosIn(view: box, limit: 500);
      if (here.isNotEmpty && mounted) _open(here, here.first);
      return;
    }
    _controller.move(LatLng(cluster.latitude, cluster.longitude), (camera.zoom + 2).clamp(0, 19));
  }

  Future<void> _index() async {
    final app = model.app;
    if (app == null) return;
    setState(() => _indexing = true);
    try {
      final found = (await app.indexLocations()).toInt();
      model.session.showToast(
        found == 0 ? 'Done: none of those photos has a location.' : 'Found locations for $found photos.',
      );
      await _recount();
    } catch (e) {
      model.session.showToast("Couldn't index locations: ${SessionModel.describe(e)}");
    } finally {
      if (!_disposed) setState(() => _indexing = false);
    }
  }

  void _moved(MapCamera camera) {
    _camera = camera;
    _refresh();
  }

  Future<void> _refresh({bool force = false}) async {
    final app = model.app;
    final camera = _camera;
    if (app == null || camera == null) return;
    final visible = _bounds(camera);
    final level = await app.geoLevelFor(zoom: camera.zoom);
    _stripTimer?.cancel();
    _stripTimer = Timer(const Duration(milliseconds: 500), () async {
      final found = await app.geoPhotosIn(view: visible, limit: 60);
      if (_disposed) return;
      final same =
          found.length == _strip.length &&
          found.firstOrNull?.key == _strip.firstOrNull?.key &&
          found.lastOrNull?.key == _strip.lastOrNull?.key;
      if (!same) setState(() => _strip = found);
    });
    final safe = _safe;
    if (!force && level == _pushedLevel && safe != null && _containsBounds(safe, visible)) return;
    final mine = ++_generation;
    _pushedLevel = level;
    _safe = _expanded(visible, 0.25);
    final found = await app.geoClusters(view: _expanded(visible, 0.5), zoom: camera.zoom, limit: 400);
    if (_disposed || mine != _generation) return;
    setState(() => _clusters = found);
  }

  @override
  Widget build(BuildContext context) {
    final body = switch (_accepted) {
      null => const SizedBox.shrink(),
      false => _notice(),
      true => _map(),
    };
    if (widget.fullBleed)
      return ColoredBox(
        color: AppColors.void_,
        child: _accepted == true ? body : SafeArea(child: body),
      );
    return AppScreen(
      header: AppHeader(title: 'Map', onBack: Navigator.of(context).canPop() ? AppHeader.popOf(context) : null),
      body: body,
    );
  }

  Widget _notice() => Center(
    child: ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 420),
      child: Padding(
        padding: const EdgeInsets.all(32),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            AppIcon(AppIconType.shieldCheck, size: 28, color: AppColors.cipher),
            const SizedBox(height: 14),
            Text('The map uses OpenStreetMap', style: AppText.heading()),
            const SizedBox(height: 14),
            Text(
              "To draw the map, OpenStreetMap's tile service can tell which area you are viewing. It can't see where your photos are: their positions are drawn on this device only, from data that stays encrypted everywhere else.",
              textAlign: TextAlign.center,
              style: AppText.body(color: AppColors.inkDim),
            ),
            const SizedBox(height: 14),
            PillButton(label: 'Show the map', onPressed: _accept),
          ],
        ),
      ),
    ),
  );

  Widget _map() {
    if (!_counted) return const SizedBox.shrink();
    return Column(
      children: [
        Expanded(
          child: Stack(
            children: [
              if (_located == 0)
                const MessageState('No locations yet', icon: AppIconType.mapPin)
              else
                Positioned.fill(child: _flutterMap()),
              if (_unindexed > 0)
                Positioned(
                  left: 16,
                  right: 16,
                  top: 8 + (widget.fullBleed ? MediaQuery.paddingOf(context).top : 0),
                  child: _indexBanner(),
                ),
            ],
          ),
        ),
        if (_located > 0 && !widget.fullBleed) _stripView(),
      ],
    );
  }

  Widget _flutterMap() {
    final extent = _extent;
    return FlutterMap(
      mapController: _controller,
      options: MapOptions(
        initialCameraFit: extent == null
            ? null
            : CameraFit.bounds(
                bounds: LatLngBounds(LatLng(extent.south, extent.west), LatLng(extent.north, extent.east)),
                padding: const EdgeInsets.all(48),
              ),
        minZoom: 1,
        maxZoom: 19,
        onMapReady: () => _moved(_controller.camera),
        onPositionChanged: (camera, _) => _moved(camera),
      ),
      children: [
        TileLayer(
          urlTemplate: 'https://tile.openstreetmap.org/{z}/{x}/{y}.png',
          userAgentPackageName: 'com.bunkerli.photos',
        ),
        MarkerLayer(
          markers: [
            for (final c in _clusters)
              Marker(
                key: ValueKey('${c.cover.key}#${c.count}'),
                point: LatLng(c.latitude, c.longitude),
                width: 56,
                height: 56,
                child: _ClusterMarker(model: model, cluster: c, onTap: () => _tapped(c)),
              ),
          ],
        ),
      ],
    );
  }

  Widget _indexBanner() => Align(
    alignment: Alignment.centerLeft,
    child: Container(
      constraints: const BoxConstraints(maxWidth: 480),
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: AppColors.raised,
        borderRadius: BorderRadius.circular(AppRadius.m),
        border: Border.all(color: AppColors.hairlineStrong),
      ),
      child: Row(
        children: [
          Expanded(
            child: Text(
              _indexing ? 'Reading locations…' : "$_unindexed photos haven't been checked for a location",
              style: AppText.body(),
            ),
          ),
          if (!_indexing)
            GestureDetector(
              onTap: _index,
              child: Text('Index locations', style: AppText.body(color: AppColors.cipher)),
            ),
        ],
      ),
    ),
  );

  Widget _stripView() {
    final app = model.app;
    return SizedBox(
      height: _stripSide + 16,
      child: app == null
          ? null
          : ListView.separated(
              scrollDirection: Axis.horizontal,
              padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
              itemCount: _strip.length,
              separatorBuilder: (_, _) => const SizedBox(width: 4),
              itemBuilder: (context, i) {
                final photo = _strip[i];
                return GestureDetector(
                  onTap: () => _open(_strip, photo),
                  child: ClipRRect(
                    borderRadius: BorderRadius.circular(AppRadius.s),
                    child: SizedBox.square(
                      dimension: _stripSide,
                      child: KeyThumb(key: ValueKey(photo.key), app: app, photo: photo),
                    ),
                  ),
                );
              },
            ),
    );
  }
}

/// A group of photos on the map: its cover in a circle and, for more than one, the count.
class _ClusterMarker extends StatelessWidget {
  const _ClusterMarker({required this.model, required this.cluster, required this.onTap});

  final PhotosModel model;
  final GeoClusterInfo cluster;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final app = model.app;
    final count = cluster.count.toInt();
    return Semantics(
      identifier: 'map.cluster',
      button: true,
      label: count == 1 ? '1 photo' : '$count photos',
      excludeSemantics: true,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onTap,
        child: Stack(
          clipBehavior: Clip.none,
          children: [
            Positioned.fill(
              child: Container(
                padding: const EdgeInsets.all(2),
                decoration: const BoxDecoration(color: Color(0xFFFFFFFF), shape: BoxShape.circle),
                child: ClipOval(
                  child: app == null
                      ? ColoredBox(color: AppColors.sunken)
                      : KeyThumb(key: ValueKey(cluster.cover.key), app: app, photo: cluster.cover),
                ),
              ),
            ),
            if (count > 1)
              Positioned(
                right: -4,
                top: -4,
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                  decoration: BoxDecoration(color: AppColors.cipher, borderRadius: BorderRadius.circular(10)),
                  child: Text('$count', style: AppText.caption(color: const Color(0xFFFFFFFF))),
                ),
              ),
          ],
        ),
      ),
    );
  }
}
