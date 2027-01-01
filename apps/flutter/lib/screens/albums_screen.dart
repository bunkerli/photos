import 'dart:math' as math;

import 'package:flutter/widgets.dart';

import '../app/album_entries.dart';
import '../app/photos_model.dart';
import '../app/vault_lifecycle.dart';
import '../grid/key_thumb.dart';
import '../models/selection.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_platform.dart';
import '../theme/app_text.dart';
import '../theme/patterns.dart';
import '../widgets/zoom_row.dart';
import '../widgets/anchored_menu.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/app_scrollbar.dart';
import '../widgets/mac_icon_button.dart';
import '../widgets/message_state.dart';
import '../widgets/select_mark.dart';
import '../widgets/selectable_grid.dart';
import '../widgets/sheets.dart';
import 'shared_links_screen.dart';

const _tileExtent = 170.0;
const _tileGap = 2.0;
const _labelExtent = 56.0;
const _rowArt = 52.0;

/// The album list: tiles (a mosaic of up to four photos over the name and count) or rows, sorted
/// as chosen. What is read of each album fills in while the list is on screen.
class AlbumsScreen extends StatefulWidget {
  const AlbumsScreen({super.key, required this.model, required this.onOpen});

  final PhotosModel model;
  final ValueChanged<String> onOpen;

  @override
  State<AlbumsScreen> createState() => _AlbumsScreenState();
}

class _AlbumsScreenState extends State<AlbumsScreen> {
  final _selection = SelectionController();
  int _loadedFor = -1;
  bool _gone = false;

  PhotosModel get model => widget.model;

  @override
  void initState() {
    super.initState();
    model.addListener(_changed);
    _changed();
  }

  @override
  void dispose() {
    _gone = true;
    model.removeListener(_changed);
    _selection.dispose();
    super.dispose();
  }

  void _changed() {
    if (model.version == _loadedFor || model.app == null) return;
    _loadedFor = model.version;
    final names = {for (final a in model.albums) a.name};
    _selection.retainWhere(names.contains);
    model.loadAlbumPreviews(() => _gone || _loadedFor != model.version);
  }

  Future<void> _newAlbum() async {
    final name = await showTextPromptDialog(context, title: 'New album', confirmLabel: 'Create');
    if (name == null) return;
    if (name.contains('/')) {
      model.session.showToast('An album name can\'t contain "/".');
      return;
    }
    await model.runEdit("Couldn't make the album", (a) => a.createAlbum(name: name));
  }

  Future<void> _rename(String name) async {
    final next = await showTextPromptDialog(context, title: 'Rename album', confirmLabel: 'Rename', initialValue: name);
    if (next == null) return;
    final ok = await model.runEdit("Couldn't rename", (a) async {
      await a.renameAlbum(name: name, newName: next);
      return true;
    });
    if (ok == true) _selection.clear();
  }

  Future<void> _delete(List<String> names) async {
    final ok = await showConfirmDialog(
      context,
      title: names.length == 1 ? 'Delete "${names.first}"?' : 'Delete ${names.length} albums?',
      message: 'The photos stay in your library; only the albums are removed.',
      confirmLabel: 'Delete',
      destructive: true,
    );
    if (!ok) return;
    for (final name in names) {
      await model.runEdit("Couldn't delete", (a) => a.deleteAlbum(name: name));
    }
    _selection.clear();
  }

  List<SheetAction> _sortActions() => [
    for (final sort in ['latestPhoto', 'name', 'count'])
      for (final ascending in [sort == 'name', sort != 'name'])
        SheetAction(
          key: '$sort:$ascending',
          label: albumSortLabel(sort, ascending),
          icon: ascending ? AppIconType.arrowUp : AppIconType.arrowDown,
          selected: model.albumSort.sort == sort && model.albumSort.ascending == ascending,
        ),
  ];

  List<SheetAction> _displayActions() => [
    SheetAction(key: 'tiles', label: 'Show as tiles', icon: AppIconType.grid, selected: model.albumLayout == 'tiles'),
    SheetAction(key: 'list', label: 'Show as list', icon: AppIconType.list, selected: model.albumLayout == 'list'),
  ];

  void _sortChosen(String key) {
    final parts = key.split(':');
    model.setAlbumSort(parts[0], parts[1] == 'true');
  }

  Widget _menu(
    String label,
    AppIconType icon,
    List<SheetAction> Function() actions,
    ValueChanged<String> chosen, {
    Widget? header,
  }) => ActionMenuButton(
    semanticLabel: label,
    header: header,
    actions: actions,
    onSelected: chosen,
    builder: (context, open) => HeaderIconAction(icon: icon, label: label, onTap: open),
  );

