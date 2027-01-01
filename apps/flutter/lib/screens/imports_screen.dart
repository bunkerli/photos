import 'package:flutter/material.dart' show Slider, SliderTheme, SliderThemeData;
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
import '../widgets/anchored_menu.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/app_text_field.dart';
import '../widgets/mac_icon_button.dart';
import '../widgets/message_state.dart';
import '../widgets/phone_tab_shell.dart';
import '../widgets/pill_button.dart';
import '../widgets/progress_bar.dart';
import '../widgets/settings_layout.dart';
import '../widgets/sheets.dart';

const _retryFailed = 'Could not retry: the saved file list or sign-in is unavailable.';

/// The imports this app has a form for: Takeout and Apple Photos read files and libraries only the
/// Mac app can pick.
const _forms = {'immich'};

/// Follows the core's import changes for every screen that shows imports, watching while any does.
class _ImportsFeed {
  static final _listeners = <VoidCallback>{};
  static VaultCore? _core;

  static void add(VaultCore core, VoidCallback listener) {
    if (!identical(_core, core)) {
      _core?.unwatchImports();
      _core = core;
      core.watchImports(listenerChanged: _fire);
    }
    _listeners.add(listener);
  }

  static void remove(VoidCallback listener) {
    _listeners.remove(listener);
    if (_listeners.isEmpty) {
      _core?.unwatchImports();
      _core = null;
    }
  }

  static void _fire() {
    for (final l in [..._listeners]) {
      l();
    }
  }
}

/// Reads again whenever the core says the imports changed, one read at a time.
mixin _ImportsReading<T extends StatefulWidget> on State<T> {
  SessionModel get session;
  bool _reading = false;
  bool _again = false;
  bool _gone = false;

  Future<void> read(VaultCore core);

  void startReading() {
    final core = session.core;
    if (core == null) return;
    _ImportsFeed.add(core, reload);
    reload();
  }

  void stopReading() {
    _gone = true;
    _ImportsFeed.remove(reload);
  }

  Future<void> reload() async {
    final core = session.core;
    if (core == null || _gone) return;
    if (_reading) {
      _again = true;
      return;
    }
    _reading = true;
    try {
      await read(core);
    } catch (_) {}
    _reading = false;
    if (_again && !_gone) {
      _again = false;
      reload();
    }
  }
}

String _outcomeLabel(String outcome) => switch (outcome) {
  'failed' => 'Failed',
  'stopped' => 'Stopped',
  _ => 'Finished',
};

String _endedLabel(int ms) => dateLabel(DateTime.fromMillisecondsSinceEpoch(ms));

Future<bool> _retry(PhotosModel model, String owner, String recordId) async {
  final app = model.app;
  if (app == null) return false;
  try {
    return await app.importRetry(owner: owner, recordId: recordId);
  } catch (_) {
    return false;
  }
}

/// The screen of the import that [owner] names.
Widget importRoute(PhotosModel model, String owner) => switch (owner) {
  'immich' => ImmichImportScreen(model: model),
  'dropped' => ImportScreen(model: model, owner: owner, idleTitle: 'Dropped files'),
  _ => ImportScreen(model: model, owner: owner, idleTitle: owner),
};

void _openImport(BuildContext context, PhotosModel model, String owner) =>
    Navigator.of(context).push(AppRoute(builder: (_) => importRoute(model, owner)));

/// The imports from other services: what is under way, then every one that has ended. "New import"
/// offers the sources the core can start that this app has a form for.
class ImportsScreen extends StatefulWidget {
  const ImportsScreen({super.key, required this.model});

  final PhotosModel model;

  @override
  State<ImportsScreen> createState() => _ImportsScreenState();
}

class _ImportsScreenState extends State<ImportsScreen> with _ImportsReading {
  List<ImportSourceInfo> _sources = const [];
  List<ImportStateInfo> _current = const [];
  List<ImportRecordInfo> _past = const [];

  @override
  SessionModel get session => widget.model.session;

  @override
  void initState() {
    super.initState();
    startReading();
  }

  @override
  void dispose() {
    stopReading();
    super.dispose();
  }

  @override
  Future<void> read(VaultCore core) async {
    final sources = await core.importSources();
    final current = await core.importsCurrent();
    final past = await core.importsPast();
    if (!mounted) return;
    setState(() {
      _sources = sources;
      _current = current;
      _past = past;
    });
  }

