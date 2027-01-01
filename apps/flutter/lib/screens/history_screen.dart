import 'dart:async';
import 'dart:io';

import 'package:flutter/widgets.dart';

import '../app/photos_model.dart';
import '../app/session_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_route.dart';
import '../theme/app_text.dart';
import '../ui/formats.dart';
import '../widgets/job_refresh.dart';
import '../widgets/anchored_menu.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/mac_icon_button.dart';
import '../widgets/message_state.dart';
import '../widgets/pill_button.dart';
import '../widgets/settings_layout.dart';
import '../widgets/sheets.dart';

/// The folder Photos keeps its library in, where browsing a version starts.
const _folder = 'Photos';

String _changeLabel(int n) => n == 1 ? '1 change' : '$n changes';

/// "Nov 14, 2026 · 3:42 PM" from a commit's RFC 3339 time, in local time.
String _timestamp(String ts) {
  final d = DateTime.tryParse(ts)?.toLocal();
  if (d == null) return ts;
  final hour12 = d.hour % 12 == 0 ? 12 : d.hour % 12;
  return '${dateLabel(d)} · $hour12:${d.minute.toString().padLeft(2, '0')} ${d.hour < 12 ? 'AM' : 'PM'}';
}

void _push(BuildContext context, WidgetBuilder builder) => Navigator.of(context).push(
  AppRoute(
    builder: builder,
    settings: const RouteSettings(name: 'history/inner'),
  ),
);

void _popToHistory(BuildContext context) =>
    Navigator.of(context).popUntil((route) => route.settings.name != 'history/inner');

/// The commits that changed something the app shows, newest first. Changes made in the Hidden
/// library are left out.
class HistoryScreen extends StatefulWidget {
  const HistoryScreen({super.key, required this.model});

  final PhotosModel model;

  @override
  State<HistoryScreen> createState() => _HistoryScreenState();
}

class _HistoryScreenState extends State<HistoryScreen> {
  static const _includeHidden = false;
  HistoryPageInfo? _page;
  List<CommitInfo> _commits = const [];
  String? _error;
  bool _comparing = false;
  List<CommitInfo> _picked = const [];
  bool _caughtUp = false;
  bool _gone = false;
  int _loads = 0;
  late int _version = widget.model.version;

  SessionModel get _session => widget.model.session;

  @override
  void initState() {
    super.initState();
    widget.model.addListener(_modelChanged);
    unawaited(_load(more: false));
    unawaited(_catchUp());
  }

  @override
  void dispose() {
    _gone = true;
    widget.model.removeListener(_modelChanged);
    super.dispose();
  }

  void _modelChanged() {
    if (widget.model.version == _version) return;
    _version = widget.model.version;
    unawaited(_load(more: false));
  }

  Future<void> _load({required bool more}) async {
    final core = _session.core;
    if (core == null) return;
    final cursor = more ? _page?.nextCursor : null;
    final load = ++_loads;
    try {
      final next = await core.historyPage(cursor: cursor, limit: 30, includeHidden: _includeHidden);
      if (_gone || load != _loads) return;
      setState(() {
        _page = next;
        _commits = more ? [..._commits, ...next.commits] : next.commits;
        _error = null;
      });
    } catch (error) {
      if (!_gone && load == _loads) setState(() => _error = SessionModel.describe(error));
    }
  }

  Future<void> _catchUp() async {
    final core = _session.core;
    if (core == null) return;
    await core.historyCatchUp();
    if (_gone) return;
    await _load(more: false);
    if (!_gone) setState(() => _caughtUp = true);
  }

  void _toggle(CommitInfo commit) => setState(() {
    final picked = [..._picked];
    if (!picked.remove(commit)) {
      if (picked.length == 2) picked.removeAt(0);
      picked.add(commit);
    }
    _picked = picked;
  });

