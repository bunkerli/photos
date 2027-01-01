import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/semantics.dart' show CustomSemanticsAction;
import 'package:flutter/services.dart' show KeyDownEvent, LogicalKeyboardKey;
import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../theme/app_platform.dart';
import 'compare_screen.dart';
import 'duplicate_review_screen.dart';
import '../grid/key_thumb.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_route.dart';
import '../theme/app_text.dart';
import '../ui/formats.dart';
import '../viewer/photo_viewer.dart';
import '../widgets/anchored_menu.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/app_scrollbar.dart';
import '../widgets/job_refresh.dart';
import '../widgets/mac_icon_button.dart';
import '../widgets/item_group.dart';
import '../widgets/message_state.dart';
import '../widgets/phone_tab_shell.dart';
import '../widgets/pill_button.dart';
import '../widgets/segmented_pill.dart';
import '../widgets/sheets.dart';

/// The three kinds of group, as the core names them ([DuplicateGroupInfo.kind]).
enum DuplicateKind {
  exact('Exact', 'No exact duplicates'),
  duplicates('Likely', 'No likely duplicates'),
  similar('Similar', 'No similar photos');

  const DuplicateKind(this.label, this.none);

  final String label;
  final String none;

  /// Exact and likely duplicates are merged into one photo; similar photos are stacked.
  bool get merges => this != similar;

  static DuplicateKind of(String kind) => values.firstWhere((k) => k.name == kind, orElse: () => duplicates);

  int count(DuplicatesTotalsInfo totals) => switch (this) {
    exact => totals.exact.groups.toInt(),
    duplicates => totals.duplicates.groups.toInt(),
    similar => totals.similar.groups.toInt(),
  };
}

String _grouped(int n) {
  final text = '$n';
  final out = StringBuffer();
  for (var i = 0; i < text.length; i++) {
    if (i > 0 && (text.length - i) % 3 == 0) out.write(',');
    out.write(text[i]);
  }
  return out.toString();
}

/// One fact under a photo of a group (`4032×3024`, `3.1 MB`, `HEIC`); [best] when no other photo
/// of the group has a better one.
class DuplicateFact {
  const DuplicateFact(this.text, this.best);

  final String text;
  final bool best;
}

int _formatRank(DuplicatePhotoFormat format) => switch (format) {
  DuplicatePhotoFormat.raw => 0,
  DuplicatePhotoFormat.heic => 1,
  DuplicatePhotoFormat.avif => 2,
  DuplicatePhotoFormat.tiff => 3,
  DuplicatePhotoFormat.png => 4,
  DuplicatePhotoFormat.jpeg => 5,
  DuplicatePhotoFormat.webp => 6,
  DuplicatePhotoFormat.gif => 7,
  DuplicatePhotoFormat.other => 8,
};

String? _formatName(DuplicatePhotoFormat format) => switch (format) {
  DuplicatePhotoFormat.raw => 'RAW',
  DuplicatePhotoFormat.heic => 'HEIC',
  DuplicatePhotoFormat.avif => 'AVIF',
  DuplicatePhotoFormat.tiff => 'TIFF',
  DuplicatePhotoFormat.png => 'PNG',
  DuplicatePhotoFormat.jpeg => 'JPEG',
  DuplicatePhotoFormat.webp => 'WebP',
  DuplicatePhotoFormat.gif => 'GIF',
  DuplicatePhotoFormat.other => null,
};

String _keeperFindingText(DuplicateFindingInfo f) => switch (f.kind) {
  DuplicateFindingKind.detailConfirmed => 'Full resolution, detail confirmed',
  DuplicateFindingKind.lessCompressed => 'Less compressed',
  DuplicateFindingKind.morePixels =>
    f.basis == DuplicateBasis.unchecked ? 'More pixels, not yet checked' : 'More pixels',
  DuplicateFindingKind.noExtraDetail => 'The larger copy adds no detail',
  DuplicateFindingKind.worseEncode => 'Cleaner than the larger copy',
  DuplicateFindingKind.liveClip => 'Has the Live Photo',
};

/// Why the core put the first photo first: its two strongest findings, or that the choice is the
/// user's (mixed) or that nothing tells the copies apart.
String? keeperReasonText(DuplicateGroupInfo group) => switch (group.verdict) {
  DuplicateVerdictKind.mixed => 'Not clear-cut: larger, but more compressed than another copy',
  DuplicateVerdictKind.noClearBest => group.kind == 'exact' ? null : 'No clear best: the copies are equivalent',
  DuplicateVerdictKind.clear =>
    group.keeperFindings.isEmpty ? null : group.keeperFindings.take(2).map(_keeperFindingText).join(' · '),
};