  List<Widget> _headerActions() {
    final has = model.albums.isNotEmpty;
    if (AppPlatform.isDesktop) {
      return [
        if (has) _menu('Sort albums', AppIconType.sort, _sortActions, _sortChosen),
        if (has)
          _menu(
            'Display',
            model.albumLayout == 'list' ? AppIconType.list : AppIconType.grid,
            _displayActions,
            model.setAlbumLayout,
          ),
        HeaderIconAction(icon: AppIconType.plus, label: 'New album', onTap: _newAlbum),
      ];
    }
    return [
      _menu(
        'More',
        AppIconType.more,
        () => [
          if (has) ..._sortActions(),
          if (has)
            for (final (i, a) in _displayActions().indexed)
              SheetAction(key: a.key, label: a.label, icon: a.icon, selected: a.selected, separatorBefore: i == 0),
          if (has)
            const SheetAction(key: 'select', label: 'Select albums', icon: AppIconType.check, separatorBefore: true),
          SheetAction(key: 'new', label: 'New album', icon: AppIconType.plus, separatorBefore: has),
        ],
        (key) {
          if (key == 'new') {
            _newAlbum();
          } else if (key == 'select') {
            final first = model.albumEntries?.firstOrNull?.name ?? model.albums.firstOrNull?.name;
            if (first != null) _selection.toggle(first);
          } else if (key == 'tiles' || key == 'list') {
            model.setAlbumLayout(key);
          } else {
            _sortChosen(key);
          }
        },
        header: has && model.albumLayout == 'tiles' ? ZoomRow(model: model, grid: GridKind.albums) : null,
      ),
    ];
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: Listenable.merge([model, _selection]),
    builder: (context, _) {
      final entries = model.albumEntries ?? const <AlbumEntry>[];
      final n = _selection.length;
      final all = model.albums.length;
      return AppScreen(
        header: AppHeader(
          title: 'Albums',
          baseContextActions: _headerActions(),
          selectionContext: n == 0
              ? null
              : SelectionContext(
                  onCancel: _selection.clear,
                  count: n,
                  noun: 'album',
                  pluralNoun: 'albums',
                  allSelected: n >= all,
                  onSelectAll: () =>
                      n >= all ? _selection.clear() : _selection.selectAll([for (final a in model.albums) a.name]),
                  contextActions: [
                    if (n == 1) const SheetAction(key: 'rename', label: 'Rename', icon: AppIconType.pencil),
                    const SheetAction(key: 'link', label: 'Share link', icon: AppIconType.share),
                    for (final target in model.moveTargets)
                      SheetAction(
                        key: 'move:${target.id}',
                        label: 'Move to ${target.navLabel}',
                        icon: target.name == 'Archived'
                            ? AppIconType.archive
                            : (target.isHidden ? AppIconType.lock : AppIconType.image),
                      ),
                    const SheetAction(key: 'delete', label: 'Delete', icon: AppIconType.trash, destructive: true),
                  ],
                  onAction: (key) {
                    final names = _selection.selected.toList();
                    if (key == 'rename') _rename(names.first);
                    if (key == 'delete') _delete(names);
                    if (key == 'link') _shareLink(names);
                    if (key.startsWith('move:')) _move(names, key.substring(5));
                  },
                ),
        ),
        body: model.phase == VaultPhase.ready && model.albums.isEmpty
            ? const MessageState('No albums yet', icon: AppIconType.album)
            : entries.isEmpty
            ? const SizedBox.shrink()
            : model.albumLayout == 'list'
            ? _list(entries)
            : _tiles(entries),
      );
    },
  );

  Future<void> _shareLink(List<String> names) async {
    final app = model.app;
    if (app == null) return;
    await showShareLinkDialog(
      context,
      target: ShareTargetInfo.albums(names: names),
      defaultTitle: names.length == 1 ? names.first : '${names.length} albums',
      create: (request, ticket) => app.sharedLinkCreate(request: request, ticket: ticket),
    );
    _selection.clear();
  }

  Future<void> _move(List<String> names, String id) async {
    final target = model.moveTargets.where((t) => t.id == id).firstOrNull;
    if (target == null) return;
    final moved = await model.runEdit("Couldn't move", (a) async {
      await a.moveAlbumsToLibrary(names: names, target: target.id);
      return true;
    });
    if (moved == null) return;
    model.session.showToast('Moved ${names.length == 1 ? '1 album' : '${names.length} albums'} to ${target.navLabel}');
    _selection.clear();
  }

  Widget _item(String name, Widget child) => SelectableItem(id: name, onOpen: () => widget.onOpen(name), child: child);

  Widget _selectable(List<AlbumEntry> entries, Widget child) =>
      SelectableGrid(selection: _selection, ordered: () => [for (final e in entries) e.name], child: child);

  Widget _mark(String name) => Semantics(
    selected: _selection.contains(name),
    label: name,
    child: SelectMark(selected: _selection.contains(name)),
  );