  void _compare() {
    final pair = [..._picked]..sort((a, b) => a.seq.compareTo(b.seq));
    final headRoot = _page?.headRoot;
    _push(
      context,
      (_) => _CompareScreen(
        session: _session,
        older: pair[0],
        newer: pair[1],
        newerIsCurrent: pair[1].rootHash == headRoot,
        includeHidden: _includeHidden,
      ),
    );
  }

  /// The loaded versions under their day headings, in order (the core names each one's day).
  List<(String, List<CommitInfo>)> get _days {
    final out = <(String, List<CommitInfo>)>[];
    for (final commit in _commits) {
      if (out.isNotEmpty && out.last.$1 == commit.day) {
        out.last.$2.add(commit);
      } else {
        out.add((commit.day, [commit]));
      }
    }
    return out;
  }

  @override
  Widget build(BuildContext context) {
    final canCompare = _commits.length >= 2;
    return AppScreen(
      header: AppHeader(
        title: _comparing ? 'Pick two versions' : 'History',
        onBack: _comparing ? null : AppHeader.popOf(context),
        baseContextActions: _comparing
            ? [
                PillButton(
                  label: 'Cancel',
                  kind: PillButtonKind.secondary,
                  compact: true,
                  onPressed: () => setState(() {
                    _comparing = false;
                    _picked = const [];
                  }),
                ),
              ]
            : [
                if (canCompare)
                  ActionMenuButton(
                    semanticLabel: 'More',
                    actions: () => const [
                      SheetAction(key: 'compare', label: 'Compare versions', icon: AppIconType.compare),
                    ],
                    onSelected: (_) => setState(() {
                      _comparing = true;
                      _picked = const [];
                    }),
                    builder: (context, open) => HeaderIconAction(icon: AppIconType.more, label: 'More', onTap: open),
                  ),
              ],
      ),
      footer: _comparing
          ? _Footer([
              PillButton(
                label: _picked.length == 2 ? 'Compare' : 'Pick ${2 - _picked.length} more',
                onPressed: _picked.length == 2 ? _compare : null,
              ),
            ])
          : null,
      body: _content(),
    );
  }

  Widget _content() {
    final page = _page;
    if (_commits.isEmpty) {
      if (_error != null) return MessageState("Couldn't load history: $_error");
      if (page == null) return const SizedBox.shrink();
      if (!_caughtUp && page.covered == 0) return const MessageState('Building history');
      return MessageState(page.covered > 0 || page.total == 0 ? 'No commits yet' : "History isn't ready yet");
    }
    final days = _days;
    final next = page?.nextCursor;
    return JobRefresh(
      core: widget.model.session.core,
      job: BackgroundJob.history,
      reload: () => _load(more: false),
      child: ListView.builder(
        physics: const AlwaysScrollableScrollPhysics(),
        padding: settingsBoxPadding,
        itemCount: days.length + 1,
        itemBuilder: (context, i) {
          if (i == days.length) {
            if (next == null) return const SizedBox(height: 12);
            return _LoadMore(key: ValueKey(next), load: () => _load(more: true));
          }
          final (label, commits) = days[i];
          return ItemGroup(label, [for (final c in commits) _row(c, c.rootHash == page?.headRoot)]);
        },
      ),
    );
  }

