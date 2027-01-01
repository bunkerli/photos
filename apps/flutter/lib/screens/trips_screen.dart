import 'dart:math' as math;

import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../grid/key_thumb.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_route.dart';
import '../theme/app_text.dart';
import '../widgets/zoom_row.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/app_scrollbar.dart';
import '../widgets/message_state.dart';
import '../widgets/phone_tab_shell.dart';
import 'photo_list_screen.dart';

const _tileExtent = 170.0;
const _columnGap = 12.0;
const _rowGap = 16.0;

String _photoCount(int n) => n == 1 ? '1 photo' : '$n photos';

/// The Trips section: the trips found from where the photos were taken, newest first, a group
/// for each year. A trip opens to its photos ([TripScreen]).
class TripsScreen extends StatefulWidget {
  const TripsScreen({super.key, required this.model});

  final PhotosModel model;

  @override
  State<TripsScreen> createState() => _TripsScreenState();
}

class _TripsScreenState extends State<TripsScreen> {
  List<TripInfo>? _trips;
  int _readVersion = -1;

  PhotosModel get model => widget.model;

  @override
  void initState() {
    super.initState();
    model.addListener(_load);
    _load();
  }

  @override
  void dispose() {
    model.removeListener(_load);
    super.dispose();
  }

  Future<void> _load() async {
    final app = model.app;
    final version = model.version;
    if (app == null || version == _readVersion) return;
    _readVersion = version;
    List<TripInfo> trips;
    try {
      trips = await app.trips();
    } catch (_) {
      trips = _trips ?? const [];
    }
    if (!mounted || version != _readVersion) return;
    setState(() => _trips = trips);
  }

  List<(int, List<TripInfo>)> _years(List<TripInfo> trips) {
    final out = <(int, List<TripInfo>)>[];
    for (final trip in trips) {
      if (out.isNotEmpty && out.last.$1 == trip.year.toInt()) {
        out.last.$2.add(trip);
      } else {
        out.add((trip.year.toInt(), [trip]));
      }
    }
    return out;
  }

  void _open(TripInfo trip) => Navigator.of(context).push(
    AppRoute(
      builder: (_) => TripScreen(model: model, trip: trip),
    ),
  );

  @override
  Widget build(BuildContext context) {
    final trips = _trips;
    return AppScreen(
      header: AppHeader(
        title: 'Trips',
        baseContextActions: trips?.isNotEmpty == true ? zoomActions(model, GridKind.trips) : const [],
      ),
      body: trips == null
          ? const SizedBox.shrink()
          : trips.isEmpty
          ? const MessageState('No trips yet', icon: AppIconType.trip)
          : LayoutBuilder(builder: (context, constraints) => _grid(context, trips, constraints.maxWidth)),
    );
  }

  Widget _grid(BuildContext context, List<TripInfo> trips, double outer) {
    final width = outer - AppSpacing.lg * 2;
    final columns = math.max(
      1,
      model.columns(GridKind.trips, ((width + _columnGap) / (_tileExtent + _columnGap)).floor()),
    );
    final side = (width - _columnGap * (columns - 1)) / columns;
    final years = _years(trips);
    return AppScrollbar(
      builder: (controller) => ListView.builder(
        controller: controller,
        padding: EdgeInsets.fromLTRB(
          AppSpacing.lg,
          AppSpacing.md,
          AppSpacing.lg,
          PhoneTabShell.roomBelow(context, other: AppSpacing.xxl),
        ),
        itemCount: years.length,
        itemBuilder: (context, i) {
          final (year, list) = years[i];
          return Padding(
            padding: EdgeInsets.only(top: i == 0 ? 0 : AppSpacing.xxl),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Padding(
                  padding: const EdgeInsets.only(left: AppSpacing.xs, bottom: AppSpacing.sm),
                  child: Text('$year', style: AppText.heading()),
                ),
                Wrap(
                  spacing: _columnGap,
                  runSpacing: _rowGap,
                  children: [
                    for (final trip in list)
                      SizedBox(
                        width: side,
                        child: _TripTile(model: model, trip: trip, side: side, onOpen: () => _open(trip)),
                      ),
                  ],
                ),
              ],
            ),
          );
        },
      ),
    );
  }
}

/// A trip as a tile: its cover in a rounded square, the title and dates under it.
class _TripTile extends StatelessWidget {
  const _TripTile({required this.model, required this.trip, required this.side, required this.onOpen});

  final PhotosModel model;
  final TripInfo trip;
  final double side;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final cover = trip.cover;
    final app = model.app;
    return Semantics(
      identifier: 'trips.trip',
      button: true,
      container: true,
      label: '${trip.title}, ${trip.dates}, ${_photoCount(trip.photos.toInt())}',
      excludeSemantics: true,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onOpen,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(AppRadius.m),
              child: SizedBox.square(
                dimension: side,
                child: ColoredBox(
                  color: AppColors.sunken,
                  child: cover == null || app == null
                      ? Center(child: AppIcon(AppIconType.trip, size: 28, color: AppColors.inkFaint))
                      : KeyThumb(key: ValueKey(cover.key), app: app, photo: cover),
                ),
              ),
            ),
            Padding(
              padding: const EdgeInsets.only(top: AppSpacing.sm),
              child: Text(trip.title, style: AppText.row(), maxLines: 1, overflow: TextOverflow.ellipsis),
            ),
            Text(
              '${trip.dates}  ·  ${_photoCount(trip.photos.toInt())}',
              style: AppText.data(color: AppColors.inkFaint),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
          ],
        ),
      ),
    );
  }
}

/// One trip's photos, in the order the library shows them.
class TripScreen extends StatefulWidget {
  const TripScreen({super.key, required this.model, required this.trip});

  final PhotosModel model;
  final TripInfo trip;

  @override
  State<TripScreen> createState() => _TripScreenState();
}

class _TripScreenState extends State<TripScreen> {
  List<PhotoInfo> _photos = const [];
  bool _loaded = false;
  int _readVersion = -1;

  PhotosModel get model => widget.model;

  @override
  void initState() {
    super.initState();
    model.addListener(_load);
    _load();
  }

  @override
  void dispose() {
    model.removeListener(_load);
    super.dispose();
  }

  Future<void> _load() async {
    final app = model.app;
    final version = model.version;
    if (app == null || version == _readVersion) return;
    _readVersion = version;
    final photos = await app.tripPhotos(firstDay: widget.trip.firstDay, lastDay: widget.trip.lastDay);
    if (!mounted || version != _readVersion) return;
    setState(() {
      _photos = photos;
      _loaded = true;
    });
  }

  @override
  Widget build(BuildContext context) => PhotoListScreen(
    model: model,
    photos: _photos,
    loaded: _loaded,
    empty: 'No photos on these days',
    header: AppHeader(
      title: widget.trip.title,
      secondaryText: '${widget.trip.dates}  ·  ${_photoCount(_photos.length)}',
      onBack: AppHeader.popOf(context),
    ),
  );
}