/// What a merge would give the photo kept (`Adds location, 2 albums`), none when nothing.
String? mergeAddsText(DuplicateMergePreview preview) {
  final parts = <String>[];
  final n = preview.people.toInt();
  final people = n == 1 ? '1 person' : '$n people';
  for (final field in preview.fields) {
    parts.add(switch (field) {
      DuplicateMergeField.date => 'date',
      DuplicateMergeField.location => 'location',
      DuplicateMergeField.caption => 'caption',
      DuplicateMergeField.keywords => 'keywords',
      DuplicateMergeField.people => n > 0 ? people : 'people',
      DuplicateMergeField.camera => 'camera details',
      DuplicateMergeField.rating => 'rating',
      DuplicateMergeField.originalName => 'original name',
      DuplicateMergeField.stack => 'stack',
    });
  }
  if (n > 0 && !preview.fields.contains(DuplicateMergeField.people)) parts.add(people);
  if (preview.albums.isNotEmpty) parts.add(preview.albums.length == 1 ? '1 album' : '${preview.albums.length} albums');
  if (preview.favorite) parts.add('favorite');
  if (preview.liveClip) parts.add('live clip');
  return parts.isEmpty ? null : 'Adds ${parts.join(', ')}';
}

/// A group as the screen shows it: the core's group, and for each photo (by key) only the facts
/// that differ within the group.
class DuplicateGroupRow {
  DuplicateGroupRow(this.group) : kind = DuplicateKind.of(group.kind), facts = _facts(group.members);

  final DuplicateGroupInfo group;
  final DuplicateKind kind;
  final Map<String, List<DuplicateFact>> facts;

  String get id => group.key;

  int freed(String keeper) => !kind.merges
      ? 0
      : group.members.fold(
          0,
          (sum, m) => sum + (m.photo.key == keeper ? 0 : (m.photo.size?.toInt() ?? 0).clamp(0, 1 << 62)),
        );

  String get title {
    final n = group.members.length;
    return kind.merges ? '$n copies' : '$n similar photos';
  }

  static Map<String, List<DuplicateFact>> _facts(List<DuplicateMemberInfo> members) {
    int? pixels(DuplicateMemberInfo m) => m.width != null && m.height != null ? m.width! * m.height! : null;
    final sizes = [for (final m in members) m.photo.size?.toInt()];
    final formats = [for (final m in members) m.format];
    final showPixels =
        {for (final m in members) m.width == null || m.height == null ? null : '${m.width}×${m.height}'}.length > 1;
    final showSizes = sizes.toSet().length > 1;
    final showFormats = formats.toSet().length > 1;
    final allPixels = members.map(pixels).whereType<int>();
    final mostPixels = allPixels.isEmpty ? null : allPixels.reduce((a, b) => a > b ? a : b);
    final allSizes = sizes.whereType<int>();
    final largest = allSizes.isEmpty ? null : allSizes.reduce((a, b) => a > b ? a : b);
    final ranks = formats.whereType<DuplicatePhotoFormat>().map(_formatRank);
    final bestRank = ranks.isEmpty ? null : ranks.reduce((a, b) => a < b ? a : b);
    final out = <String, List<DuplicateFact>>{};
    for (final (i, m) in members.indexed) {
      final line = <DuplicateFact>[];
      if (showPixels && m.width != null && m.height != null) {
        line.add(DuplicateFact('${m.width}×${m.height}', pixels(m) == mostPixels));
      }
      final size = sizes[i];
      if (showSizes && size != null) line.add(DuplicateFact(formatBytes(size), size == largest));
      final format = formats[i];
      final name = format == null ? null : _formatName(format);
      if (showFormats && format != null && name != null) line.add(DuplicateFact(name, _formatRank(format) == bestRank));
      out[m.photo.key] = line;
    }
    return out;
  }
}

/// Photos that look like the same picture: the totals, a filter by kind, and a card per group of
/// that kind. The groups, totals and scan are read again whenever the core says they changed.
class DuplicatesScreen extends StatefulWidget {
  const DuplicatesScreen({super.key, required this.model});

  final PhotosModel model;

  @override
  State<DuplicatesScreen> createState() => _DuplicatesScreenState();
}

class _DuplicatesScreenState extends State<DuplicatesScreen> {
  /// The core keeps one duplicates watch: a screen built again takes it before the old one is
  /// disposed, so only the state holding it may end it.
  static _DuplicatesScreenState? _watching;
  PhotosApp? _watched;
  List<DuplicateGroupInfo> _groups = const [];
  Map<DuplicateKind, List<DuplicateGroupRow>> _rows = const {};
  DuplicatesTotalsInfo? _totals;
  DuplicatesStatusInfo? _status;
  final _keepers = <String, String>{};
  final _acting = <String>{};
  DuplicateKind? _kind;
  final _selected = <DuplicateKind, String>{};
  bool _reading = false;
  bool _again = false;
  bool _bulk = false;
  final _revision = ValueNotifier(0);

  PhotosModel get model => widget.model;

  DuplicateGroupRow? _row(String id) {
    for (final rows in _rows.values) {
      for (final r in rows) {
        if (r.id == id) return r;
      }
    }
    return null;
  }

  @override
  void setState(VoidCallback fn) {
    super.setState(fn);
    _revision.value++;
  }

  late final _actions = DuplicateActions(
    revision: _revision,
    row: _row,
    keeper: _keeper,
    choose: _choose,
    primary: (row, keeper) => row.kind.merges ? _merge(row, keeper) : _stack(row, keeper),
  );

