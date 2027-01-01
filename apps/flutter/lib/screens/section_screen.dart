import 'package:flutter/widgets.dart';

import '../src/rust/api/bunkerli.dart';
import '../app/backup_model.dart';
import '../app/photos_model.dart';
import '../grid/timeline_grid.dart';
import '../theme/app_route.dart';
import '../viewer/photo_viewer.dart';
import '../widgets/first_catch_up.dart';
import '../widgets/sheets.dart';
import '../widgets/zoom_row.dart';
import '../widgets/app_header.dart';
import '../widgets/adaptive_tab_bar.dart';
import '../widgets/app_screen.dart';
import '../widgets/clean_up_notice.dart';
import '../widgets/header_search.dart';
import '../widgets/mac_icon_button.dart';
import '../theme/app_icons.dart';
import '../theme/app_platform.dart';
import '../widgets/message_state.dart';
import '../widgets/phone_tab_shell.dart';
import '../widgets/photo_selection.dart';
import 'album_screen.dart';
import 'albums_screen.dart';
import 'deleted_screen.dart';
import 'duplicates_screen.dart';
import 'map_screen.dart';
import 'people_screen.dart';
import 'search_results.dart';
import 'trips_screen.dart';

/// One section of the open library: the timeline, albums, map, trips, people, duplicates or
/// deleted photos.
class SectionScreen extends StatefulWidget {
  const SectionScreen({super.key, required this.model, required this.section});

  final PhotosModel model;
  final PhotoSection section;

  @override
  State<SectionScreen> createState() => _SectionScreenState();
}

class _SectionScreenState extends State<SectionScreen> {
  final _title = ValueNotifier('');
  final _query = TextEditingController();
  final _queryFocus = FocusNode();
  bool _searching = false;

  PhotosModel get model => widget.model;
  bool get _favourites => widget.section == PhotoSection.favorites;

  @override
  void initState() {
    super.initState();
    if (widget.section.isTimeline) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) model.showFavourites(_favourites);
      });
    }
  }

  @override
  void dispose() {
    if (_favourites) model.showFavourites(false);
    _title.dispose();
    _query.dispose();
    _queryFocus.dispose();
    super.dispose();
  }

  void _openSearch() {
    model.clearSelection();
    setState(() => _searching = true);
    if (AppPlatform.isDesktop) WidgetsBinding.instance.addPostFrameCallback((_) => _queryFocus.requestFocus());
  }

  void _closeSearch() {
    _query.clear();
    setState(() => _searching = false);
  }

  List<Widget> _searchAction() => [
    if (widget.section == PhotoSection.library_ && model.search.enabled)
      HeaderIconAction(icon: AppIconType.search, label: 'Search', onTap: _openSearch),
    ...zoomActions(
      model,
      GridKind.timeline,
      actions: AppPlatform.isDesktop
          ? null
          : () => [
              SheetAction(key: 'group', label: 'Group by date', icon: AppIconType.clock, selected: model.groupByDate),
            ],
      onSelected: (key) {
        if (key == 'group') model.setGroupByDate(!model.groupByDate);
      },
    ),
  ];

  String get _name => widget.section == PhotoSection.library_
      ? model.currentLibrary?.navLabel ?? widget.section.label
      : widget.section.label;

  @override
  Widget build(BuildContext context) => switch (widget.section) {
    PhotoSection.deleted => _screen(context),
    _ => FirstCatchUp(session: model.session, title: _name, child: _screen(context)),
  };

  Widget _screen(BuildContext context) {
    if (widget.section == PhotoSection.albums) {
      return AlbumsScreen(
        model: model,
        onOpen: (name) => Navigator.of(context).push(
          AppRoute(
            builder: (_) => AlbumScreen(model: model, album: name),
          ),
        ),
      );
    }
    if (widget.section == PhotoSection.deleted) return DeletedScreen(model: model);
    if (widget.section == PhotoSection.trips) return TripsScreen(model: model);
    if (widget.section == PhotoSection.duplicates) return DuplicatesScreen(model: model);
    if (widget.section == PhotoSection.people) return PeopleScreen(model: model);
    if (widget.section == PhotoSection.map) {
      return MapScreen(
        model: model,
        fullBleed: PhoneTabShell.maybeOf(context) != null && !Navigator.of(context).canPop(),
      );
    }
    if (!widget.section.isTimeline) {
      return AppScreen(
        header: AppHeader(title: widget.section.label),
        body: MessageState('${widget.section.label} is not built yet'),
      );
    }
    if (_searching && model.search.enabled) {
      return PopScope(
        canPop: false,
        onPopInvokedWithResult: (didPop, _) {
          if (!didPop) _closeSearch();
        },
        child: ListenableBuilder(
          listenable: _query,
          builder: (context, _) => SearchResults(
            model: model,
            query: _query.text,
            header: AppHeader(
              onBack: _closeSearch,
              backOnDesktop: true,
              leftComponent: HeaderSearch(
                controller: _query,
                focusNode: _queryFocus,
                label: 'Search photos',
                testId: 'search.field',
                onChanged: (_) {},
              ),
            ),
          ),
        ),
      );
    }
    return AppScreen(
      header: ListenableBuilder(
        listenable: Listenable.merge([_title, model.selection, model.search, model]),
        builder: (context, _) => AppHeader(
          title: _title.value.isEmpty ? _name : _title.value,
          selectionContext: photoSelectionContext(context, model),
          baseContextActions: _searchAction(),
        ),
      ),
      body: Stack(
        children: [
          Positioned.fill(child: _grid()),
          if (widget.section == PhotoSection.library_ && BackupModel.supported)
            Positioned(
              left: 0,
              right: 0,
              bottom: AdaptiveTabBar.extentOf(context),
              child: ListenableBuilder(
                listenable: model.selection,
                builder: (context, _) => model.selecting ? const SizedBox.shrink() : CleanUpNotice(model: model),
              ),
            ),
        ],
      ),
    );
  }

  Widget _grid() => ListenableBuilder(
    listenable: model,
    builder: (context, _) => model.favouritesOnly != _favourites
        ? const SizedBox.shrink()
        : model.count == 0
        ? MessageState(
            _favourites ? 'No favorites yet' : 'Nothing here yet',
            icon: _favourites ? AppIconType.star : AppIconType.image,
          )
        : TimelineGrid(
            model: model,
            visibleTitle: _title,
            onOpen: (index, photo) {
              model.openPhoto(index, photo.key);
              Navigator.of(context, rootNavigator: true).push(AppRoute(builder: (_) => PhotoViewer(model: model)));
            },
          ),
  );
}