  Widget _row(CommitInfo commit, bool isCurrent) {
    final picked = _picked.contains(commit);
    final title = commit.title.isEmpty ? _changeLabel(commit.changes) : commit.title;
    final time = isCurrent ? '${commit.time} · Current version' : commit.time;
    return InteractiveItem(
      onTap: () {
        if (_comparing) {
          _toggle(commit);
        } else {
          _push(
            context,
            (_) =>
                _CommitScreen(session: _session, commit: commit, isCurrent: isCurrent, includeHidden: _includeHidden),
          );
        }
      },
      child: Semantics(
        container: true,
        button: true,
        selected: _comparing && picked,
        identifier: isCurrent ? 'history.current' : 'history.version',
        label: '$title\n$time',
        excludeSemantics: true,
        child: Padding(
          padding: settingsRowPadding,
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(title, style: AppText.body()),
                    const SizedBox(height: AppSpacing.xs),
                    Text(time, style: AppText.caption(color: isCurrent ? AppColors.cipher : AppColors.inkDim)),
                  ],
                ),
              ),
              const SizedBox(width: AppSpacing.md),
              if (commit.thumbnails.isNotEmpty)
                _ThumbnailStrip(session: _session, hashes: commit.thumbnails, items: commit.items),
              const SizedBox(width: AppSpacing.sm),
              if (_comparing)
                Container(
                  width: 22,
                  height: 22,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    color: picked ? AppColors.cipher : null,
                    border: Border.all(color: picked ? AppColors.cipher : AppColors.hairline),
                  ),
                  child: picked
                      ? const Center(child: AppIcon(AppIconType.check, size: 11, color: Color(0xFFFFFFFF)))
                      : null,
                )
              else
                AppIcon(AppIconType.chevronRight, size: 12, color: AppColors.inkFaint),
            ],
          ),
        ),
      ),
    );
  }
}

/// Loads the next page once it is built, at the end of the list.
class _LoadMore extends StatefulWidget {
  const _LoadMore({super.key, required this.load});

  final VoidCallback load;

  @override
  State<_LoadMore> createState() => _LoadMoreState();
}

class _LoadMoreState extends State<_LoadMore> {
  @override
  void initState() {
    super.initState();
    widget.load();
  }

  @override
  Widget build(BuildContext context) => const SizedBox(height: 60);
}

/// The buttons at the foot of a History screen, at the right.
class _Footer extends StatelessWidget {
  const _Footer(this.children);

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.md),
    child: Wrap(alignment: WrapAlignment.end, spacing: AppSpacing.sm, runSpacing: AppSpacing.sm, children: children),
  );
}

/// A version's thumbnail by content hash: [size] square, or filling its cell when null.
class _VersionThumbnail extends StatefulWidget {
  const _VersionThumbnail({super.key, required this.session, required this.hash, this.size = 40});

  final SessionModel session;
  final String? hash;
  final double? size;

  @override
  State<_VersionThumbnail> createState() => _VersionThumbnailState();
}

class _VersionThumbnailState extends State<_VersionThumbnail> {
  String? _path;
  String? _for;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(_VersionThumbnail old) {
    super.didUpdateWidget(old);
    if (old.hash != widget.hash) _load();
  }

  Future<void> _load() async {
    final hash = widget.hash;
    final core = widget.session.core;
    _for = hash;
    _path = null;
    if (hash == null || core == null) return;
    try {
      final path = await core.versionThumbnail(hash: hash, includeHidden: false);
      if (mounted && _for == hash) setState(() => _path = path);
    } catch (_) {}
  }

  @override
  Widget build(BuildContext context) {
    final path = _path;
    final box = ClipRRect(
      borderRadius: BorderRadius.circular(6),
      child: ColoredBox(
        color: AppColors.sunken,
        child: path == null ? const SizedBox.expand() : Image.file(File(path), fit: BoxFit.cover, cacheWidth: 256),
      ),
    );
    final size = widget.size;
    return size == null ? AspectRatio(aspectRatio: 1, child: box) : SizedBox(width: size, height: size, child: box);
  }
}

/// Up to four of a version's photos, then "+N" for the rest.
class _ThumbnailStrip extends StatelessWidget {
  const _ThumbnailStrip({required this.session, required this.hashes, required this.items});

  final SessionModel session;
  final List<String> hashes;
  final int items;
  static const _side = 36.0;

