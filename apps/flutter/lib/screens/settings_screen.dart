import 'dart:async';

import 'package:flutter/services.dart' show Clipboard, ClipboardData;
import 'package:flutter/widgets.dart';

import '../app/backup_model.dart';
import '../app/build_flags.dart';
import '../app/photos_model.dart';
import 'people_screen.dart';
import '../app/session_model.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_platform.dart';
import '../theme/app_text.dart';
import '../ui/eula.dart';
import '../ui/formats.dart';
import '../ui/recovery_phrase.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/number_field.dart';
import '../widgets/pill_button.dart';
import '../widgets/settings_layout.dart';
import '../widgets/sheets.dart';
import 'device_backup_screen.dart';
import 'page_screen.dart';

/// "1.2.0 (418) · 3fa9c21": the version, the build and, in a release build, its commit.
String get appVersion {
  const version = String.fromEnvironment('BUNKERLI_VERSION', defaultValue: '0.1.0');
  const build = String.fromEnvironment('BUNKERLI_BUILD', defaultValue: '1');
  const commit = String.fromEnvironment('BUNKERLI_COMMIT');
  final base = '$version ($build)';
  return commit.isEmpty ? base : '$base · ${commit.length > 7 ? commit.substring(0, 7) : commit}';
}

String _count(int n) {
  final digits = '$n';
  final out = StringBuffer();
  for (var i = 0; i < digits.length; i++) {
    if (i > 0 && (digits.length - i) % 3 == 0) out.write(',');
    out.write(digits[i]);
  }
  return out.toString();
}

/// Preferences for this device, grouped by what they affect: the account, Library and Viewer,
/// power, this device, then More (Acknowledgements and signing out) and About.
class SettingsScreen extends StatefulWidget {
  const SettingsScreen({super.key, required this.model});

  final PhotosModel model;