  void _openReview(DuplicateGroupRow row) => Navigator.of(context).push(
    AppRoute(
      builder: (_) => DuplicateReviewScreen(model: model, groupKey: row.id, actions: _actions),
    ),
  );

  void _compare(DuplicateGroupRow row) => Navigator.of(context).push(
    AppRoute(
      builder: (_) => CompareScreen(model: model, keys: [for (final m in row.group.members) m.photo.key]),
    ),
  );

  @override
  void initState() {
    super.initState();
    final app = model.app;
    if (app == null) return;
    _watched = app;
    _watching = this;
    app.watchDuplicates(
      listenerChanged: () {
        if (mounted) _reload();
      },
    );
    () async {
      try {
        await app.duplicatesRefresh();
      } catch (_) {}
      await app.duplicatesPoke();
    }();
    _reload();
  }

  @override
  void dispose() {
    if (identical(_watching, this)) {
      _watching = null;
      _watched?.unwatchDuplicates();
    }
    _revision.dispose();
    super.dispose();
  }

  Future<void> _reload() async {
    final app = model.app;
    if (app == null) return;
    if (_reading) {
      _again = true;
      return;
    }
    _reading = true;
    try {
      final groups = await app.duplicateGroups();
      final totals = await app.duplicatesTotals();
      final status = await app.duplicatesStatus();
      if (!mounted) return;
      setState(() {
        if (!_sameGroups(groups)) {
          _groups = groups;
          final rows = <DuplicateKind, List<DuplicateGroupRow>>{};
          for (final g in groups) {
            final row = DuplicateGroupRow(g);
            (rows[row.kind] ??= []).add(row);
          }
          _rows = rows;
          final keys = {for (final g in groups) g.key};
          _keepers.removeWhere((k, _) => !keys.contains(k));
        }
        _totals = totals;
        _status = status;
      });
    } catch (_) {
    } finally {
      _reading = false;
      if (_again && mounted) {
        _again = false;
        _reload();
      }
    }
  }

  bool _sameGroups(List<DuplicateGroupInfo> groups) {
    if (groups.length != _groups.length) return false;
    for (var i = 0; i < groups.length; i++) {
      if (groups[i] != _groups[i]) return false;
    }
    return true;
  }

  String _keeper(DuplicateGroupRow row) => _keepers[row.id] ?? row.group.members.firstOrNull?.photo.key ?? '';

  void _choose(String key, DuplicateGroupRow row) => setState(() {
    if (key == row.group.members.firstOrNull?.photo.key) {
      _keepers.remove(row.id);
    } else {
      _keepers[row.id] = key;
    }
  });

  Future<void> _refresh() async {
    final app = model.app;
    if (app == null) return;
    try {
      await app.duplicatesRefresh();
    } catch (_) {}
    if (mounted) _reload();
  }

  void _collapse(DuplicateGroupRow row) {
    if (!mounted) return;
    setState(() {
      _rows = {
        for (final e in _rows.entries)
          e.key: [
            for (final r in e.value)
              if (r.id != row.id) r,
          ],
      };
      _keepers.remove(row.id);
    });
  }

  void _undoToast(String text, String? token, String failure, Future<void> Function(PhotosApp, String) undo) {
    model.session.showToast(
      text,
      actionLabel: token == null ? null : 'Undo',
      action: token == null
          ? null
          : () async {
              await model.runEdit(failure, (a) => undo(a, token));
              await _refresh();
            },
    );
  }

  Future<void> _mergeExact() async {
    final exact = _rows[DuplicateKind.exact] ?? const [];
    if (exact.isEmpty) return;
    final choices = [for (final r in exact) DuplicateMergeChoice(key: r.id, keeper: _keeper(r))];
    setState(() {
      _bulk = true;
      _rows = {..._rows, DuplicateKind.exact: const []};
    });
    final outcome = await model.runEdit("Couldn't merge the duplicates", (a) => a.duplicateMergeMany(choices: choices));
    _groups = const [];
    if (outcome != null) {
      for (final key in outcome.merged) {
        _keepers.remove(key);
      }
      final n = outcome.merged.length;
      var text = n == 1 ? 'Merged 1 group' : 'Merged $n groups';
      final failed = outcome.failed.length;
      if (failed > 0) text += failed == 1 ? "; 1 couldn't be merged" : "; $failed couldn't be merged";
      _undoToast(text, outcome.undo, "Couldn't undo the merge", (a, t) => a.duplicateMergeUndo(token: t));
    }
    if (mounted) setState(() => _bulk = false);
    await _refresh();
  }

  Future<void> _act(DuplicateGroupRow row, Future<void> Function() work) async {
    if (!AppPlatform.isMobile) _advance(row);
    setState(() => _acting.add(row.id));
    await work();
    if (mounted) setState(() => _acting.remove(row.id));
  }