  @override
  Widget build(BuildContext context) => Row(
    mainAxisSize: MainAxisSize.min,
    children: [
      for (final (i, hash) in hashes.indexed) ...[
        if (i > 0) const SizedBox(width: 4),
        _VersionThumbnail(key: ValueKey(hash), session: session, hash: hash, size: _side),
      ],
      if (items > hashes.length) ...[
        const SizedBox(width: 4),
        Container(
          width: _side,
          height: _side,
          alignment: Alignment.center,
          decoration: BoxDecoration(color: AppColors.hairline, borderRadius: BorderRadius.circular(6)),
          child: FittedBox(
            child: Text('+${items - hashes.length}', style: AppText.caption(color: AppColors.inkDim)),
          ),
        ),
      ],
    ],
  );
}

class _ChangeBadge extends StatelessWidget {
  const _ChangeBadge(this.kind);

  final String kind;

  @override
  Widget build(BuildContext context) {
    final color = kind == 'added'
        ? AppColors.cipher
        : kind == 'removed'
        ? AppColors.alert
        : AppColors.inkDim;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
      decoration: BoxDecoration(color: color.withValues(alpha: 0.14), borderRadius: BorderRadius.circular(AppRadius.s)),
      child: Text(kind, style: AppText.caption(color: color).copyWith(fontSize: 11)),
    );
  }
}

/// One version: what it changed, grouped by event, with Restore, Compare with now and Browse files.
class _CommitScreen extends StatefulWidget {
  const _CommitScreen({
    required this.session,
    required this.commit,
    required this.isCurrent,
    required this.includeHidden,
  });

  final SessionModel session;
  final CommitInfo commit;
  final bool isCurrent;
  final bool includeHidden;

  @override
  State<_CommitScreen> createState() => _CommitScreenState();
}

class _CommitScreenState extends State<_CommitScreen> {
  List<EventGroupInfo>? _groups;
  String? _error;
  bool _restoring = false;

