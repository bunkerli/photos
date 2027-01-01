import 'dart:io' show exit;

import 'package:flutter/widgets.dart';

import '../app/dev.dart';
import '../app/storage.dart';
import '../src/rust/api/bunkerli.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_platform.dart';
import '../theme/app_text.dart';
import '../widgets/app_dialog.dart';
import '../widgets/app_header.dart';
import '../widgets/app_screen.dart';
import '../widgets/phone_tab_shell.dart';
import '../widgets/pill_button.dart';
import '../widgets/settings_layout.dart';

const _acceptedKey = 'eulaAcceptedVersion';

class _EulaBody extends StatelessWidget {
  const _EulaBody(this.eula);

  final EulaInfo eula;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      for (final section in eula.sections)
        Padding(
          padding: const EdgeInsets.only(bottom: AppSpacing.md),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (section.heading.isNotEmpty)
                Padding(
                  padding: const EdgeInsets.only(bottom: AppSpacing.xs),
                  child: Text(section.heading, style: AppText.weighted(AppText.row(), FontWeight.w600)),
                ),
              for (final paragraph in section.paragraphs)
                Padding(
                  padding: const EdgeInsets.only(bottom: AppSpacing.xs),
                  child: Text(paragraph, style: AppText.row(color: section.heading.isEmpty ? AppColors.inkDim : null)),
                ),
            ],
          ),
        ),
    ],
  );
}

/// Covers the app until this device has accepted the current version of the agreement: before
/// sign-in, and again at launch after a new version. Dev runs with `--no-welcome` skip it.
class EulaGate extends StatefulWidget {
  const EulaGate({super.key, required this.child});

  final Widget child;

  @override
  State<EulaGate> createState() => _EulaGateState();
}

class _EulaGateState extends State<EulaGate> {
  EulaInfo? _eula;
  int _accepted = int.tryParse(AppStorage.pref(_acceptedKey)) ?? 0;

  @override
  void initState() {
    super.initState();
    eula().then((value) {
      if (mounted) setState(() => _eula = value);
    });
  }

  EulaInfo? get _pending {
    final eula = _eula;
    if (eula == null || eula.version <= _accepted || (DevArgs.isDev && DevArgs.noWelcome)) return null;
    return eula;
  }

  void _agree(EulaInfo eula) {
    AppStorage.setPref(_acceptedKey, '${eula.version}');
    setState(() => _accepted = eula.version);
  }

  @override
  Widget build(BuildContext context) {
    final eula = _pending;
    return Stack(
      children: [
        widget.child,
        if (eula != null) ...[
          const Positioned.fill(child: ColoredBox(color: Color(0x59000000))),
          Positioned.fill(
            child: Center(
              child: AppDialog(
                width: 560,
                children: [
                  AppDialogTitle(eula.title),
                  AppDialogPadding(child: _EulaBody(eula)),
                  AppDialogPadding(
                    child: Row(
                      children: [
                        if (AppPlatform.isDesktop) ...[
                          Expanded(
                            child: PillButton(label: 'Quit', kind: PillButtonKind.secondary, onPressed: () => exit(0)),
                          ),
                          const SizedBox(width: AppSpacing.sm),
                        ],
                        Expanded(
                          child: PillButton(label: 'I agree', testId: 'eula.agree', onPressed: () => _agree(eula)),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          ),
        ],
      ],
    );
  }
}

/// The agreement, read only, from Settings.
class EulaScreen extends StatefulWidget {
  const EulaScreen({super.key});

  @override
  State<EulaScreen> createState() => _EulaScreenState();
}

class _EulaScreenState extends State<EulaScreen> {
  EulaInfo? _eula;

  @override
  void initState() {
    super.initState();
    eula().then((value) {
      if (mounted) setState(() => _eula = value);
    });
  }

  @override
  Widget build(BuildContext context) {
    final eula = _eula;
    return AppScreen(
      header: AppHeader(title: 'Licence agreement', onBack: AppHeader.popOf(context)),
      body: ListView(
        padding: settingsBoxPadding.copyWith(bottom: PhoneTabShell.roomBelow(context, other: AppSpacing.xxl)),
        children: [if (eula != null) _EulaBody(eula)],
      ),
    );
  }
}