  Future<void> _merge(DuplicateGroupRow row, String keeper) async {
    final outcome = await model.runEdit(
      "Couldn't merge the photos",
      (a) => a.duplicateMerge(key: row.id, keeper: keeper),
    );
    if (outcome == null) return;
    _collapse(row);
    final others = row.group.members.length - 1;
    _undoToast(
      others == 1 ? 'Merged and deleted 1 other' : 'Merged and deleted $others others',
      outcome.undo,
      "Couldn't undo the merge",
      (a, t) => a.duplicateMergeUndo(token: t),
    );
    await _refresh();
  }

  Future<void> _stack(DuplicateGroupRow row, String cover) async {
    final keys = [for (final m in row.group.members) m.photo.key];
    final made = await model.runEdit("Couldn't stack the photos", (a) => a.stackPhotos(keys: keys, cover: cover));
    if (made == null) return;
    if (made <= 0) {
      model.session.showToast("Couldn't stack the photos.");
      return;
    }
    _collapse(row);
    model.session.showToast(
      'Stacked ${keys.length} photos',
      actionLabel: 'Undo',
      action: () async {
        await model.runEdit("Couldn't undo the stack", (a) => a.unstack(key: cover));
        await _refresh();
      },
    );
    await _refresh();
  }

  Future<void> _keepApart(DuplicateGroupRow row) async {
    final done = await model.runEdit("Couldn't save that", (a) async {
      await a.duplicateKeepApart(key: row.id);
      return true;
    });
    if (done == null) return;
    _collapse(row);
    _reload();
  }

  void _openPhoto(DuplicateGroupRow row, int index) {
    final keys = [for (final m in row.group.members) m.photo.key];
    model.openPhoto(index, keys[index], keys: keys);
    Navigator.of(context, rootNavigator: true).push(AppRoute(builder: (_) => PhotoViewer(model: model)));
  }

  @override
  Widget build(BuildContext context) => AppScreen(
    header: AppHeader(title: 'Duplicates', onBack: Navigator.of(context).canPop() ? AppHeader.popOf(context) : null),
    body: _content(context),
  );