  bool get _running => _current.any((s) => s.stage == 'running');

  List<Widget> _actions() {
    final startable = _sources.where((s) => s.startable && _forms.contains(s.owner)).toList();
    if (startable.isEmpty) return const [];
    if (startable.length == 1) {
      return [
        HeaderIconAction(
          icon: AppIconType.plus,
          label: 'New import',
          onTap: () => _openImport(context, widget.model, startable.first.owner),
        ),
      ];
    }
    return [
      ActionMenuButton(
        semanticLabel: 'New import',
        actions: () => [
          for (final s in startable) SheetAction(key: s.owner, label: s.label, icon: AppIconType.download),
        ],
        onSelected: (owner) => _openImport(context, widget.model, owner),
        builder: (context, open) => HeaderIconAction(icon: AppIconType.plus, label: 'New import', onTap: open),
      ),
    ];
  }

  @override
  Widget build(BuildContext context) {
    return AppScreen(
      header: AppHeader(
        title: 'Imports',
        onBack: Navigator.of(context).canPop() ? AppHeader.popOf(context) : null,
        baseContextActions: _actions(),
      ),
      body: _current.isEmpty && _past.isEmpty
          ? const MessageState('No imports yet')
          : ListView(
              padding: EdgeInsets.fromLTRB(
                AppSpacing.lg,
                0,
                AppSpacing.lg,
                PhoneTabShell.roomBelow(context, other: AppSpacing.xxxl),
              ),
              children: [
                if (_current.isNotEmpty)
                  ItemGroup('Current', [
                    for (final state in _current)
                      InteractiveItem(
                        onTap: () => _openImport(context, widget.model, state.owner),
                        child: _CurrentRow(state: state),
                      ),
                  ]),
                if (_past.isNotEmpty)
                  ItemGroup('Past imports', [
                    for (final record in _past)
                      _RecordRow(key: ValueKey(record.id), model: widget.model, record: record, running: _running),
                  ]),
              ],
            ),
    );
  }
}

class _CurrentRow extends StatelessWidget {
  const _CurrentRow({required this.state});

  final ImportStateInfo state;

  @override
  Widget build(BuildContext context) {
    final running = state.stage == 'running';
    final status = running
        ? (state.stopping ? 'Stopping…' : (!state.measurable ? 'Discovering files…' : 'Importing'))
        : _outcomeLabel(state.outcome);
    final progress = [
      '${state.filesDone} / ${state.filesTotal} files',
      if (state.bytesDone > 0) formatBytes(state.bytesDone),
    ].join(' · ');
    return Semantics(
      hint: status,
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: AppSpacing.md),
        child: Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(state.title, style: AppText.row()),
                  const SizedBox(height: AppSpacing.xs),
                  if (running && !state.stopping && state.measurable)
                    AppProgressBar(value: state.fraction, detail: progress, label: 'Import progress')
                  else
                    Text(status, style: AppText.caption(color: AppColors.inkDim)),
                ],
              ),
            ),
            const SizedBox(width: AppSpacing.lg),
            AppIcon(AppIconType.chevronRight, size: 14, color: AppColors.inkFaint),
          ],
        ),
      ),
    );
  }
}

class _RecordRow extends StatefulWidget {
  const _RecordRow({super.key, required this.model, required this.record, required this.running});

  final PhotosModel model;
  final ImportRecordInfo record;
  final bool running;

  @override
  State<_RecordRow> createState() => _RecordRowState();
}

class _RecordRowState extends State<_RecordRow> {
  bool _starting = false;
  String? _retryError;

  Future<void> _retryNow() async {
    setState(() {
      _starting = true;
      _retryError = null;
    });
    final started = await _retry(widget.model, widget.record.owner, widget.record.id);
    if (!mounted) return;
    setState(() {
      _starting = false;
      if (!started) _retryError = _retryFailed;
    });
  }

