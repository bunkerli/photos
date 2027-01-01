import 'dart:async';

import 'package:flutter/material.dart' show Tooltip;
import 'package:flutter/widgets.dart';

import '../app/build_flags.dart';
import '../app/session_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_platform.dart';
import '../theme/app_route.dart';
import '../theme/app_text.dart';
import '../ui/formats.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/app_text_field.dart';
import '../widgets/phone_tab_shell.dart';
import '../widgets/pill_button.dart';
import '../widgets/progress_bar.dart';
import '../widgets/segmented_pill.dart';
import '../widgets/settings_layout.dart';
import '../widgets/sheets.dart';
import '../widgets/store_diagnostics_panel.dart';

const _months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

/// "3:42 PM, Sep 18", with the year when it is not this one.
String formatClockAndDate(int milliseconds) {
  final d = DateTime.fromMillisecondsSinceEpoch(milliseconds);
  final hour = d.hour % 12 == 0 ? 12 : d.hour % 12;
  final clock = '$hour:${d.minute.toString().padLeft(2, '0')} ${d.hour < 12 ? 'AM' : 'PM'}';
  final date = '${_months[d.month - 1]} ${d.day}';
  return d.year == DateTime.now().year ? '$clock, $date' : '$clock, $date, ${d.year}';
}

/// The Sync page: this device's mirror switches, the account's mirrors and, in debug builds, what
/// the background work is doing and the store's diagnostics. The mirrors and activities are read
/// again whenever the core says they changed, at most once per 250 ms while changes keep coming.
class SyncScreen extends StatefulWidget {
  const SyncScreen({super.key, required this.session, this.appGroups});

  final SessionModel session;

  /// The app's own groups, after Mirrors.
  final Widget? appGroups;

  @override
  State<SyncScreen> createState() => _SyncScreenState();
}

class _SyncScreenState extends State<SyncScreen> {
  VaultCore? _core;
  List<MirrorInfo> _mirrors = const [];
  List<ActivityInfo> _activities = const [];
  final _busy = <String>{};
  bool _reading = false;
  bool _again = false;
  Timer? _throttle;
  bool _held = false;
  bool _disposed = false;

  SessionModel get session => widget.session;

  @override
  void initState() {
    super.initState();
    final core = session.core;
    if (core == null) return;
    _core = core;
    core.watchMirrors(listenerChanged: _changed);
    core.watchActivities(listenerChanged: _changed);
    core.mirrorsRefresh();
    session.addListener(_sessionChanged);
    _reload();
  }

  @override
  void dispose() {
    _disposed = true;
    _throttle?.cancel();
    session.removeListener(_sessionChanged);
    _core?.unwatchMirrors();
    _core?.unwatchActivities();
    super.dispose();
  }

  void _sessionChanged() {
    if (!_disposed) setState(() {});
  }

  void _changed() {
    if (_disposed) return;
    if (_throttle != null) {
      _held = true;
      return;
    }
    _reload();
    _throttle = Timer(const Duration(milliseconds: 250), () {
      _throttle = null;
      if (_held) {
        _held = false;
        _changed();
      }
    });
  }

  Future<void> _reload() async {
    final core = _core;
    if (core == null || _disposed) return;
    if (_reading) {
      _again = true;
      return;
    }
    _reading = true;
    try {
      final mirrors = await core.mirrors();
      final activities = await core.activities();
      if (!_disposed) {
        setState(() {
          _mirrors = mirrors;
          _activities = activities;
        });
      }
    } catch (_) {
    } finally {
      _reading = false;
      if (_again && !_disposed) {
        _again = false;
        _reload();
      }
    }
  }

  /// The one activity shown: foreground work first, then incoming changes, then outgoing ones.
  ActivityInfo? get _shown {
    final job = _activities.lastWhere((a) => a.kind == 'job' && a.state == 'running', orElse: () => _none);
    if (!identical(job, _none)) return job;
    for (final kind in ['syncDownload', 'syncUpload']) {
      for (final a in _activities) {
        if (a.kind == kind && a.state == 'running') return a;
      }
    }
    return null;
  }