  Widget _content(BuildContext context) {
    final totals = _totals;
    if (totals == null || totals.groups <= 0) {
      if (_status?.loaded == true) {
        return MessageState(
          _status?.error != null ? "Couldn't look for duplicates" : 'No duplicates',
          icon: AppIconType.compare,
        );
      }
      return const SizedBox.shrink();
    }
    final shown =
        _kind ?? DuplicateKind.values.firstWhere((k) => k.count(totals) > 0, orElse: () => DuplicateKind.exact);
    final rows = _rows[shown] ?? const <DuplicateGroupRow>[];
    if (!AppPlatform.isMobile) return _listDetail(totals, shown, rows);
    return JobRefresh(
      core: model.session.core,
      job: BackgroundJob.duplicates,
      child: AppScrollbar(
        builder: (controller) => ListView(
          controller: controller,
          physics: const AlwaysScrollableScrollPhysics(),
          padding: EdgeInsets.fromLTRB(
            AppSpacing.lg,
            AppSpacing.sm,
            AppSpacing.lg,
            PhoneTabShell.roomBelow(context, other: AppSpacing.xxxl),
          ),
          children: [
            _summary(totals),
            Padding(
              padding: const EdgeInsets.symmetric(vertical: AppSpacing.md),
              child: Align(
                alignment: Alignment.centerLeft,
                child: SegmentedPill(
                  labels: [for (final k in DuplicateKind.values) '${k.label} ${k.count(totals)}'],
                  index: DuplicateKind.values.indexOf(shown),
                  onChanged: (i) => setState(() => _kind = DuplicateKind.values[i]),
                ),
              ),
            ),
            if (shown == DuplicateKind.exact && totals.exact.groups > 0)
              Padding(
                padding: const EdgeInsets.only(bottom: AppSpacing.lg),
                child: _bulkMerge(totals),
              ),
            if (rows.isEmpty)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: AppSpacing.lg),
                child: Text(shown.none, style: AppText.data(color: AppColors.inkFaint)),
              ),
            for (final row in rows)
              Padding(
                key: ValueKey(row.id),
                padding: const EdgeInsets.only(bottom: AppSpacing.lg),
                child: AppPlatform.isMobile && row.kind != DuplicateKind.exact
                    ? _SwipeApart(
                        label: row.kind.merges ? 'Not duplicates' : 'Not similar',
                        onApart: () => _act(row, () => _keepApart(row)),
                        child: _card(row),
                      )
                    : _card(row),
              ),
          ],
        ),
      ),
    );
  }

  Widget _summary(DuplicatesTotalsInfo totals) {
    final n = totals.groups.toInt();
    final groups = n == 1 ? '1 group' : '${_grouped(n)} groups';
    final backlog = totals.backlog.toInt();
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Semantics(
          identifier: 'duplicates.summary',
          child: Text(
            totals.bytes > 0 ? '$groups · ${formatBytes(totals.bytes.toInt())} to free' : groups,
            style: AppText.row(),
          ),
        ),
        if (backlog > 0)
          Padding(
            padding: const EdgeInsets.only(top: 2),
            child: Text(
              backlog == 1 ? 'Checking 1 more photo' : 'Checking ${_grouped(backlog)} more photos',
              style: AppText.data(color: AppColors.inkFaint),
            ),
          ),
      ],
    );
  }

  Widget _bulkMerge(DuplicatesTotalsInfo totals) {
    final n = totals.exact.groups.toInt();
    final bytes = totals.exact.bytes > 0 ? ' (${formatBytes(totals.exact.bytes.toInt())})' : '';
    return Align(
      alignment: Alignment.centerLeft,
      child: PillButton(
        label: (n == 1 ? 'Merge 1 exact duplicate' : 'Merge ${_grouped(n)} exact duplicates') + bytes,
        kind: PillButtonKind.secondary,
        testId: 'duplicates.mergeAll',
        onPressed: _bulk ? null : _mergeExact,
      ),
    );
  }

  /// The desktop's groups of one kind: the filter and summary along the top, a list on the left
  /// (thumbnail, `3 copies`, what it frees) and the selected group on the right. ↑↓ group, ←→ the
  /// photo kept, ⌫ merge and delete the others, S stack, N not duplicates; after an action the
  /// next group is selected.
  Widget _listDetail(DuplicatesTotalsInfo totals, DuplicateKind kind, List<DuplicateGroupRow> rows) {
    final current = rows.where((r) => r.id == _selected[kind]).firstOrNull ?? rows.firstOrNull;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.md),
          child: Row(
            children: [
              IntrinsicWidth(
                child: SegmentedPill(
                  labels: [for (final k in DuplicateKind.values) '${k.label} ${k.count(totals)}'],
                  index: DuplicateKind.values.indexOf(kind),
                  onChanged: (i) => setState(() => _kind = DuplicateKind.values[i]),
                ),
              ),
              if (kind == DuplicateKind.exact && totals.exact.groups > 0) ...[
                const SizedBox(width: AppSpacing.lg),
                _bulkMerge(totals),
              ],
              const Spacer(),
              _summary(totals),
            ],
          ),
        ),
        Container(height: 1, color: AppColors.hairline),
        Expanded(
          child: Focus(
            autofocus: true,
            onKeyEvent: (node, event) =>
                current == null || event is! KeyDownEvent ? KeyEventResult.ignored : _key(event, rows, current),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                SizedBox(
                  width: 280,
                  child: AppScrollbar(
                    builder: (controller) => ListView(
                      controller: controller,
                      padding: const EdgeInsets.all(AppSpacing.sm),
                      children: [
                        if (rows.isEmpty)
                          Padding(
                            padding: const EdgeInsets.symmetric(vertical: AppSpacing.lg),
                            child: Text(kind.none, style: AppText.data(color: AppColors.inkFaint)),
                          ),
                        for (final row in rows)
                          Padding(
                            key: ValueKey(row.id),
                            padding: const EdgeInsets.only(bottom: 2),
                            child: _listRow(row, selected: row.id == current?.id),
                          ),
                      ],
                    ),
                  ),
                ),
                Container(width: 1, color: AppColors.hairline),
                Expanded(
                  child: current == null
                      ? const SizedBox.shrink()
                      : SingleChildScrollView(
                          key: ValueKey(current.id),
                          padding: const EdgeInsets.all(AppSpacing.lg),
                          child: Align(
                            alignment: Alignment.topCenter,
                            child: ConstrainedBox(
                              constraints: const BoxConstraints(maxWidth: 720),
                              child: _card(current),
                            ),
                          ),
                        ),
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }

  Widget _listRow(DuplicateGroupRow row, {required bool selected}) {
    final app = model.app;
    final keeper = _keeper(row);
    final member = row.group.members.where((m) => m.photo.key == keeper).firstOrNull ?? row.group.members.firstOrNull;
    final freed = row.freed(keeper);
    return Semantics(
      selected: selected,
      button: true,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: () => setState(() => _selected[row.kind] = row.id),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: AppSpacing.sm, vertical: AppSpacing.xs),
          decoration: BoxDecoration(
            color: selected ? AppColors.cipherDim : null,
            borderRadius: BorderRadius.circular(AppRadius.s),
          ),
          child: Row(
            children: [
              if (app != null && member != null)
                ClipRRect(
                  borderRadius: BorderRadius.circular(AppRadius.s),
                  child: SizedBox(
                    width: 40,
                    height: 40,
                    child: KeyThumb(key: ValueKey(member.photo.key), app: app, photo: member.photo),
                  ),
                ),
              const SizedBox(width: AppSpacing.md),
              Expanded(child: Text(row.title, style: AppText.body(), maxLines: 1, overflow: TextOverflow.ellipsis)),
              if (freed > 0) Text(formatBytes(freed), style: AppText.data(color: AppColors.inkDim)),
            ],
          ),
        ),
      ),
    );
  }

  KeyEventResult _key(KeyDownEvent event, List<DuplicateGroupRow> rows, DuplicateGroupRow current) {
    final keeper = _keeper(current);
    final members = [for (final m in current.group.members) m.photo.key];
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.arrowUp || key == LogicalKeyboardKey.arrowDown) {
      final i = rows.indexWhere((r) => r.id == current.id);
      final next = key == LogicalKeyboardKey.arrowUp ? i - 1 : i + 1;
      if (i >= 0 && next >= 0 && next < rows.length) setState(() => _selected[current.kind] = rows[next].id);
    } else if (key == LogicalKeyboardKey.arrowLeft || key == LogicalKeyboardKey.arrowRight) {
      final i = members.indexOf(keeper);
      final next = key == LogicalKeyboardKey.arrowLeft ? i - 1 : i + 1;
      if (i >= 0 && next >= 0 && next < members.length) _choose(members[next], current);
    } else if (key == LogicalKeyboardKey.backspace || key == LogicalKeyboardKey.delete) {
      if (!current.kind.merges || _acting.contains(current.id)) return KeyEventResult.ignored;
      _act(current, () => _merge(current, keeper));
    } else if (key == LogicalKeyboardKey.keyS) {
      if (_acting.contains(current.id)) return KeyEventResult.ignored;
      _act(current, () => _stack(current, keeper));
    } else if (key == LogicalKeyboardKey.keyN) {
      if (current.kind == DuplicateKind.exact || _acting.contains(current.id)) return KeyEventResult.ignored;
      _act(current, () => _keepApart(current));
    } else {
      return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  /// Selects the group after [row] (or before it, at the end of the list) on the desktop.
  void _advance(DuplicateGroupRow row) {
    final rows = _rows[row.kind] ?? const <DuplicateGroupRow>[];
    final i = rows.indexWhere((r) => r.id == row.id);
    if (i < 0) return;
    final next = i + 1 < rows.length ? rows[i + 1].id : (i > 0 ? rows[i - 1].id : null);
    setState(() => next == null ? _selected.remove(row.kind) : _selected[row.kind] = next);
  }

  Widget _card(DuplicateGroupRow row) {
    final keeper = _keeper(row);
    final acting = _acting.contains(row.id);
    final n = row.group.members.length;
    final freed = row.freed(keeper);
    return ItemGroup(null, [
      if (AppPlatform.isMobile)
        InteractiveItem(
          onTap: () => _openReview(row),
          child: Semantics(
            identifier: 'duplicates.card',
            label: 'Review ${row.title}',
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: AppSpacing.md),
              child: ExcludeSemantics(child: _members(row, keeper, review: true)),
            ),
          ),
        )
      else
        Padding(
          padding: const EdgeInsets.symmetric(vertical: AppSpacing.md),
          child: _members(row, keeper),
        ),
      Padding(
        padding: const EdgeInsets.symmetric(vertical: AppSpacing.sm),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            _DuplicateNotes(model: model, row: row, keeper: keeper),
            const SizedBox(height: AppSpacing.sm),
            Row(
              children: [
                Expanded(
                  child: Text(
                    freed > 0 ? '${row.title} · frees ${formatBytes(freed)}' : row.title,
                    style: AppText.data(color: AppColors.inkDim),
                  ),
                ),
                ActionMenuButton(
                  semanticLabel: 'More',
                  actions: () => [
                    const SheetAction(key: 'compare', label: 'Compare', icon: AppIconType.compare),
                    if (row.kind != DuplicateKind.exact)
                      SheetAction(
                        key: 'apart',
                        label: row.kind.merges ? 'Not duplicates' : 'Not similar',
                        icon: AppIconType.close,
                      ),
                    if (row.kind.merges)
                      const SheetAction(key: 'stack', label: 'Stack instead', icon: AppIconType.stack),
                  ],
                  onSelected: (key) {
                    if (key == 'compare') return _compare(row);
                    if (acting) return;
                    if (key == 'apart') _act(row, () => _keepApart(row));
                    if (key == 'stack') _act(row, () => _stack(row, keeper));
                  },
                  builder: (context, open) => HeaderIconAction(icon: AppIconType.more, label: 'More', onTap: open),
                ),
              ],
            ),
            const SizedBox(height: AppSpacing.sm),
            SizedBox(
              width: double.infinity,
              child: PillButton(
                label: row.kind.merges
                    ? (n == 2 ? 'Merge and delete 1 other' : 'Merge and delete ${n - 1} others')
                    : 'Stack $n',
                testId: 'duplicates.primary',
                onPressed: acting
                    ? null
                    : () => _act(row, () => row.kind.merges ? _merge(row, keeper) : _stack(row, keeper)),
              ),
            ),
          ],
        ),
      ),
    ]);
  }

  /// The photo kept full width at 4:3 with its badge, then up to four others in a row; with more,
  /// the fourth cell says `+N`. Tapping another makes it the one kept; tapping the kept one opens it.
  Widget _members(DuplicateGroupRow row, String keeper, {bool review = false}) {
    final app = model.app;
    if (app == null) return const SizedBox.shrink();
    final members = row.group.members;
    final keptIndex = members.indexWhere((m) => m.photo.key == keeper).clamp(0, members.length - 1);
    final kept = members[keptIndex];
    final others = [
      for (final m in members)
        if (m.photo.key != kept.photo.key) m,
    ];
    final shown = others.length > 4 ? others.take(3).toList() : others;
    final facts = row.facts[kept.photo.key] ?? const [];
    return Column(
      children: [
        Semantics(
          button: true,
          label: row.kind.merges ? 'Photo to keep' : 'Cover photo',
          child: GestureDetector(
            onTap: review ? null : () => _openPhoto(row, keptIndex),
            child: ClipRRect(
              borderRadius: BorderRadius.circular(AppRadius.s),
              child: AspectRatio(
                aspectRatio: 4 / 3,
                child: Stack(
                  fit: StackFit.expand,
                  children: [
                    KeyThumb(key: ValueKey(kept.photo.key), app: app, photo: kept.photo),
                    Positioned(left: 0, top: 0, child: DuplicateBadge(row.kind.merges ? 'Keep' : 'Cover')),
                    if (facts.isNotEmpty)
                      Positioned(
                        left: AppSpacing.sm,
                        bottom: AppSpacing.sm,
                        child: Container(
                          padding: const EdgeInsets.symmetric(horizontal: AppSpacing.sm, vertical: 3),
                          decoration: BoxDecoration(
                            color: AppColors.raised,
                            borderRadius: BorderRadius.circular(AppRadius.full),
                          ),
                          child: DuplicateFactsText(facts),
                        ),
                      ),
                  ],
                ),
              ),
            ),
          ),
        ),
        const SizedBox(height: AppSpacing.sm),
        Row(
          children: [
            for (var i = 0; i < 4; i++) ...[
              if (i > 0) const SizedBox(width: AppSpacing.sm),
              Expanded(
                child: AspectRatio(
                  aspectRatio: 1,
                  child: ClipRRect(
                    borderRadius: BorderRadius.circular(AppRadius.s),
                    child: i < shown.length
                        ? Semantics(
                            identifier: 'duplicates.other',
                            button: true,
                            label: row.kind.merges ? 'Keep this photo instead' : 'Make this the cover',
                            child: GestureDetector(
                              onTap: review ? null : () => _choose(shown[i].photo.key, row),
                              child: KeyThumb(key: ValueKey(shown[i].photo.key), app: app, photo: shown[i].photo),
                            ),
                          )
                        : i == 3 && others.length > 4
                        ? ColoredBox(
                            color: AppColors.hairline,
                            child: Center(
                              child: Text('+${others.length - 3}', style: AppText.row(color: AppColors.inkDim)),
                            ),
                          )
                        : const SizedBox.shrink(),
                  ),
                ),
              ),
            ],
          ],
        ),
      ],
    );
  }
}