  @override
  Widget build(BuildContext context) {
    final r = widget.record;
    final figures = [
      if (r.imported > 0) '${r.imported} imported',
      if (r.alreadyThere > 0) '${r.alreadyThere} already there',
      if (r.failed > 0) '${r.failed} failed',
      if (r.bytes > 0) formatBytes(r.bytes),
    ];
    final failed = r.outcome == 'failed';
    final error = r.error;
    final retryError = _retryError;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: AppSpacing.md),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(r.title, style: AppText.row()),
                if (figures.isNotEmpty) Text(figures.join(' · '), style: AppText.caption(color: AppColors.inkDim)),
                if (failed && error != null) Text(error, style: AppText.caption(color: AppColors.alert)),
                if (retryError != null) Text(retryError, style: AppText.caption(color: AppColors.alert)),
              ],
            ),
          ),
          const SizedBox(width: AppSpacing.lg),
          Column(
            crossAxisAlignment: CrossAxisAlignment.end,
            children: [
              Text(
                r.outcome == 'finished'
                    ? _endedLabel(r.endedMs)
                    : '${_outcomeLabel(r.outcome)} · ${_endedLabel(r.endedMs)}',
                style: AppText.caption(color: failed ? AppColors.alert : AppColors.inkDim),
              ),
              if (failed && r.canRetry)
                Padding(
                  padding: const EdgeInsets.only(top: AppSpacing.sm),
                  child: PillButton(
                    label: _starting ? 'Starting…' : 'Retry failed',
                    kind: PillButtonKind.secondary,
                    onPressed: !_starting && !widget.running ? _retryNow : null,
                  ),
                ),
            ],
          ),
        ],
      ),
    );
  }
}

/// An import's own screen: its form while idle, its progress while it runs and its result once it
/// has ended. The form is the importer's own.
class ImportScreen extends StatefulWidget {
  const ImportScreen({
    super.key,
    required this.model,
    required this.owner,
    required this.idleTitle,
    this.busyTitle,
    this.form,
    this.footer,
    this.onBack,
    this.onDone,
    this.onStarted,
  });

  final PhotosModel model;
  final String owner;
  final String idleTitle;

  /// The header title while running and when done; the import's own by default.
  final String? Function()? busyTitle;
  final Widget? form;
  final Widget? footer;

  /// Back while idle; leaves the screen by default.
  final VoidCallback? onBack;

  /// Run after the result is dismissed; back by default.
  final VoidCallback? onDone;

  /// Hands the form a way to read the import again once it has started one.
  final ValueSetter<VoidCallback>? onStarted;

  @override
  State<ImportScreen> createState() => _ImportScreenState();
}

class _ImportScreenState extends State<ImportScreen> with _ImportsReading {
  ImportStateInfo? _state;
  String? _retryError;

  @override
  SessionModel get session => widget.model.session;

  @override
  void initState() {
    super.initState();
    widget.onStarted?.call(reload);
    startReading();
  }

  @override
  void dispose() {
    stopReading();
    super.dispose();
  }

  @override
  Future<void> read(VaultCore core) async {
    final state = await core.importState(owner: widget.owner);
    if (mounted) setState(() => _state = state);
  }

  void _pop() => Navigator.of(context).maybePop();

  Future<void> _done() async {
    try {
      await session.core?.importDismiss(owner: widget.owner);
    } catch (_) {}
    final onDone = widget.onDone;
    if (onDone != null) {
      onDone();
    } else {
      _pop();
    }
  }

  Future<void> _retryNow() async {
    final id = _state?.lastRecord?.id;
    final ok = id != null && await _retry(widget.model, widget.owner, id);
    if (mounted) setState(() => _retryError = ok ? null : _retryFailed);
  }