  static const _none = ActivityInfo(id: '', kind: '', description: '', state: '', canRunNow: false, canStop: false);

  void _openForm(String? slot) => Navigator.of(context).push(
    AppRoute(
      builder: (_) => MirrorFormScreen(
        session: session,
        slot: slot,
        destination: slot == null ? null : _mirrors.where((m) => m.slot == slot).firstOrNull?.destination,
        onSaved: _reload,
      ),
    ),
  );

  Future<void> _remove(MirrorInfo mirror) async {
    final core = _core;
    if (core == null) return;
    final ok = await showConfirmDialog(
      context,
      title: 'Remove the mirror?',
      message:
          'Every device forgets ${mirror.label ?? 'this mirror'} and stops copying to it. What is already there stays there. To stop for now and pick up later, use Pause.',
      confirmLabel: 'Remove mirror',
      destructive: true,
    );
    if (!ok) return;
    setState(() => _busy.add(mirror.slot));
    try {
      await core.mirrorRemove(slot: mirror.slot);
      await _reload();
    } catch (_) {
      session.showToast("Couldn't remove the mirror");
    }
    if (!_disposed) setState(() => _busy.remove(mirror.slot));
  }

  @override
  Widget build(BuildContext context) {
    final settings = session.deviceSettings;
    final shown = _shown;
    return AppScreen(
      header: AppHeader(title: 'Sync', onBack: Navigator.of(context).canPop() ? AppHeader.popOf(context) : null),
      body: ListView(
        padding: settingsBoxPadding.copyWith(bottom: PhoneTabShell.roomBelow(context, other: AppSpacing.xxl)),
        children: [
          if (_mirrors.isNotEmpty && settings != null)
            ItemGroup('This device', [
              SettingsSwitchRow(
                title: 'Mirror from this device',
                value: settings.mirrorFromDevice,
                onChanged: (v) => session.updateDeviceSettings(settings.copyWith(mirrorFromDevice: v)),
              ),
            ]),
          ItemGroup('Mirrors', [
            if (_mirrors.isEmpty)
              Padding(
                padding: settingsRowPadding,
                child: Text('No mirrors', style: AppText.row(color: AppColors.inkDim)),
              )
            else
              for (final mirror in _mirrors)
                InteractiveItem(
                  onTap: () => _openForm(mirror.slot),
                  child: _MirrorPanel(
                    mirror: mirror,
                    busy: _busy.contains(mirror.slot),
                    actions: (settings?.mirrorFromDevice ?? false) && mirror.state != 'off',
                    onResume: () => _core?.mirrorResume(slot: mirror.slot),
                    onPause: () => _core?.mirrorPause(slot: mirror.slot),
                    onNow: () => _core?.mirrorNow(),
                    onChange: () => _openForm(mirror.slot),
                    onRemove: () => _remove(mirror),
                  ),
                ),
            InteractiveItem(
              onTap: () => _openForm(null),
              child: Padding(
                padding: settingsRowPadding,
                child: Row(
                  children: [
                    AppIcon(AppIconType.plus, size: 18, color: AppColors.cipher),
                    const SizedBox(width: AppSpacing.sm),
                    Text('Add a mirror', style: AppText.row(color: AppColors.cipher)),
                  ],
                ),
              ),
            ),
          ]),
          ?widget.appGroups,
          if (BuildFlags.isDebug) ...[
            ItemGroup('Activity', [
              if (shown != null)
                _ActivityRow(
                  activity: shown,
                  onStop: () => _core?.activityStop(id: shown.id),
                  onRunNow: () => _core?.activityRunNow(id: shown.id),
                )
              else
                Padding(
                  padding: settingsRowPadding,
                  child: Text('Nothing is happening right now', style: AppText.row(color: AppColors.inkDim)),
                ),
            ]),
            if (_core case final core?) StoreDiagnosticsPanel(load: core.storeDiagnostics),
          ],
        ],
      ),
    );
  }
}