/// Why the photo is kept (when it is the core's choice) and what merging adds to it.
class _DuplicateNotes extends StatefulWidget {
  const _DuplicateNotes({required this.model, required this.row, required this.keeper});

  final PhotosModel model;
  final DuplicateGroupRow row;
  final String keeper;

  @override
  State<_DuplicateNotes> createState() => _DuplicateNotesState();
}

class _DuplicateNotesState extends State<_DuplicateNotes> {
  DuplicateMergePreview? _preview;
  String _readFor = '';

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(_DuplicateNotes old) {
    super.didUpdateWidget(old);
    _load();
  }

  Future<void> _load() async {
    final row = widget.row;
    final id = '${row.id}|${widget.keeper}';
    if (id == _readFor) return;
    _readFor = id;
    _preview = null;
    final app = widget.model.app;
    if (!row.kind.merges || app == null) return;
    DuplicateMergePreview? read;
    try {
      read = await app.duplicateMergePreview(key: row.id, keeper: widget.keeper);
    } catch (_) {}
    if (!mounted || _readFor != id) return;
    setState(() => _preview = read);
  }

  @override
  Widget build(BuildContext context) {
    final row = widget.row;
    final reason = widget.keeper == row.group.members.firstOrNull?.photo.key ? keeperReasonText(row.group) : null;
    final preview = _preview;
    final adds = preview == null ? null : mergeAddsText(preview);
    final style = AppText.data(color: AppColors.inkFaint);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        if (reason != null)
          Text(
            (row.kind.merges && row.group.verdict == DuplicateVerdictKind.clear ? 'Kept: ' : '') + reason,
            style: style,
          ),
        if (adds != null)
          Semantics(
            identifier: 'duplicates.adds',
            child: Text(adds, style: style),
          ),
      ],
    );
  }
}