  @override
  Widget build(BuildContext context) {
    final state = _state;
    final idle = state == null || state.stage == 'idle';
    final title = idle ? widget.idleTitle : (widget.busyTitle?.call() ?? state.title);
    final Widget content = switch (state?.stage) {
      'running' => _RunningView(
        state: state!,
        onWorkers: (n) => session.core?.importSetWorkers(owner: widget.owner, workers: n),
      ),
      'done' => ListView(
        padding: const EdgeInsets.all(AppSpacing.lg),
        children: [
          _DoneView(
            state: state!,
            retryError: _retryError,
            onRetry: state.lastRecord?.canRetry == true ? _retryNow : null,
            onDone: _done,
          ),
        ],
      ),
      _ => ListView(padding: const EdgeInsets.all(AppSpacing.lg), children: [?widget.form]),
    };
    final footer = widget.footer;
    return AppScreen(
      header: AppHeader(title: title, onBack: idle && widget.onBack != null ? widget.onBack : _pop),
      body: Column(
        children: [
          Expanded(child: content),
          if (state?.stage == 'running')
            Padding(
              padding: EdgeInsets.fromLTRB(
                AppSpacing.lg,
                AppSpacing.lg,
                AppSpacing.lg,
                PhoneTabShell.roomBelow(context, other: AppSpacing.lg),
              ),
              child: Row(
                children: [
                  const Spacer(),
                  PillButton(
                    label: state!.stopping ? 'Stopping…' : 'Stop import',
                    kind: PillButtonKind.destructive,
                    onPressed: state.stopping ? null : () => session.core?.importStop(owner: widget.owner),
                  ),
                ],
              ),
            )
          else if (idle && footer != null)
            Padding(
              padding: EdgeInsets.fromLTRB(
                AppSpacing.lg,
                AppSpacing.lg,
                AppSpacing.lg,
                PhoneTabShell.roomBelow(context, other: AppSpacing.lg),
              ),
              child: Row(children: [footer, const Spacer()]),
            ),
        ],
      ),
    );
  }
}

class ImportStat extends StatelessWidget {
  const ImportStat({super.key, required this.label, required this.value});

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: Padding(
      padding: const EdgeInsets.symmetric(vertical: 2),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.baseline,
        textBaseline: TextBaseline.alphabetic,
        children: [
          SizedBox(
            width: 120,
            child: Text(label, style: AppText.data(color: AppColors.inkFaint)),
          ),
          Expanded(child: Text(value, style: AppText.data())),
        ],
      ),
    ),
  );
}

class ImportLabel extends StatelessWidget {
  const ImportLabel(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: AppSpacing.lg, bottom: AppSpacing.xs),
    child: Text(text, style: AppText.caption()),
  );
}

/// Every import's screen while it runs: the heading with a progress bar beside it, what it is
/// doing, the figures, how many files at once and the files in flight.
class _RunningView extends StatelessWidget {
  const _RunningView({required this.state, required this.onWorkers});

  final ImportStateInfo state;
  final ValueChanged<int> onWorkers;

  @override
  Widget build(BuildContext context) {
    final bytes = state.bytesTotal > 0
        ? '${formatBytes(state.bytesDone)} / ${formatBytes(state.bytesTotal)}'
        : formatBytes(state.bytesDone);
    final note = state.stopping ? 'Finishing what is in flight, then stopping.' : state.note;
    final heading = state.discovering ? 'Discovering files' : 'Importing';
    return ListView(
      padding: const EdgeInsets.all(AppSpacing.lg),
      children: [
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(heading, style: AppText.heading()),
            const SizedBox(width: AppSpacing.lg),
            Expanded(
              child: Padding(
                padding: const EdgeInsets.only(top: 10),
                child: AppProgressBar(
                  value: state.measurable ? state.fraction : 0,
                  detail: state.measurable
                      ? '${state.filesDone} / ${state.filesTotal} files · $bytes'
                      : '${state.filesTotal} files found',
                  label: heading,
                ),
              ),
            ),
          ],
        ),
        if (note != null && note.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(top: AppSpacing.xs),
            child: Text(note, style: AppText.caption(color: AppColors.inkFaint)),
          ),
        const SizedBox(height: AppSpacing.lg),
        ImportStat(label: 'Imported', value: '${state.imported}'),
        ImportStat(label: 'Already there', value: '${state.alreadyThere}'),
        ImportStat(label: 'Failed', value: '${state.failed}'),
        ImportStat(label: 'Uploaded', value: '${state.sent}'),
        if (!state.stopping && state.maxWorkers > 1)
          WorkersSlider(value: state.workers, max: state.maxWorkers, onChanged: onWorkers),
        Padding(
          padding: const EdgeInsets.only(top: AppSpacing.lg),
          child: _FileList(files: state.files),
        ),
      ],
    );
  }
}

/// How many files an import works on at once, before it starts and while it runs.
class WorkersSlider extends StatefulWidget {
  const WorkersSlider({super.key, required this.value, required this.max, required this.onChanged});

  final int value;
  final int max;
  final ValueChanged<int> onChanged;

  @override
  State<WorkersSlider> createState() => _WorkersSliderState();
}