/// A small square icon button on a row: 32 on desktop, 44 on the phone.
class _IconPill extends StatelessWidget {
  const _IconPill({required this.icon, required this.label, required this.onTap, this.enabled = true});

  final AppIconType icon;
  final String label;
  final VoidCallback onTap;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    final side = AppPlatform.isMobile ? 44.0 : 32.0;
    return Padding(
      padding: const EdgeInsets.only(left: AppSpacing.xs),
      child: Tooltip(
        message: label,
        child: Semantics(
          button: true,
          enabled: enabled,
          label: label,
          excludeSemantics: true,
          child: GestureDetector(
            onTap: enabled ? onTap : null,
            child: Container(
              width: side,
              height: side,
              decoration: BoxDecoration(color: AppColors.hairline, borderRadius: BorderRadius.circular(AppRadius.s)),
              child: Center(child: AppIcon(icon, size: 16, color: enabled ? AppColors.paper : AppColors.inkFaint)),
            ),
          ),
        ),
      ),
    );
  }
}

/// One mirror: where it is, what it is doing, how far behind it is, and what can be done to it.
class _MirrorPanel extends StatelessWidget {
  const _MirrorPanel({
    required this.mirror,
    required this.busy,
    required this.actions,
    required this.onResume,
    required this.onPause,
    required this.onNow,
    required this.onChange,
    required this.onRemove,
  });

  final MirrorInfo mirror;
  final bool busy;
  final bool actions;
  final VoidCallback onResume;
  final VoidCallback onPause;
  final VoidCallback onNow;
  final VoidCallback onChange;
  final VoidCallback onRemove;

  bool get _current => mirror.behind?.current ?? false;
  bool get _behindBy => mirror.behind != null && !mirror.behind!.current;

  String get _headline => switch (mirror.state) {
    'running' => 'Mirroring…',
    'waiting' => _current ? 'Up to date' : mirror.note ?? 'Waiting',
    'paused' => 'Paused',
    'off' => 'Off on this device',
    'error' => mirror.note ?? 'Something went wrong',
    'idle' => mirror.note ?? (_behindBy ? 'Behind' : 'Up to date'),
    _ => 'Not set up',
  };

  String? get _behindText {
    final behind = mirror.behind;
    if (behind == null) {
      if (mirror.checkingBehind) return 'Checking how far behind…';
      return mirror.behindNote == null ? null : "Couldn't check the mirror: ${mirror.behindNote}";
    }
    if (behind.current) return null;
    final count = behind.items?.toInt() ?? 0;
    var text = '$count ${count == 1 ? mirror.itemName : '${mirror.itemName}s'} · ${formatBytes(behind.bytes.toInt())}';
    final versions = behind.versions?.toInt();
    if (versions != null) text += ' · $versions ${versions == 1 ? 'version' : 'versions'}';
    text += ' behind';
    final seen = behind.seenAt;
    if (behind.cached && seen != null) {
      text += ' (as of ${formatClockAndDate(seen.toInt())}; ${mirror.behindNote ?? 'the mirror could not be asked'})';
    } else if (mirror.checkingBehind) {
      text += '…';
    }
    return text;
  }

  double? get _progress {
    final done = mirror.indexingDone, total = mirror.indexingTotal;
    if (done != null && total != null) return done / (total < 1 ? 1 : total);
    final pDone = mirror.progressDone, pTotal = mirror.progressTotal;
    if (pDone != null && pTotal != null) return pDone / (pTotal < 1 ? 1 : pTotal);
    return null;
  }

  String get _progressDetail {
    final done = mirror.indexingDone, total = mirror.indexingTotal;
    if (done != null && total != null) return "Reading the mirror's index · $done / $total";
    return mirror.preparingToUpload ? 'Preparing to upload' : 'Uploading';
  }