  @override
  State<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends State<SettingsScreen> {
  SessionModel get _session => widget.model.session;
  AccountUsageInfo? _usage;
  String? _usageError;
  CacheUsage? _cache;
  String? _itemLabel;
  bool _clearing = false;
  bool _gone = false;

  @override
  void initState() {
    super.initState();
    _session.addListener(_changed);
    widget.model.backup.addListener(_changed);
    unawaited(_load());
  }

  @override
  void dispose() {
    _gone = true;
    _session.removeListener(_changed);
    widget.model.backup.removeListener(_changed);
    super.dispose();
  }

  void _changed() => setState(() {});

  Future<void> _load() async {
    final core = _session.core;
    final app = widget.model.app;
    if (core == null) return;
    final n = app?.itemCount();
    if (n != null) _itemLabel = '${_count(n)} ${n == 1 ? 'photo or video' : 'photos and videos'}';
    final cached = core.cacheUsage();
    final fetched = core.accountUsage();
    final cache = await cached;
    if (_gone) return;
    setState(() => _cache = cache);
    try {
      final usage = await fetched;
      if (!_gone) setState(() => _usage = usage);
    } catch (error) {
      if (!_gone) setState(() => _usageError = SessionModel.describe(error));
    }
  }

  void _update(DeviceSettingsInfo Function(DeviceSettingsInfo) change) {
    final now = _session.deviceSettings;
    if (now != null) unawaited(_session.updateDeviceSettings(change(now)));
  }

  Future<void> _makeRecoveryPhrase() async {
    final core = _session.core;
    if (core == null || !await _session.makeRecoveryPhrase(replacing: _usage?.recoveryCreatedAt != null)) return;
    try {
      final usage = await core.accountUsage();
      if (!_gone) setState(() => _usage = usage);
    } catch (_) {}
  }

  Future<void> _clear() async {
    final core = _session.core;
    if (core == null) return;
    setState(() => _clearing = true);
    try {
      await core.clearCache();
    } catch (error) {
      _session.showToast('Could not clear it: ${SessionModel.describe(error)}');
    }
    final cache = await core.cacheUsage();
    if (!_gone) {
      setState(() {
        _clearing = false;
        _cache = cache;
      });
    }
  }

  /// Signs out, which deletes the open vault's data on this device. Changes that haven't reached
  /// the server yet are lost with it, so the confirmation says how many there are.
  Future<void> _signOut() async {
    if (_session.core == null) return;
    final pending = _session.pending;
    final lost = pending == 0
        ? ''
        : ', and ${pending == 1 ? '1 change that hasn’t' : '$pending changes that haven’t'} reached the server yet, which will be lost';
    final ok = await showConfirmDialog(
      context,
      title: 'Sign out?',
      message:
          'Signs out on this device and deletes this vault’s data here: its cache, files kept offline and downloads$lost. Everything on the server stays, and is there again when you sign in.',
      confirmLabel: pending == 0 ? 'Delete and sign out' : 'Sign out and lose changes',
      destructive: true,
    );
    if (ok) _session.signOut();
  }

  @override
  Widget build(BuildContext context) {
    final settings = _session.deviceSettings;
    final phone = !AppPlatform.isDesktop;
    return AppScreen(
      header: AppHeader(title: 'Settings', onBack: AppHeader.popOf(context)),
      body: SingleChildScrollView(
        padding: settingsBoxPadding,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            _account(),
            if (settings != null) ...[
              if (phone)
                ItemGroup('Sync', [
                  SettingsSwitchRow(
                    title: 'Upload only on Wi-Fi',
                    subtitle: "Keep uploads paused while you're on cellular data. Changes are still saved on this device and go out when Wi-Fi is available.",
                    value: settings.uploadOnlyOnWifi,
                    onChanged: (v) => _update((s) => s.copyWith(uploadOnlyOnWifi: v)),
                  ),
                ]),
              ItemGroup('Library', [
                SettingsSwitchRow(
                  title: 'Show Hidden library',
                  value: settings.showHiddenLibrary,
                  onChanged: (v) => _update((s) => s.copyWith(showHiddenLibrary: v)),
                ),
              ]),
              if (BuildFlags.faceRecognition) PeopleSettingsGroup(model: widget.model),
              if (BuildFlags.semanticSearch)
                ListenableBuilder(
                  listenable: widget.model.search,
                  builder: (context, _) => ItemGroup('Photo search', [
                    SettingsSwitchRow(
                      title: 'Photo search',
                      value: widget.model.search.enabled,
                      onChanged: widget.model.search.setEnabled,
                    ),
                  ]),
                ),
              ItemGroup('Viewer', [
                SettingsSwitchRow(
                  title: 'Enable HDR',
                  value: !settings.disableHdr,
                  onChanged: (v) => _update((s) => s.copyWith(disableHdr: !v)),
                ),
              ]),
              ItemGroup('Power', [
                SettingsSwitchRow(
                  title: 'Conserve energy on battery',
                  value: settings.conserveOnBattery,
                  onChanged: (v) => _update((s) => s.copyWith(conserveOnBattery: v)),
                ),
                if (!phone)
                  SettingsSwitchRow(
                    title: 'Pause sync on hotspots',
                    value: settings.pauseSyncOnHotspot,
                    onChanged: (v) => _update((s) => s.copyWith(pauseSyncOnHotspot: v)),
                  ),
              ]),
              ItemGroup('This device', [
                SettingsSwitchRow(
                  title: 'Download all files to this device',
                  value: false,
                  onChanged: (_) {},
                  enabled: false,
                ),
                if (phone && BackupModel.supported) ...deviceBackupRows(context, widget.model),
                _cacheRow(settings),
                _limitRow(settings),
              ]),
            ],
            ItemGroup('More', [
              _actionRow('Licence agreement', AppIconType.check, onTap: () => _eula(context)),
              _actionRow('Acknowledgements', AppIconType.file, onTap: () => _acknowledgements(context)),
              if (!_session.isMirror)
                _actionRow('Sign out', AppIconType.signOut, destructive: true, id: 'settings.signOut', onTap: _signOut),
            ]),
            ItemGroup('About', [
              Padding(
                padding: settingsRowPadding,
                child: Row(
                  children: [
                    Text('Version', style: AppText.row()),
                    const Spacer(),
                    GestureDetector(
                      onLongPress: () => Clipboard.setData(ClipboardData(text: appVersion)),
                      child: Text(appVersion, style: AppText.data(color: AppColors.inkDim)),
                    ),
                  ],
                ),
              ),
            ]),
          ],
        ),
      ),
    );
  }

  void _eula(BuildContext context) =>
      Navigator.of(context).push(PageRouteBuilder(pageBuilder: (_, _, _) => const EulaScreen()));

  void _acknowledgements(BuildContext context) =>
      Navigator.of(context).push(PageRouteBuilder(pageBuilder: (_, _, _) => acknowledgementsScreen()));

  Widget _account() {
    final server = _session.serverName.split(':').first;
    final usage = _usage;
    return ItemGroup('Account', [
      Padding(
        padding: settingsRowPadding,
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(_session.username, style: AppText.row()),
                  const SizedBox(height: AppSpacing.xs),
                  Text(server, style: AppText.data(color: AppColors.inkDim)),
                ],
              ),
            ),
            if (_itemLabel != null) Text(_itemLabel!, style: AppText.data(color: AppColors.inkDim)),
          ],
        ),
      ),
      if (usage == null && _usageError != null)
        Padding(
          padding: const EdgeInsets.symmetric(vertical: AppSpacing.lg),
          child: Text('Could not load your usage: $_usageError', style: settingsNote(color: AppColors.alert)),
        )
      else ...[
        _UsageRow(title: 'Storage used', used: usage?.storageUsed, limit: usage?.storageLimit),
        _UsageRow(title: 'Traffic used', used: usage?.trafficUsed, limit: usage?.trafficLimit),
      ],
      if (!_session.isMirror) _recoveryRow(),
    ]);
  }

  /// "Recovery phrase": when it was made, and making or replacing it.
  Widget _recoveryRow() {
    final usage = _usage;
    final madeAt = usage?.recoveryCreatedAt;
    final made = madeAt == null ? null : DateTime.fromMillisecondsSinceEpoch(madeAt * 1000);
    final status = usage == null ? ' ' : (made == null ? 'Not made yet' : 'Made ${dateLabel(made)}');
    return InteractiveItem(
      onTap: _makeRecoveryPhrase,
      child: Semantics(
        container: true,
        button: true,
        identifier: 'settings.recovery',
        label: 'Recovery phrase',
        child: Padding(
          padding: settingsRowPadding,
          child: Row(
            children: [
              SizedBox(width: 20, child: AppIcon(AppIconType.lock, size: 16, color: AppColors.paper)),
              const SizedBox(width: AppSpacing.md),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text('Recovery phrase', style: AppText.row()),
                    const SizedBox(height: 3),
                    Text(
                      status,
                      style: settingsNote(color: made == null && usage != null ? AppColors.alert : AppColors.inkDim),
                    ),
                  ],
                ),
              ),
              Text(made == null ? 'Make' : 'Replace', style: AppText.body(color: AppColors.cipher)),
            ],
          ),
        ),
      ),
    );
  }

  Widget _cacheRow(DeviceSettingsInfo settings) {
    final limit = settings.previewCacheLimit;
    final cache = _cache;
    final size = _clearing
        ? 'Clearing…'
        : cache == null
        ? 'Calculating…'
        : '${formatBytes(cache.bytes)}${limit == 0 ? '' : ' of ${formatBytes(limit)}'} · ${cache.files} ${cache.files == 1 ? 'file' : 'files'}';
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 10),
      child: Row(
        children: [
          Expanded(child: Text('Thumbnail and preview cache', style: AppText.row())),
          Text(size, style: AppText.data(color: AppColors.inkDim)),
          const SizedBox(width: AppSpacing.sm),
          PillButton(
            label: 'Clear',
            kind: PillButtonKind.secondary,
            compact: true,
            onPressed: !_clearing && (cache?.files ?? 0) > 0 ? _clear : null,
          ),
        ],
      ),
    );
  }

  Widget _limitRow(DeviceSettingsInfo settings) {
    final limit = settings.previewCacheLimit;
    final gb = limit == 0 ? 0 : ((limit + (1 << 29)) >> 30).clamp(1, 1 << 40);
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: AppSpacing.sm),
      child: Row(
        children: [
          Expanded(child: Text('Timeline cache limit', style: AppText.row())),
          NumberField(
            value: gb,
            min: 0,
            max: 1024,
            label: 'Timeline cache limit in GB',
            zeroPlaceholder: 'No limit',
            onChanged: (n) => _update((s) => s.copyWith(previewCacheLimit: n << 30)),
          ),
          const SizedBox(width: AppSpacing.sm),
          Text('GB', style: AppText.body(color: AppColors.inkDim)),
        ],
      ),
    );
  }

  Widget _actionRow(
    String label,
    AppIconType icon, {
    bool destructive = false,
    String? id,
    required VoidCallback onTap,
  }) {
    final color = destructive ? AppColors.alert : AppColors.paper;
    return InteractiveItem(
      onTap: onTap,
      child: Semantics(
        container: true,
        button: true,
        identifier: id,
        label: label,
        excludeSemantics: true,
        onTap: onTap,
        child: Padding(
          padding: settingsRowPadding,
          child: Row(
            children: [
              SizedBox(width: 20, child: AppIcon(icon, size: 16, color: color)),
              const SizedBox(width: AppSpacing.md),
              Expanded(
                child: Text(label, style: AppText.row(color: color)),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _UsageRow extends StatelessWidget {
  const _UsageRow({required this.title, required this.used, required this.limit});

  final String title;
  final int? used;
  final int? limit;

  @override
  Widget build(BuildContext context) {
    final used = this.used;
    final limit = this.limit;
    final loaded = used != null && limit != null;
    return Padding(
      padding: settingsRowPadding,
      child: Row(
        children: [
          SizedBox(width: 112, child: Text(title, style: AppText.row())),
          const SizedBox(width: AppSpacing.md),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                UsageMeter(used: used, limit: limit),
                const SizedBox(height: AppSpacing.xs),
                Row(
                  children: [
                    Text(
                      loaded ? '${formatBytes(used)} of ${formatBytes(limit)}' : ' ',
                      style: AppText.data(color: AppColors.inkDim),
                    ),
                    const Spacer(),
                    if (loaded && used >= limit) Text('Full', style: settingsNote(color: AppColors.alert)),
                  ],
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// How much of a limit is used: a thin bar, red once it is full.
class UsageMeter extends StatelessWidget {
  const UsageMeter({super.key, required this.used, required this.limit});

  final int? used;
  final int? limit;

  @override
  Widget build(BuildContext context) {
    final used = this.used;
    final limit = this.limit;
    final fraction = used == null || limit == null ? 0.0 : (used / (limit < 1 ? 1 : limit)).clamp(0.0, 1.0);
    return SizedBox(
      width: double.infinity,
      height: 4,
      child: Stack(
        children: [
          Positioned.fill(
            child: DecoratedBox(
              decoration: BoxDecoration(color: AppColors.hairline, borderRadius: BorderRadius.circular(2)),
            ),
          ),
          FractionallySizedBox(
            widthFactor: fraction,
            child: DecoratedBox(
              decoration: BoxDecoration(
                color: fraction >= 1 ? AppColors.alert : AppColors.cipher,
                borderRadius: BorderRadius.circular(2),
              ),
            ),
          ),
        ],
      ),
    );
  }
}