class _WorkersSliderState extends State<WorkersSlider> {
  late double _shown = widget.value.toDouble();

  @override
  Widget build(BuildContext context) {
    final top = (widget.max < 2 ? 2 : widget.max).toDouble();
    return Padding(
      padding: const EdgeInsets.only(top: AppSpacing.lg),
      child: Row(
        children: [
          Text('Files at once', style: AppText.caption()),
          Expanded(
            child: Semantics(
              label: 'Files at once',
              value: '${_shown.round()}',
              child: SliderTheme(
                data: SliderThemeData(activeTrackColor: AppColors.cipher, thumbColor: AppColors.cipher),
                child: Slider(
                  value: _shown.clamp(1, top),
                  min: 1,
                  max: top,
                  divisions: (top - 1).round(),
                  onChanged: (v) {
                    setState(() => _shown = v);
                    widget.onChanged(v.round());
                  },
                ),
              ),
            ),
          ),
          SizedBox(
            width: 24,
            child: Text('${_shown.round()}', style: AppText.data(), textAlign: TextAlign.right),
          ),
        ],
      ),
    );
  }
}

class _FileList extends StatelessWidget {
  const _FileList({required this.files});

  final List<ImportFileInfo> files;

  static String _status(String state) => switch (state) {
    'downloading' => 'Downloading',
    'preparing' => 'Preparing',
    'enriching' => 'Enriching',
    'chunking' => 'Preparing upload',
    'uploading' => 'Uploading',
    _ => 'Failed',
  };

  Widget _line(ImportFileInfo row) {
    final error = row.error;
    return Semantics(
      label: '${row.name}, ${_status(row.state)}${error == null ? '' : ': $error'}',
      excludeSemantics: true,
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: AppSpacing.md),
        child: Row(
          children: [
            Expanded(
              child: Text(
                row.name,
                style: AppText.data(),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                textDirection: TextDirection.rtl,
              ),
            ),
            const SizedBox(width: AppSpacing.md),
            if (row.state == 'failed')
              ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 200),
                child: Text(
                  error ?? 'Failed',
                  style: AppText.data(color: AppColors.alert),
                  textAlign: TextAlign.right,
                ),
              )
            else
              SizedBox(
                width: 160,
                child: AppProgressBar(value: row.fraction, detail: _status(row.state), label: row.name),
              ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final active = files.where((f) => f.state != 'failed').toList();
    final failed = files.where((f) => f.state == 'failed').toList();
    return Column(
      children: [
        if (active.isNotEmpty) ItemGroup('In progress', [for (final f in active) _line(f)]),
        if (failed.isNotEmpty) ItemGroup('Failed files', [for (final f in failed) _line(f)]),
      ],
    );
  }
}

/// Every import's screen once a run has ended: how it ended, the figures, the first problems,
/// Done.
class _DoneView extends StatelessWidget {
  const _DoneView({required this.state, required this.retryError, required this.onRetry, required this.onDone});

  final ImportStateInfo state;
  final String? retryError;
  final VoidCallback? onRetry;
  final VoidCallback onDone;

  static const _shown = 15;