  CommitInfo get _commit => widget.commit;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final core = widget.session.core;
    if (core == null) return;
    try {
      final groups = await core.commitEvents(
        rootHash: _commit.rootHash,
        parentHash: _commit.parentHash,
        note: _commit.note,
        includeHidden: widget.includeHidden,
      );
      if (mounted) setState(() => _groups = groups);
    } catch (error) {
      if (mounted) setState(() => _error = SessionModel.describe(error));
    }
  }

  Future<void> _restore() async {
    final core = widget.session.core;
    if (core == null) return;
    final pending = core.unsyncedChangeCount();
    final message = pending > 0
        ? 'Everything in $_folder will revert to how it looked at this point. You have $pending unsynced change${pending == 1 ? '' : 's'} — they\'ll be applied on top of the restored version once they sync.'
        : 'Everything in $_folder will revert to how it looked at this point. This doesn\'t erase history — you can always undo by restoring the current version again.';
    final ok = await showConfirmDialog(
      context,
      title: 'Restore this version?',
      message: message,
      confirmLabel: 'Restore',
      destructive: true,
    );
    if (!ok || !mounted) return;
    setState(() => _restoring = true);
    try {
      await core.restoreVersion(root: _commit.rootHash, ts: _commit.ts);
      if (mounted) _popToHistory(context);
    } catch (error) {
      if (mounted) {
        setState(() {
          _restoring = false;
          _error = 'Restore failed: ${SessionModel.describe(error)}';
        });
      }
    }
  }

  Future<void> _compareWithNow() async {
    final core = widget.session.core;
    if (core == null) return;
    try {
      final head = await core.headCommit();
      if (head == null || !mounted) return;
      _push(
        context,
        (_) => _CompareScreen(
          session: widget.session,
          older: _commit,
          newer: head,
          newerIsCurrent: true,
          includeHidden: widget.includeHidden,
        ),
      );
    } catch (error) {
      if (mounted) setState(() => _error = "Couldn't load the current version: ${SessionModel.describe(error)}");
    }
  }

  @override
  Widget build(BuildContext context) {
    final when = _timestamp(_commit.ts);
    return AppScreen(
      header: AppHeader(title: _commit.title.isEmpty ? when : _commit.title, onBack: AppHeader.popOf(context)),
      footer: _Footer([
        if (!widget.isCurrent) ...[
          PillButton(
            label: _restoring ? 'Restoring…' : 'Restore this version',
            kind: PillButtonKind.destructive,
            onPressed: _restoring ? null : _restore,
          ),
          PillButton(label: 'Compare with now', kind: PillButtonKind.secondary, onPressed: _compareWithNow),
        ],
        PillButton(
          label: 'Browse files',
          onPressed: () => _push(
            context,
            (_) => _BrowseScreen(
              session: widget.session,
              commit: _commit,
              isCurrent: widget.isCurrent,
              path: const [_folder],
              includeHidden: widget.includeHidden,
            ),
          ),
        ),
      ]),
      body: _content(),
    );
  }

  Widget _content() {
    final groups = _groups;
    if (groups == null) return _error == null ? const SizedBox.shrink() : MessageState(_error!);
    if (groups.isEmpty) {
      return MessageState(_commit.parentHash == null ? 'Vault created here' : 'No file changes in this commit');
    }
    return ListView(
      padding: settingsBoxPadding,
      children: [
        if (widget.isCurrent)
          Padding(
            padding: const EdgeInsets.only(bottom: AppSpacing.lg),
            child: Text('This is the current version', style: AppText.data(color: AppColors.cipher)),
          ),
        if (_error != null)
          Padding(
            padding: const EdgeInsets.only(bottom: AppSpacing.lg),
            child: Text(_error!, style: AppText.body(color: AppColors.alert)),
          ),
        for (final group in groups)
          ItemGroup(group.title, [
            Padding(
              padding: const EdgeInsets.symmetric(vertical: AppSpacing.sm),
              child: LayoutBuilder(
                builder: (context, box) {
                  final columns = (box.maxWidth / 75).floor().clamp(1, 1000);
                  final side = (box.maxWidth - 3 * (columns - 1)) / columns;
                  return Wrap(
                    spacing: 3,
                    runSpacing: 3,
                    children: [
                      for (final change in group.changes)
                        _VersionThumbnail(session: widget.session, hash: change.thumbnail, size: side),
                    ],
                  );
                },
              ),
            ),
          ], trailing: '${group.changes.length}'),
      ],
    );
  }
}

/// What changed between two versions, a row per file.
class _CompareScreen extends StatefulWidget {
  const _CompareScreen({
    required this.session,
    required this.older,
    required this.newer,
    required this.newerIsCurrent,
    required this.includeHidden,
  });

  final SessionModel session;
  final CommitInfo older;
  final CommitInfo newer;
  final bool newerIsCurrent;
  final bool includeHidden;

  @override
  State<_CompareScreen> createState() => _CompareScreenState();
}