  String? get _detail {
    if (mirror.state == 'running') {
      if (mirror.indexingTotal != null) return null;
      final done = mirror.progressDone, total = mirror.progressTotal;
      if (done != null && total != null) return '${formatBytes(done.toInt())} / ${formatBytes(total.toInt())}';
      final sent = mirror.sentBytes?.toInt() ?? 0;
      return sent == 0 ? null : '${formatBytes(sent)} sent';
    }
    final at = mirror.mirroredCommitAt ?? mirror.last?.at;
    if (at == null) return null;
    final when = formatClockAndDate(at.toInt());
    final unconfirmed = (mirror.last?.unverified ?? 0) > 0 ? " · the store can't confirm uploads" : '';
    return _behindBy ? 'Synced up to $when$unconfirmed' : '$when$unconfirmed';
  }

  @override
  Widget build(BuildContext context) {
    final running = mirror.state == 'running';
    final behind = _behindText;
    final detail = _detail;
    final caption = AppText.caption(color: AppColors.inkDim);
    return Padding(
      padding: settingsRowPadding,
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(mirror.label ?? 'Mirror', style: AppText.row(), maxLines: 1, overflow: TextOverflow.ellipsis),
                const SizedBox(height: AppSpacing.xs),
                Text(
                  _headline,
                  style: AppText.caption(color: mirror.state == 'error' ? AppColors.alert : AppColors.inkDim),
                ),
                if (running)
                  Padding(
                    padding: const EdgeInsets.only(top: AppSpacing.xs),
                    child: AppProgressBar(value: _progress, detail: _progressDetail, label: 'Mirroring progress'),
                  ),
                if (behind != null && !running) Text(behind, style: caption),
                if (detail != null) Text(detail, style: caption),
              ],
            ),
          ),
          if (actions) ...[
            if (mirror.paused)
              _IconPill(icon: AppIconType.play, label: 'Resume', enabled: !busy, onTap: onResume)
            else ...[
              if (!_current)
                _IconPill(icon: AppIconType.refresh, label: 'Mirror now', enabled: !running && !busy, onTap: onNow),
              _IconPill(icon: AppIconType.pause, label: 'Pause', enabled: !busy, onTap: onPause),
            ],
          ],
          _IconPill(icon: AppIconType.pencil, label: 'Change', enabled: !busy, onTap: onChange),
          _IconPill(icon: AppIconType.close, label: 'Remove mirror', enabled: !busy, onTap: onRemove),
        ],
      ),
    );
  }
}

/// One piece of background work: what it is, how far it has got or why it waits, and Stop or
/// Run now.
class _ActivityRow extends StatelessWidget {
  const _ActivityRow({required this.activity, required this.onStop, required this.onRunNow});

  final ActivityInfo activity;
  final VoidCallback onStop;
  final VoidCallback onRunNow;

  @override
  Widget build(BuildContext context) {
    final a = activity;
    final done = a.progressDone?.toInt(), total = a.progressTotal?.toInt();
    final fraction = done != null && total != null && total > 0 ? (done / total).clamp(0.0, 1.0) : null;
    String? progressDetail;
    if (done != null && total != null) {
      final unit = a.progressUnit ?? '';
      progressDetail = unit == 'bytes'
          ? '${formatBytes(done)} / ${formatBytes(total)}'
          : '$done / $total${unit.isEmpty ? '' : ' $unit${total == 1 ? '' : 's'}'}';
    }
    final detail = switch (a.state) {
      'queued' => a.waitingFor,
      'failed' => a.error,
      'done' => 'Done',
      _ => null,
    };
    return Padding(
      padding: settingsRowPadding,
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(a.description, style: AppText.row()),
                if (a.state == 'running')
                  Padding(
                    padding: const EdgeInsets.only(top: AppSpacing.xs),
                    child: AppProgressBar(value: fraction, detail: progressDetail, label: a.description),
                  )
                else if (detail != null)
                  Text(detail, style: AppText.data(color: a.state == 'failed' ? AppColors.alert : AppColors.inkFaint)),
              ],
            ),
          ),
          if (a.state == 'running' && a.canStop)
            PillButton(label: 'Stop', kind: PillButtonKind.secondary, onPressed: onStop),
          if ((a.state == 'queued' || a.state == 'failed') && a.canRunNow)
            PillButton(
              label: a.state == 'failed' ? 'Try again' : 'Run now',
              kind: PillButtonKind.secondary,
              onPressed: onRunNow,
            ),
        ],
      ),
    );
  }
}