  @override
  Widget build(BuildContext context) {
    final record = state.lastRecord;
    final imported = record?.imported ?? state.imported;
    final there = record?.alreadyThere ?? state.alreadyThere;
    final failed = record?.failed ?? state.failed;
    final outcome = record?.outcome ?? state.outcome;
    final error = state.error;
    final retryError = this.retryError;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Padding(
          padding: const EdgeInsets.only(bottom: AppSpacing.md),
          child: Text(
            outcome == 'failed' ? 'Import failed' : (outcome == 'stopped' ? 'Stopped' : 'Finished'),
            style: AppText.heading(),
          ),
        ),
        if (error != null)
          Padding(
            padding: const EdgeInsets.only(bottom: AppSpacing.sm),
            child: Text(error, style: AppText.body(color: AppColors.alert)),
          ),
        ImportStat(label: 'Imported', value: '$imported'),
        ImportStat(label: 'Already there', value: '$there'),
        ImportStat(label: 'Failed', value: '$failed'),
        for (final stat in state.extra) ImportStat(label: stat.label, value: stat.value),
        if (error != null || state.stopped || failed > 0)
          Padding(
            padding: const EdgeInsets.only(top: AppSpacing.md),
            child: Text(
              'Run the import again to continue or retry what failed.',
              style: AppText.body(color: AppColors.inkDim),
            ),
          ),
        if (state.problems.isNotEmpty) ...[
          const ImportLabel('Problems'),
          for (final line in state.problems.take(_shown))
            Padding(
              padding: const EdgeInsets.only(bottom: 4),
              child: Text(line, style: AppText.data(color: AppColors.alert)),
            ),
          if (state.problems.length > _shown)
            Text(
              'and ${state.problems.length - _shown} more (see the log)',
              style: AppText.caption(color: AppColors.inkFaint),
            ),
        ],
        if (retryError != null)
          Padding(
            padding: const EdgeInsets.only(top: AppSpacing.md),
            child: Text(retryError, style: AppText.body(color: AppColors.alert)),
          ),
        Padding(
          padding: const EdgeInsets.only(top: AppSpacing.xxl),
          child: Row(
            children: [
              const Spacer(),
              PillButton(label: 'Done', kind: PillButtonKind.secondary, onPressed: onDone),
              if (onRetry != null) ...[
                const SizedBox(width: AppSpacing.sm),
                PillButton(label: 'Retry failed', onPressed: onRetry),
              ],
            ],
          ),
        ),
      ],
    );
  }
}

/// Imports an Immich library into the open vault: connect, then choose what to bring in. Safe to
/// run again: whatever is already imported is recognised and skipped. The run belongs to the
/// core, so leaving this screen leaves it going.
class ImmichImportScreen extends StatefulWidget {
  const ImmichImportScreen({super.key, required this.model});

  final PhotosModel model;

  @override
  State<ImmichImportScreen> createState() => _ImmichImportScreenState();
}

class _ImmichImportScreenState extends State<ImmichImportScreen> {
  final _url = TextEditingController();
  final _apiKey = TextEditingController();
  final _email = TextEditingController();
  final _password = TextEditingController();
  final _pin = TextEditingController();
  int _authMode = 0;
  bool _timeline = true;
  bool _archived = true;
  bool _albums = true;
  bool _hidden = false;
  int _workers = 10;
  List<ImmichAlbumInfo>? _albumList;
  String? _albumError;
  Set<String> _picked = {};
  String? _error;
  bool _checking = false;
  int _step = 0;
  String? _who;
  int _albumsRead = 0;
  VoidCallback? _reload;

  PhotosApp? get _app => widget.model.app;

  @override
  void initState() {
    super.initState();
    for (final c in [_url, _pin]) {
      c.addListener(() => setState(() {}));
    }
    _loadSaved();
  }

  @override
  void dispose() {
    _albumsRead++;
    if (_step == 1) _app?.immichDisconnect();
    for (final c in [_url, _apiKey, _email, _password, _pin]) {
      c.dispose();
    }
    super.dispose();
  }

  Future<void> _loadSaved() async {
    final app = _app;
    if (app == null) return;
    try {
      final saved = await app.immichSaved();
      if (!mounted) return;
      if (_url.text.isEmpty) _url.text = saved.serverUrl;
      if (_apiKey.text.isEmpty) _apiKey.text = saved.apiKey;
      if (_email.text.isEmpty) _email.text = saved.email;
    } catch (_) {}
  }

  String _hostOf(String server) {
    final rest = server.split('://').last;
    final name = rest.split(RegExp(r'[/:?#]')).first;
    return name.isEmpty ? server : name;
  }

  String get _host => _hostOf(_url.text.trim());
  bool get _wantsLocked => _authMode == 1 && _pin.text.trim().isNotEmpty;
  bool get _albumsWanted => _albums && (_albumList == null || _picked.isNotEmpty);
  bool get _allEligibleOn => _timeline && _archived && _albums && (!_wantsLocked || _hidden);
  bool get _nothingChosen => !_timeline && !_archived && !_albumsWanted && !(_wantsLocked && _hidden);
  String get _idleTitle => _step == 1 ? 'immich@$_host' : 'Import from Immich';

  void _back() {
    if (_step == 1) {
      _albumsRead++;
      setState(() => _step = 0);
    } else {
      Navigator.of(context).maybePop();
    }
  }