/// `4032×3024 · 3.1 MB · HEIC`, the best values emphasised.
class DuplicateFactsText extends StatelessWidget {
  const DuplicateFactsText(this.facts, {super.key});

  final List<DuplicateFact> facts;

  @override
  Widget build(BuildContext context) {
    final faint = AppText.data(color: AppColors.inkFaint);
    return Text.rich(
      TextSpan(
        children: [
          for (final (i, fact) in facts.indexed) ...[
            if (i > 0) TextSpan(text: ' · ', style: faint),
            TextSpan(
              text: fact.text,
              style: fact.best ? AppText.data(color: AppColors.paper).copyWith(fontWeight: FontWeight.w600) : faint,
            ),
          ],
        ],
      ),
      maxLines: 2,
    );
  }
}

class DuplicateBadge extends StatelessWidget {
  const DuplicateBadge(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.all(AppSpacing.sm),
    child: Container(
      padding: const EdgeInsets.symmetric(horizontal: AppSpacing.sm, vertical: 3),
      decoration: BoxDecoration(color: AppColors.cipher, borderRadius: BorderRadius.circular(AppRadius.full)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          const AppIcon(AppIconType.check, size: 12, color: Color(0xFFFFFFFF)),
          const SizedBox(width: 4),
          Text(text, style: AppText.caption(color: const Color(0xFFFFFFFF))),
        ],
      ),
    ),
  );
}

