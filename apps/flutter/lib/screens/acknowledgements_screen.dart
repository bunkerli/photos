import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_route.dart';
import '../theme/app_text.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/phone_tab_shell.dart';
import '../widgets/settings_layout.dart';

class NoticeRow {
  NoticeRow(this.title, [this.detail = '', this.open]);

  final String title;
  String detail;

  /// Reads the full text behind the row, when it has one.
  final Future<String> Function()? open;
}

class NoticeGroup {
  NoticeGroup(this.title);

  final String title;
  final rows = <NoticeRow>[];
}

/// The groups of the bundled notices that this app does not ship, and the Dart note: the packages
/// themselves come from [LicenseRegistry].
const _skipped = {
  'Swift packages (Bunkerli Photos)',
  'Rust crates (server)',
  'Dart packages (Bunkerli Photos, Flutter)',
};

/// `[text](link)` → text, and no backticks.
String _plain(String line) =>
    line.replaceAllMapped(RegExp(r'\[([^\]]*)\]\([^)]*\)'), (m) => m.group(1)!).replaceAll('`', '');

/// Sections (`##`) become groups; a `###` heading or a table row becomes a row, and the lines
/// under a heading its detail.
@visibleForTesting
List<NoticeGroup> parseNotices(String markdown) {
  final groups = <NoticeGroup>[];
  var inTable = false;
  for (final raw in markdown.split('\n')) {
    final line = _plain(raw).trim();
    if (line.startsWith('## ')) {
      groups.add(NoticeGroup(line.substring(3)));
      inTable = false;
    } else if (line.startsWith('### ')) {
      if (groups.isNotEmpty) groups.last.rows.add(NoticeRow(line.substring(4)));
      inTable = false;
    } else if (line.startsWith('|')) {
      final cells = line.split('|').map((c) => c.trim()).where((c) => c.isNotEmpty).toList();
      if (!inTable) {
        inTable = true;
        continue;
      }
      if (cells.isEmpty || cells.every((c) => RegExp(r'^-+$').hasMatch(c))) continue;
      if (groups.isNotEmpty) groups.last.rows.add(NoticeRow(cells.first, cells.skip(1).join(' · ')));
    } else if (line.isNotEmpty && !line.startsWith('# ')) {
      inTable = false;
      if (groups.isEmpty) continue;
      final rows = groups.last.rows;
      if (rows.isEmpty) rows.add(NoticeRow(''));
      final text = line.startsWith('- ') ? line.substring(2) : line;
      rows.last.detail += (rows.last.detail.isEmpty ? '' : '\n') + text;
    }
  }
  return groups;
}

Future<List<NoticeGroup>?> _load() async {
  final String markdown;
  try {
    markdown = await rootBundle.loadString('assets/notices/THIRD_PARTY_NOTICES.md');
  } catch (_) {
    return null;
  }
  final groups = (await compute(parseNotices, markdown)).where((g) => !_skipped.contains(g.title)).toList();

  final packages = <String, List<String>>{};
  await for (final entry in LicenseRegistry.licenses) {
    final text = entry.paragraphs.map((p) => '${'  ' * p.indent.clamp(0, 8)}${p.text}').join('\n\n');
    for (final name in entry.packages) {
      (packages[name] ??= []).add(text);
    }
  }
  if (packages.isNotEmpty) {
    final dart = NoticeGroup('Dart packages (Bunkerli Photos)');
    for (final name in packages.keys.toList()..sort()) {
      final texts = packages[name]!;
      dart.rows.add(NoticeRow(name, '', () async => texts.join('\n\n────────\n\n')));
    }
    groups.add(dart);
  }

  final manifest = await AssetManifest.loadFromAssetBundle(rootBundle);
  final files = manifest.listAssets().where((a) => a.startsWith('assets/notices/') && a.endsWith('.txt')).toList()
    ..sort((a, b) => a.split('/').last.compareTo(b.split('/').last));
  if (files.isNotEmpty) {
    final texts = NoticeGroup('License texts');
    for (final file in files) {
      final name = file.split('/').last.replaceAll(RegExp(r'\.txt$'), '');
      texts.rows.add(NoticeRow(name, '', () => rootBundle.loadString(file)));
    }
    groups.add(texts);
  }
  return groups;
}

/// The third-party notices the app bundles: one group per section, one row per package or asset,
/// and the full license texts.
class AcknowledgementsScreen extends StatefulWidget {
  const AcknowledgementsScreen({super.key});

  @override
  State<AcknowledgementsScreen> createState() => _AcknowledgementsScreenState();
}

class _AcknowledgementsScreenState extends State<AcknowledgementsScreen> {
  List<NoticeGroup>? _groups;
  bool _loaded = false;

  @override
  void initState() {
    super.initState();
    _load().then((groups) {
      if (mounted) {
        setState(() {
          _groups = groups;
          _loaded = true;
        });
      }
    });
  }

  Widget _row(NoticeRow row) {
    final text = Padding(
      padding: const EdgeInsets.symmetric(vertical: 10),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (row.title.isNotEmpty) Text(row.title, style: AppText.row()),
          if (row.detail.isNotEmpty) ...[
            const SizedBox(height: 3),
            Text(row.detail, style: AppText.caption(color: AppColors.inkDim)),
          ],
        ],
      ),
    );
    final open = row.open;
    if (open == null) return text;
    return InteractiveItem(
      onTap: () => Navigator.of(context).push(
        AppRoute(
          builder: (_) => _LicenseTextScreen(title: row.title, load: open),
        ),
      ),
      child: text,
    );
  }

  @override
  Widget build(BuildContext context) {
    final groups = _groups;
    return AppScreen(
      header: AppHeader(title: 'Acknowledgements', onBack: AppHeader.popOf(context)),
      body: ListView(
        padding: settingsBoxPadding.copyWith(bottom: PhoneTabShell.roomBelow(context, other: AppSpacing.xxl)),
        children: [
          if (_loaded && groups == null)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 16),
              child: Text('The notices are not in this build.', style: AppText.caption(color: AppColors.inkDim)),
            ),
          for (final group in groups ?? const <NoticeGroup>[])
            ItemGroup(group.title, [for (final row in group.rows) _row(row)]),
        ],
      ),
    );
  }
}

/// A full license text, line by line so a long one stays quick to open.
class _LicenseTextScreen extends StatefulWidget {
  const _LicenseTextScreen({required this.title, required this.load});

  final String title;
  final Future<String> Function() load;

  @override
  State<_LicenseTextScreen> createState() => _LicenseTextScreenState();
}

class _LicenseTextScreenState extends State<_LicenseTextScreen> {
  List<String> _lines = const [];

  @override
  void initState() {
    super.initState();
    widget.load().then((text) {
      if (mounted) setState(() => _lines = text.split('\n'));
    });
  }

  @override
  Widget build(BuildContext context) {
    return AppScreen(
      header: AppHeader(title: widget.title, onBack: AppHeader.popOf(context)),
      body: ListView.builder(
        padding: settingsBoxPadding.copyWith(bottom: PhoneTabShell.roomBelow(context, other: AppSpacing.xxl)),
        itemCount: _lines.length,
        itemBuilder: (context, i) => Text(_lines[i], style: AppText.data()),
      ),
    );
  }
}