  Future<void> _connect() async {
    final server = _url.text.trim();
    String? problem;
    if (server.isEmpty) {
      problem = 'Enter the address of your Immich server.';
    } else if (_authMode == 0 && _apiKey.text.trim().isEmpty) {
      problem = 'Enter an API key.';
    } else if (_authMode == 1 && (_email.text.trim().isEmpty || _password.text.isEmpty)) {
      problem = 'Enter your Immich email and password.';
    }
    if (problem != null) {
      setState(() => _error = problem);
      return;
    }
    final app = _app;
    if (app == null) return;
    setState(() {
      _checking = true;
      _error = null;
    });
    final request = ImmichConnectInfo(
      serverUrl: server,
      mode: _authMode == 0 ? 'key' : 'login',
      apiKey: _apiKey.text.trim(),
      email: _email.text.trim(),
      password: _password.text,
      pin: _wantsLocked ? _pin.text.trim() : null,
    );
    try {
      final name = await app.immichConnect(request: request);
      if (!mounted) return;
      setState(() {
        _who = name;
        _albumList = null;
        _albumError = null;
        if (!_wantsLocked) _hidden = false;
        _step = 1;
      });
      _loadAlbums(app);
    } catch (e) {
      if (mounted) setState(() => _error = 'Could not connect: ${SessionModel.describe(e)}');
    }
    if (mounted) setState(() => _checking = false);
  }

  Future<void> _loadAlbums(PhotosApp app) async {
    final read = ++_albumsRead;
    try {
      final list = await app.immichAlbums();
      if (!mounted || read != _albumsRead) return;
      setState(() {
        _albumList = list;
        _picked = {for (final a in list) a.id};
      });
    } catch (e) {
      if (mounted && read == _albumsRead) setState(() => _albumError = SessionModel.describe(e));
    }
  }

  Future<void> _begin() async {
    final app = _app;
    if (app == null) return;
    final list = _albumList;
    final some = _albumsWanted && list != null && _picked.length < list.length;
    final locked = _wantsLocked && _hidden;
    final request = ImmichBeginInfo(
      serverUrl: _url.text.trim(),
      timeline: _timeline,
      archived: _archived,
      locked: locked,
      albums: _albumsWanted,
      albumIds: some ? _picked.toList() : null,
      albumNames: some
          ? [
              for (final a in list)
                if (_picked.contains(a.id)) a.name,
            ]
          : null,
      pin: locked ? _pin.text.trim() : null,
      workers: _workers,
    );
    try {
      await app.immichBegin(request: request);
      if (!mounted) return;
      setState(() => _step = 0);
      _reload?.call();
    } catch (e) {
      widget.model.session.showToast("Couldn't start the import: ${SessionModel.describe(e)}");
    }
  }

  void _toggle(String id, bool on) => setState(() => on ? _picked.add(id) : _picked.remove(id));

  Widget _field(TextEditingController c, String placeholder, {bool secret = false}) => Padding(
    padding: const EdgeInsets.only(top: AppSpacing.sm),
    child: Semantics(
      label: placeholder,
      child: AppTextField(controller: c, placeholder: placeholder, obscureText: secret, autocorrect: false),
    ),
  );