/// Where a mirror is: adds one, or changes the one in [slot]. Nothing is saved until the store
/// has been tried (its keys work and a small probe object can be written).
class MirrorFormScreen extends StatefulWidget {
  const MirrorFormScreen({super.key, required this.session, this.slot, this.destination, required this.onSaved});

  final SessionModel session;
  final String? slot;
  final MirrorDestinationInfo? destination;
  final VoidCallback onSaved;

  @override
  State<MirrorFormScreen> createState() => _MirrorFormScreenState();
}

class _MirrorFormScreenState extends State<MirrorFormScreen> {
  static const _packSizes = [0, 64, 256, 1024, 4096, 16384];

  late final _endpoint = TextEditingController(text: widget.destination?.endpoint ?? '');
  late final _region = TextEditingController(text: widget.destination?.region ?? '');
  late final _bucket = TextEditingController(text: widget.destination?.bucket ?? '');
  late final _prefix = TextEditingController(text: widget.destination?.prefix ?? '');
  late final _accessKey = TextEditingController(text: widget.destination?.accessKey ?? '');
  late final _secretKey = TextEditingController(text: widget.destination?.secretKey ?? '');
  late int _packKb = widget.destination?.packKb ?? 64;
  bool _busy = false;
  String? _result;
  bool _resultIsError = false;
  List<String> _missing = const ['endpoint'];
  int _checks = 0;

  List<TextEditingController> get _fields => [_endpoint, _region, _bucket, _prefix, _accessKey, _secretKey];

  MirrorDestinationInfo get _entered => MirrorDestinationInfo(
    endpoint: _endpoint.text,
    region: _region.text,
    bucket: _bucket.text,
    prefix: _prefix.text,
    accessKey: _accessKey.text,
    secretKey: _secretKey.text,
    packKb: _packKb,
  );

  @override
  void initState() {
    super.initState();
    for (final c in _fields) {
      c.addListener(_check);
    }
    _check();
  }

  @override
  void dispose() {
    for (final c in _fields) {
      c.dispose();
    }
    super.dispose();
  }

  Future<void> _check() async {
    final check = ++_checks;
    final missing = await mirrorMissing(input: _entered);
    if (mounted && check == _checks) setState(() => _missing = missing);
  }

  void _say(String text, {bool error = false}) => setState(() {
    _result = text;
    _resultIsError = error;
  });

  Future<void> _test() async {
    final core = widget.session.core;
    if (core == null) return;
    setState(() {
      _busy = true;
      _result = null;
    });
    try {
      final held = (await core.mirrorTest(input: _entered)).toInt();
      _say(
        held == 0
            ? 'Works. The bucket has no mirror yet.'
            : 'Works. It holds $held ${held == 1 ? 'version' : 'versions'} so far.',
      );
    } catch (e) {
      _say(SessionModel.describeStore(e), error: true);
    }
    if (mounted) setState(() => _busy = false);
  }

  Future<void> _save() async {
    final core = widget.session.core;
    if (core == null) return;
    final input = _entered;
    if (await core.mirrorExists(input: input, except: widget.slot)) {
      _say('That store is already one of the mirrors.', error: true);
      return;
    }
    setState(() {
      _busy = true;
      _result = null;
    });
    try {
      await core.mirrorTest(input: input);
      final slot = widget.slot;
      if (slot != null) {
        await core.mirrorChange(slot: slot, input: input);
      } else {
        await core.mirrorAdd(input: input);
      }
      widget.onSaved();
      if (mounted) Navigator.of(context).maybePop();
    } catch (e) {
      _say(SessionModel.describeStore(e), error: true);
    }
    if (mounted) setState(() => _busy = false);
  }