class _CompareScreenState extends State<_CompareScreen> {
  List<VersionChangeInfo>? _changes;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final core = widget.session.core;
    if (core == null) return;
    try {
      final changes = await core.compareVersions(
        olderRoot: widget.older.rootHash,
        newerRoot: widget.newer.rootHash,
        includeHidden: widget.includeHidden,
      );
      if (mounted) setState(() => _changes = changes);
    } catch (error) {
      if (mounted) setState(() => _error = "Couldn't compare: ${SessionModel.describe(error)}");
    }
  }

  Future<void> _actions(VersionChangeInfo change) async {
    bool opens(VersionEntryInfo? e) => e != null && !e.isDir && !e.purged && isPreviewable(e.name);
    final current = widget.newerIsCurrent;
    final options = [
      if (opens(change.old)) const SheetAction(key: 'open-old', label: 'Open older version', icon: AppIconType.file),
      if (opens(change.new_))
        SheetAction(
          key: 'open-new',
          label: current ? 'Open current version' : 'Open newer version',
          icon: AppIconType.file,
        ),
      if (change.old != null)
        const SheetAction(key: 'show-old', label: 'Show in older version', icon: AppIconType.folder),
      if (change.new_ != null)
        SheetAction(
          key: 'show-new',
          label: current ? 'Show in current version' : 'Show in newer version',
          icon: AppIconType.folder,
        ),
    ];
    final choice = await showActionDialog(context, options);
    if (choice == null || !mounted) return;
    final path = change.path.split('/');
    List<String> folder(VersionEntryInfo e) => e.isDir ? path : path.sublist(0, path.length - 1);
    void browse(CommitInfo commit, bool isCurrent, VersionEntryInfo e) => _push(
      context,
      (_) => _BrowseScreen(
        session: widget.session,
        commit: commit,
        isCurrent: isCurrent,
        path: folder(e),
        includeHidden: widget.includeHidden,
      ),
    );
    switch (choice) {
      case 'open-old':
        await openVersionFile(context, widget.session, change.old!);
      case 'open-new':
        await openVersionFile(context, widget.session, change.new_!);
      case 'show-old':
        browse(widget.older, false, change.old!);
      case 'show-new':
        browse(widget.newer, current, change.new_!);
    }
  }

  @override
  Widget build(BuildContext context) => AppScreen(
    header: AppHeader(title: 'Compare', onBack: AppHeader.popOf(context)),
    body: _content(),
  );

  Widget _content() {
    if (_error != null) return MessageState(_error!);
    final changes = _changes;
    if (changes == null) return const SizedBox.shrink();
    if (changes.isEmpty) return const MessageState('No differences between these versions');
    final summary = [
      for (final kind in ['added', 'removed', 'modified'])
        if (changes.where((c) => c.kind == kind).isNotEmpty) '${changes.where((c) => c.kind == kind).length} $kind',
    ].join(' · ');
    final newerLabel = widget.newerIsCurrent ? 'now' : _timestamp(widget.newer.ts);
    return ListView.builder(
      padding: const EdgeInsets.symmetric(vertical: AppSpacing.md),
      itemCount: changes.length + 1,
      itemBuilder: (context, i) {
        if (i == 0) {
          return Padding(
            padding: const EdgeInsets.fromLTRB(AppSpacing.lg, 0, AppSpacing.lg, AppSpacing.sm),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text('${_timestamp(widget.older.ts)} → $newerLabel', style: AppText.data()),
                const SizedBox(height: AppSpacing.sm),
                Text(summary, style: AppText.body(color: AppColors.inkDim)),
              ],
            ),
          );
        }
        final change = changes[i - 1];
        final purged = (change.new_ ?? change.old)?.purged ?? false;
        return Column(
          children: [
            GestureDetector(
              behavior: HitTestBehavior.opaque,
              onTap: () => _actions(change),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.sm),
                child: Row(
                  children: [
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            change.shownPath,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: AppText.body(color: purged ? AppColors.inkDim : null),
                          ),
                          if (purged) Text('Permanently deleted', style: AppText.caption(color: AppColors.inkFaint)),
                        ],
                      ),
                    ),
                    const SizedBox(width: AppSpacing.sm),
                    _ChangeBadge(change.kind),
                  ],
                ),
              ),
            ),
            Padding(
              padding: const EdgeInsets.only(left: AppSpacing.lg),
              child: SizedBox(height: 1, child: ColoredBox(color: AppColors.hairline)),
            ),
          ],
        );
      },
    );
  }
}

/// A folder as it was in a version, read-only: open a file, go into a folder, or restore one.
class _BrowseScreen extends StatefulWidget {
  const _BrowseScreen({
    required this.session,
    required this.commit,
    required this.isCurrent,
    required this.path,
    required this.includeHidden,
  });

  final SessionModel session;
  final CommitInfo commit;
  final bool isCurrent;
  final List<String> path;
  final bool includeHidden;

