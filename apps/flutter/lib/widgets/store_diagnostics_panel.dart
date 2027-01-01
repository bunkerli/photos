import 'dart:async';

import 'package:flutter/foundation.dart' show kDebugMode;
import 'package:flutter/material.dart' show SelectableText;
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/src/rust/api/bunkerli.dart';
import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_text.dart';
import 'package:bunkerli_photos/widgets/pill_button.dart';
import 'package:bunkerli_photos/widgets/settings_layout.dart';

/// Debug builds only: what the store is doing, as the lists the store reports (what is open or
/// failed, which steps wait for what, the failed operations with their whole reason, the upload
/// batches), refreshed every few seconds. Nothing is drawn in a release build.
class StoreDiagnosticsPanel extends StatefulWidget {
  final Future<List<StoreDiagnosticsSection>> Function() load;
  final Duration refreshEvery;

  const StoreDiagnosticsPanel({super.key, required this.load, this.refreshEvery = const Duration(seconds: 3)});

  @override
  State<StoreDiagnosticsPanel> createState() => _StoreDiagnosticsPanelState();
}

class _StoreDiagnosticsPanelState extends State<StoreDiagnosticsPanel> {
  List<StoreDiagnosticsSection>? _data;
  String? _error;
  Timer? _timer;
  bool _loading = false;

  @override
  void initState() {
    super.initState();
    if (!kDebugMode) return;
    unawaited(_refresh());
    if (widget.refreshEvery > Duration.zero) {
      _timer = Timer.periodic(widget.refreshEvery, (_) => unawaited(_refresh()));
    }
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  Future<void> _refresh() async {
    if (_loading) return;
    _loading = true;
    try {
      final data = await widget.load();
      if (mounted) {
        setState(() {
          _data = data;
          _error = null;
        });
      }
    } on Object catch (e) {
      if (mounted) setState(() => _error = '$e');
    } finally {
      _loading = false;
    }
  }

  static String _formatTimestamp(int millisSinceEpoch) {
    final dt = DateTime.fromMillisecondsSinceEpoch(millisSinceEpoch);
    String two(int v) => v.toString().padLeft(2, '0');
    return '${dt.year.toString().padLeft(4, '0')}-${two(dt.month)}-${two(dt.day)} '
        '${two(dt.hour)}:${two(dt.minute)}:${two(dt.second)}';
  }

  static String _fieldValue(String key, String? value) {
    if (value == null) return '-';
    if ((key == 'oldest' || key == 'newest') && int.tryParse(value) != null) {
      return _formatTimestamp(int.parse(value));
    }
    return value;
  }

  static String _line(List<StoreDiagnosticsField> row) =>
      [for (final f in row) '${f.key} ${_fieldValue(f.key, f.value)}'].join('   ');

  @override
  Widget build(BuildContext context) {
    if (!kDebugMode) return const SizedBox.shrink();
    final data = _data;
    return Padding(
      padding: const EdgeInsets.only(top: AppSpacing.lg),
      child: ItemGroup('Store (debug)', [
        Padding(
          padding: settingsRowPadding,
          child: Row(
            children: [
              Expanded(
                child: Text(_error ?? (_data == null ? 'Loading…' : ''), style: AppText.data(color: AppColors.alert)),
              ),
              PillButton(
                label: 'Refresh',
                compact: true,
                kind: PillButtonKind.secondary,
                onPressed: () => unawaited(_refresh()),
              ),
            ],
          ),
        ),
        if (data != null)
          for (final section in data)
            if (section.rows.isNotEmpty)
              Padding(
                padding: settingsRowPadding,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Text(section.name, style: AppText.row()),
                    for (final row in section.rows)
                      SelectableText(_line(row), style: AppText.data(color: AppColors.inkFaint)),
                  ],
                ),
              ),
      ]),
    );
  }
}