  Widget _field(String label, TextEditingController controller, String hint, {bool secret = false}) {
    final phone = AppPlatform.isMobile;
    return Padding(
      padding: const EdgeInsets.only(bottom: AppSpacing.sm),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (phone)
            Padding(
              padding: const EdgeInsets.only(bottom: AppSpacing.xs),
              child: Text(label, style: AppText.caption()),
            ),
          Semantics(
            label: label,
            child: AppTextField(
              controller: controller,
              placeholder: phone ? hint : (hint == 'Optional' ? '$label (optional)' : label),
              obscureText: secret,
              autocorrect: false,
            ),
          ),
        ],
      ),
    );
  }

  String _packLabel(int kb) => kb == 0 ? 'Off' : (kb >= 1024 ? '${kb ~/ 1024} MB' : '$kb KB');

  @override
  Widget build(BuildContext context) {
    final ready = _missing.isEmpty && !_busy;
    final phone = AppPlatform.isMobile;
    final cancel = PillButton(
      label: 'Cancel',
      kind: phone ? PillButtonKind.secondary : PillButtonKind.tertiary,
      onPressed: _busy ? null : () => Navigator.of(context).maybePop(),
    );
    final test = PillButton(label: 'Test', kind: PillButtonKind.secondary, onPressed: ready ? _test : null);
    final save = PillButton(label: 'Save', onPressed: ready ? _save : null);
    return AppScreen(
      header: AppHeader(
        title: widget.slot == null ? 'Add a mirror' : 'Change mirror',
        onBack: AppHeader.popOf(context),
      ),
      body: ListView(
        padding: settingsBoxPadding.copyWith(bottom: PhoneTabShell.roomBelow(context, other: AppSpacing.xxl)),
        children: [
          _field('Endpoint', _endpoint, 'https://s3.example.com'),
          _field('Region', _region, 'eu-central-1'),
          _field('Bucket', _bucket, 'my-bucket'),
          _field('Folder in the bucket', _prefix, 'Optional'),
          _field('Access key ID', _accessKey, 'Access key ID'),
          _field('Secret access key', _secretKey, 'Secret access key', secret: true),
          Padding(
            padding: const EdgeInsets.only(top: AppSpacing.sm),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text('Pack size', style: AppText.caption(color: AppColors.inkFaint)),
                const SizedBox(height: AppSpacing.xs),
                SegmentedPill(
                  labels: [for (final kb in _packSizes) _packLabel(kb)],
                  tooltips: [
                    for (final kb in _packSizes)
                      kb == 0
                          ? 'Do not pack small files'
                          : 'Pack small files into packs of ${kb >= 1024 ? '${kb ~/ 1024} megabytes' : '$kb kilobytes'}',
                  ],
                  index: _packSizes.indexOf(_packKb).clamp(0, _packSizes.length - 1),
                  onChanged: (i) {
                    setState(() => _packKb = _packSizes[i]);
                    _check();
                  },
                ),
              ],
            ),
          ),
          if (_result != null)
            Padding(
              padding: const EdgeInsets.only(top: AppSpacing.sm),
              child: Text(_result!, style: AppText.caption(color: _resultIsError ? AppColors.alert : AppColors.inkDim)),
            ),
          Padding(
            padding: const EdgeInsets.only(top: AppSpacing.lg),
            child: Row(
              children: phone
                  ? [cancel, const Spacer(), test, const SizedBox(width: AppSpacing.sm), save]
                  : [save, const SizedBox(width: AppSpacing.sm), test, const SizedBox(width: AppSpacing.sm), cancel],
            ),
          ),
        ],
      ),
    );
  }
}