  @override
  State<_BrowseScreen> createState() => _BrowseScreenState();
}

class _BrowseScreenState extends State<_BrowseScreen> {
  List<VersionEntryInfo>? _entries;
  bool _missing = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final core = widget.session.core;
    if (core == null) return;
    try {
      final listing = await core.versionListing(
        root: widget.commit.rootHash,
        path: widget.path,
        includeHidden: widget.includeHidden,
      );
      if (!mounted) return;
      setState(() {
        _entries = (listing ?? const []).where((e) => !isHiddenItem(e.name, isDir: e.isDir)).toList();
        _missing = listing == null;
      });
    } catch (error) {
      if (mounted) setState(() => _error = "Couldn't read this version: ${SessionModel.describe(error)}");
    }
  }

  void _open(VersionEntryInfo entry) {
    if (entry.isDir) {
      _push(
        context,
        (_) => _BrowseScreen(
          session: widget.session,
          commit: widget.commit,
          isCurrent: widget.isCurrent,
          path: [...widget.path, entry.name],
          includeHidden: widget.includeHidden,
        ),
      );
    } else if (!entry.purged && isPreviewable(entry.name)) {
      openVersionFile(context, widget.session, entry);
    }
  }

  Future<void> _restore(VersionEntryInfo entry) async {
    final core = widget.session.core;
    if (core == null) return;
    final ok = await showConfirmDialog(
      context,
      title: 'Restore “${entry.name}”?',
      message:
          'It goes back to how it was on ${_timestamp(widget.commit.ts)}. If a file with this name is there now, it is replaced by this version; a folder is kept alongside as a copy. Nothing is lost: the current version stays in history.',
      confirmLabel: 'Restore',
    );
    if (!ok) return;
    final name = entry.name;
    try {
      final result = await core.restoreFromVersion(root: widget.commit.rootHash, parent: widget.path, name: name);
      widget.session.showToast(
        result == null
            ? '“$name” is already the same as this version.'
            : result == name
            ? 'Restored “$name”.'
            : 'Restored as “$result”.',
      );
    } catch (error) {
      widget.session.showToast("Couldn't restore: ${SessionModel.describe(error)}");
    }
  }

  @override
  Widget build(BuildContext context) {
    final shown = widget.path.skip(1);
    return AppScreen(
      header: AppHeader(title: shown.isEmpty ? _folder : shown.last, onBack: AppHeader.popOf(context)),
      body: _content(),
    );
  }

  Widget _content() {
    if (_error != null) return MessageState(_error!);
    final entries = _entries;
    if (entries == null) return const SizedBox.shrink();
    if (_missing) return const MessageState("This folder didn't exist in this version.");
    if (entries.isEmpty) return const MessageState('Empty folder');
    return ListView.builder(
      itemCount: entries.length + 1,
      itemBuilder: (context, i) {
        if (i == 0) {
          return Padding(
            padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: 10),
            child: Text(
              widget.isCurrent ? 'Current version · read-only' : 'As of ${_timestamp(widget.commit.ts)} · read-only',
              style: AppText.data(color: AppColors.cipher),
            ),
          );
        }
        final entry = entries[i - 1];
        return Column(
          children: [
            _VersionRow(
              entry: entry,
              isCurrent: widget.isCurrent,
              open: () => _open(entry),
              restore: () => _restore(entry),
            ),
            Padding(
              padding: const EdgeInsets.only(left: AppSpacing.lg),
              child: SizedBox(height: 1, child: ColoredBox(color: AppColors.hairline)),
            ),
          ],
        );
      },
    );
  }
}

class _VersionRow extends StatelessWidget {
  const _VersionRow({required this.entry, required this.isCurrent, required this.open, required this.restore});

  final VersionEntryInfo entry;
  final bool isCurrent;
  final VoidCallback open;
  final VoidCallback restore;