  Widget _connectForm() => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Text(
        'Copies your photos, videos, live photos, favorites and albums into this vault. It is safe to run again: anything already imported is skipped.',
        style: AppText.row(color: AppColors.inkDim),
      ),
      const ImportLabel('Server'),
      Semantics(
        label: 'Server',
        child: AppTextField(controller: _url, placeholder: 'https://immich.example.com', autocorrect: false),
      ),
      const ImportLabel('Sign in with'),
      Row(
        children: [
          for (final (i, label) in ['API key', 'Email and password'].indexed) ...[
            if (i > 0) const SizedBox(width: AppSpacing.sm),
            PillButton(
              label: label,
              kind: i == _authMode ? PillButtonKind.primary : PillButtonKind.secondary,
              onPressed: () => setState(() => _authMode = i),
            ),
          ],
        ],
      ),
      const SizedBox(height: AppSpacing.xs),
      if (_authMode == 0)
        _field(_apiKey, 'API key', secret: true)
      else ...[
        _field(_email, 'Email'),
        _field(_password, 'Password', secret: true),
        _field(_pin, 'Locked folder PIN (optional)', secret: true),
        Padding(
          padding: const EdgeInsets.only(top: AppSpacing.sm),
          child: Text(
            'With a PIN, the locked folder becomes a separate "Hidden" library. An API key can\'t open it.',
            style: AppText.caption(color: AppColors.inkFaint),
          ),
        ),
      ],
      if (_error != null)
        Padding(
          padding: const EdgeInsets.only(top: AppSpacing.lg),
          child: Text(_error!, style: AppText.row(color: AppColors.alert)),
        ),
    ],
  );

  Widget _albumPicker() {
    final list = _albumList;
    final caption = AppText.caption(color: AppColors.inkFaint);
    if (list == null) {
      final error = _albumError;
      return Padding(
        padding: const EdgeInsets.only(top: AppSpacing.sm),
        child: Text(
          error == null ? 'Reading albums…' : 'Could not list the albums ($error), so all of them will be imported.',
          style: caption,
        ),
      );
    }
    if (list.isEmpty) {
      return Padding(
        padding: const EdgeInsets.only(top: AppSpacing.sm),
        child: Text('This server has no albums.', style: caption),
      );
    }
    return Padding(
      padding: const EdgeInsets.only(top: AppSpacing.sm),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Text('${_picked.length} of ${list.length} albums', style: AppText.caption(color: AppColors.inkDim)),
              const Spacer(),
              PillButton(
                label: 'All',
                kind: PillButtonKind.tertiary,
                onPressed: () => setState(() => _picked = {for (final a in list) a.id}),
              ),
              PillButton(label: 'None', kind: PillButtonKind.tertiary, onPressed: () => setState(() => _picked = {})),
            ],
          ),
          ItemGroup(null, [
            for (final album in list)
              SettingsSwitchRow(
                title: '${album.name} · ${album.assetCount}',
                value: _picked.contains(album.id),
                onChanged: (v) => _toggle(album.id, v),
              ),
          ]),
        ],
      ),
    );
  }

  Widget _scopeForm() => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Text('Connected as ${_who ?? ''}. Choose what to bring in.', style: AppText.row(color: AppColors.inkDim)),
      const ImportLabel('Everything'),
      SettingsSwitchRow(
        title: 'All',
        subtitle: 'Timeline, archive, albums, and the locked folder if a PIN was given.',
        value: _allEligibleOn,
        onChanged: (v) => setState(() {
          _timeline = v;
          _archived = v;
          _albums = v;
          if (_wantsLocked) _hidden = v;
        }),
      ),
      const ImportLabel('Or pick'),
      SettingsSwitchRow(
        title: 'Timeline',
        subtitle: 'The main library: everything that is not archived or locked.',
        value: _timeline,
        onChanged: (v) => setState(() => _timeline = v),
      ),
      SettingsSwitchRow(
        title: 'Archive',
        subtitle: 'Archived items become a separate "Archived" library, kept out of the main timeline.',
        value: _archived,
        onChanged: (v) => setState(() => _archived = v),
      ),
      SettingsSwitchRow(
        title: 'Albums',
        subtitle: 'Recreated as albums, with their photos brought in if they are not already.',
        value: _albums,
        onChanged: (v) => setState(() => _albums = v),
      ),
      if (_albums) _albumPicker(),
      SettingsSwitchRow(
        title: 'Hidden',
        subtitle: _wantsLocked
            ? 'The locked folder, into a separate "Hidden" library.'
            : 'Needs the locked-folder PIN: go back and sign in with email and password, then enter it.',
        value: _hidden && _wantsLocked,
        enabled: _wantsLocked,
        onChanged: (v) => setState(() => _hidden = v),
      ),
      WorkersSlider(value: _workers, max: 32, onChanged: (n) => _workers = n),
    ],
  );

  @override
  Widget build(BuildContext context) {
    return ImportScreen(
      model: widget.model,
      owner: 'immich',
      idleTitle: _idleTitle,
      busyTitle: () => 'immich@${_app?.immichHost() ?? _host}',
      form: _step == 0 ? _connectForm() : _scopeForm(),
      footer: _step == 0
          ? PillButton(label: _checking ? 'Connecting…' : 'Continue', onPressed: _checking ? null : _connect)
          : PillButton(label: 'Start import', onPressed: _nothingChosen ? null : _begin),
      onBack: _back,
      onStarted: (reload) => _reload = reload,
    );
  }
}