/// What the review of a group needs from the Duplicates screen: its rows (read again as the core
/// changes them), the photo kept in each, and its actions.
class DuplicateActions {
  DuplicateActions({
    required this.revision,
    required this.row,
    required this.keeper,
    required this.choose,
    required this.primary,
  });

  final ValueListenable<int> revision;
  final DuplicateGroupRow? Function(String id) row;
  final String Function(DuplicateGroupRow row) keeper;
  final void Function(String key, DuplicateGroupRow row) choose;
  final Future<void> Function(DuplicateGroupRow row, String keeper) primary;
}

String _loserFindingText(DuplicateFindingInfo f, DuplicateMemberInfo member) {
  var megapixels = '';
  final w = member.width, h = member.height;
  if (w != null && h != null) {
    final value = w * h / 1000000;
    megapixels = ' (${value < 10 ? value.toStringAsFixed(1) : value.round()} MP)';
  }
  return switch (f.kind) {
    DuplicateFindingKind.detailConfirmed => 'Resized down$megapixels',
    DuplicateFindingKind.morePixels => 'Fewer pixels$megapixels, not yet checked',
    DuplicateFindingKind.lessCompressed => 'More compressed',
    DuplicateFindingKind.noExtraDetail => 'Larger, but no extra detail',
    DuplicateFindingKind.worseEncode => 'More compressed than the smaller copy',
    DuplicateFindingKind.liveClip => 'No Live Photo',
  };
}

String _markText(DuplicateMark mark) => switch (mark) {
  DuplicateMark.messaging => 'from a messaging app',
  DuplicateMark.editor => 'saved by an editor',
  DuplicateMark.noCameraData => 'no camera details',
  DuplicateMark.extensionMismatch => "extension doesn't match its content",
};

/// The line under a copy that is not the one kept: why it loses, what explains it.
String? loserReasonText(DuplicateMemberInfo member) {
  final parts = [
    for (final f in member.findings) _loserFindingText(f, member),
    for (final m in member.marks) _markText(m),
  ];
  if (parts.isEmpty) return null;
  final line = parts.join(' · ');
  return line[0].toUpperCase() + line.substring(1);
}

/// A phone card that can be swiped left to say its photos are not duplicates: past
/// [_threshold] the label turns red and letting go keeps them apart; the card always springs back.
class _SwipeApart extends StatefulWidget {
  const _SwipeApart({required this.label, required this.onApart, required this.child});

  final String label;
  final VoidCallback onApart;
  final Widget child;

  @override
  State<_SwipeApart> createState() => _SwipeApartState();
}

class _SwipeApartState extends State<_SwipeApart> with SingleTickerProviderStateMixin {
  static const _threshold = 110.0;
  late final AnimationController _back = AnimationController(vsync: this, duration: const Duration(milliseconds: 200))
    ..addListener(() => setState(() => _offset = _from * (1 - Curves.easeOut.transform(_back.value))));
  double _offset = 0;
  double _from = 0;

  @override
  void dispose() {
    _back.dispose();
    super.dispose();
  }

  void _end() {
    final apart = _offset <= -_threshold;
    _from = _offset;
    _back.forward(from: 0);
    if (apart) widget.onApart();
  }

  @override
  Widget build(BuildContext context) => Semantics(
    customSemanticsActions: {CustomSemanticsAction(label: widget.label): widget.onApart},
    child: GestureDetector(
      onHorizontalDragStart: (_) => _back.stop(),
      onHorizontalDragUpdate: (d) => setState(() => _offset = math.min(0, _offset + d.delta.dx)),
      onHorizontalDragEnd: (_) => _end(),
      onHorizontalDragCancel: _end,
      child: Stack(
        children: [
          if (_offset < 0)
            Positioned.fill(
              child: Align(
                alignment: Alignment.centerRight,
                child: Padding(
                  padding: const EdgeInsets.only(right: AppSpacing.lg),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      AppIcon(
                        AppIconType.close,
                        size: 16,
                        color: _offset <= -_threshold ? AppColors.alert : AppColors.inkFaint,
                      ),
                      const SizedBox(width: 6),
                      Text(
                        widget.label,
                        style: AppText.body(color: _offset <= -_threshold ? AppColors.alert : AppColors.inkFaint),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          Transform.translate(offset: Offset(_offset, 0), child: widget.child),
        ],
      ),
    ),
  );
}