  @override
  Widget build(BuildContext context) {
    final size = entry.size;
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: open,
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.sm),
        child: Row(
          children: [
            SizedBox(
              width: 24,
              child: AppIcon(entry.isDir ? AppIconType.folder : AppIconType.file, size: 16, color: AppColors.inkDim),
            ),
            const SizedBox(width: AppSpacing.md),
            Expanded(
              child: Semantics(
                container: true,
                label: entry.name,
                excludeSemantics: true,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      entry.name,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AppText.body(color: entry.purged ? AppColors.inkDim : null),
                    ),
                    if (entry.purged)
                      Text('Permanently deleted', style: AppText.caption(color: AppColors.inkFaint))
                    else if (!entry.isDir && size != null)
                      Text(formatBytes(size), style: AppText.caption(color: AppColors.inkFaint)),
                  ],
                ),
              ),
            ),
            if (!isCurrent)
              Semantics(
                button: true,
                label: 'Restore',
                identifier: 'history.restore.${entry.name}',
                excludeSemantics: true,
                child: GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: restore,
                  child: SizedBox(
                    width: 28,
                    height: 28,
                    child: Center(child: AppIcon(AppIconType.history, size: 14, color: AppColors.paper)),
                  ),
                ),
              ),
          ],
        ),
      ),
    );
  }
}

const _previewable = {
  'jpg',
  'jpeg',
  'png',
  'gif',
  'heic',
  'heif',
  'webp',
  'avif',
  'tif',
  'tiff',
  'bmp',
  'mov',
  'mp4',
  'm4v',
  'pdf',
  'txt', //
  'md', 'json', 'csv', 'rtf', 'html', 'xml', 'mp3', 'm4a', 'wav', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx', 'pages',
  'numbers', 'key',
};

bool isPreviewable(String name) {
  final dot = name.lastIndexOf('.');
  return dot > 0 && _previewable.contains(name.substring(dot + 1).toLowerCase());
}

const _generated = {
  '.thumbs', '.live', '.meta', '.faces', '.labels', '.people', '.photos.v1', '.dupes.v1', '.dupes.v2', '.dupes.v3', //
  '.search', '.search.v1', '.faces.v1', '.people.v1', '.settings.json', '.settings',
};
const _systemFolders = {'.Spotlight-V100', '.Trashes', '.fseventsd', '.TemporaryItems', '.DocumentRevisions-V100'};
const _systemFiles = {'.DS_Store', 'Thumbs.db', 'desktop.ini', 'Icon\r'};

bool isHiddenItem(String name, {required bool isDir}) =>
    _generated.contains(name) ||
    (isDir ? _systemFolders.contains(name) : _systemFiles.contains(name) || name.startsWith('._'));

const _images = {'jpg', 'jpeg', 'png', 'gif', 'webp', 'bmp'};

/// Opens a file as it was in a version: images in a viewer over the screen; other kinds can't be
/// previewed in this app yet.
Future<void> openVersionFile(BuildContext context, SessionModel session, VersionEntryInfo entry) async {
  final core = session.core;
  if (core == null) return;
  try {
    final path = await core.prepareVersionFile(hash: entry.hash, name: entry.name);
    final dot = entry.name.lastIndexOf('.');
    final ext = dot < 0 ? '' : entry.name.substring(dot + 1).toLowerCase();
    if (!_images.contains(ext)) {
      session.showToast("This app can't preview “${entry.name}” yet.");
      return;
    }
    if (!context.mounted) return;
    await Navigator.of(context).push(
      AppRoute(
        settings: const RouteSettings(name: 'history/inner'),
        builder: (context) => AppScreen(
          header: AppHeader(title: entry.name, onBack: AppHeader.popOf(context)),
          body: InteractiveViewer(child: Center(child: Image.file(File(path)))),
        ),
      ),
    );
  } catch (error) {
    session.showToast("Couldn't open the file: ${SessionModel.describe(error)}");
  }
}