  Widget _tiles(List<AlbumEntry> entries) => LayoutBuilder(
    builder: (context, constraints) {
      final edge = AppSpacing.lg;
      final base = math.max(2, ((constraints.maxWidth - edge * 2) / _tileExtent).floor());
      final columns = model.columns(GridKind.albums, base);
      final side = (constraints.maxWidth - edge * 2 - AppSpacing.md * (columns - 1)) / columns;
      return AppScrollbar(
        builder: (controller) => _selectable(
          entries,
          GridView.builder(
            controller: controller,
            padding: const EdgeInsets.fromLTRB(AppSpacing.lg, AppSpacing.lg, AppSpacing.lg, AppSpacing.xxl),
            gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
              crossAxisCount: columns,
              crossAxisSpacing: AppSpacing.md,
              mainAxisSpacing: AppSpacing.lg,
              mainAxisExtent: side + _labelExtent,
            ),
            itemCount: entries.length,
            itemBuilder: (context, i) {
              final e = entries[i];
              return _item(
                e.name,
                Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    SizedBox.square(
                      dimension: side,
                      child: ClipRRect(
                        borderRadius: BorderRadius.circular(AppRadius.m),
                        child: Stack(
                          fit: StackFit.expand,
                          children: [
                            _Mosaic(app: model.app!, preview: e.preview),
                            if (_selection.isActive)
                              Positioned(top: AppSpacing.sm, right: AppSpacing.sm, child: _mark(e.name)),
                          ],
                        ),
                      ),
                    ),
                    const SizedBox(height: AppSpacing.sm),
                    _AlbumLabel(entry: e),
                  ],
                ),
              );
            },
          ),
        ),
      );
    },
  );

  Widget _list(List<AlbumEntry> entries) => AppScrollbar(
    builder: (controller) => _selectable(
      entries,
      ListView.builder(
        controller: controller,
        padding: const EdgeInsets.only(top: AppSpacing.lg, bottom: AppSpacing.xxl),
        itemCount: entries.length,
        itemBuilder: (context, i) {
          final e = entries[i];
          final cover = e.preview?.covers.firstOrNull;
          return _item(
            e.name,
            Container(
              padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.md),
              decoration: BoxDecoration(
                border: i == entries.length - 1 ? null : Border(bottom: BorderSide(color: AppColors.hairline)),
              ),
              child: Row(
                children: [
                  SizedBox.square(
                    dimension: _rowArt,
                    child: ClipRRect(
                      borderRadius: BorderRadius.circular(AppRadius.m),
                      child: cover == null
                          ? _Placeholder(loading: e.preview == null)
                          : KeyThumb(key: ValueKey(cover.key), app: model.app!, photo: cover),
                    ),
                  ),
                  const SizedBox(width: AppSpacing.md),
                  Expanded(child: _AlbumLabel(entry: e)),
                  if (_selection.isActive)
                    _mark(e.name)
                  else
                    AppIcon(AppIconType.chevronRight, size: 18, color: AppColors.inkFaint),
                ],
              ),
            ),
          );
        },
      ),
    ),
  );
}

class _AlbumLabel extends StatelessWidget {
  const _AlbumLabel({required this.entry});

  final AlbumEntry entry;

  @override
  Widget build(BuildContext context) {
    final count = entry.shownCount;
    final countLabel = count == null ? null : (count == 1 ? '1 item' : '$count items');
    return Semantics(
      container: true,
      button: true,
      label: [entry.name, ?countLabel].join('\n'),
      excludeSemantics: true,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(entry.name, maxLines: 1, overflow: TextOverflow.ellipsis, style: AppText.row()),
          if (countLabel != null) Text(countLabel, style: AppText.data(color: AppColors.inkFaint)),
        ],
      ),
    );
  }
}

/// Up to four photos filling a square: one whole, two side by side, one tall beside two, or a
/// two-by-two.
class _Mosaic extends StatelessWidget {
  const _Mosaic({required this.app, required this.preview});

  final PhotosApp app;
  final AlbumPreviewInfo? preview;

  @override
  Widget build(BuildContext context) {
    final covers = preview?.covers;
    if (covers == null || covers.isEmpty) return _Placeholder(loading: covers == null);
    Widget cell(int i) => KeyThumb(key: ValueKey(covers[i].key), app: app, photo: covers[i]);
    Widget across(List<Widget> cells) => Row(
      children: [
        for (final (i, c) in cells.indexed) ...[if (i > 0) const SizedBox(width: _tileGap), Expanded(child: c)],
      ],
    );
    Widget down(List<Widget> cells) => Column(
      children: [
        for (final (i, c) in cells.indexed) ...[if (i > 0) const SizedBox(height: _tileGap), Expanded(child: c)],
      ],
    );
    return switch (covers.length) {
      1 => cell(0),
      2 => across([cell(0), cell(1)]),
      3 => across([
        cell(0),
        down([cell(1), cell(2)]),
      ]),
      _ => down([
        across([cell(0), cell(1)]),
        across([cell(2), cell(3)]),
      ]),
    };
  }
}

class _Placeholder extends StatelessWidget {
  const _Placeholder({required this.loading});

  final bool loading;

  @override
  Widget build(BuildContext context) => ColoredBox(
    color: AppColors.sunken,
    child: loading
        ? PatternBackground(pattern: BgPattern.dots, opacity: 0.1)
        : Center(child: AppIcon(AppIconType.album, size: 28, color: AppColors.inkFaint)),
  );
}
