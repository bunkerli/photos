import 'package:flutter/material.dart' show Material;
import 'package:flutter/widgets.dart';

import '../app/session_dialogs.dart';
import '../app/vault_lifecycle.dart';
import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_text.dart';
import 'pill_button.dart';

/// The bar along the bottom of a mirror opened with its recovery phrase.
class ReadOnlyBar extends StatelessWidget {
  const ReadOnlyBar({super.key, required this.vault});

  final VaultLifecycle vault;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: vault,
    builder: (context, _) {
      final note = vault.readingMirror ? vault.session.mirrorReadingNote : null;
      return Material(
        color: AppColors.raised,
        child: Container(
          decoration: BoxDecoration(border: Border(top: BorderSide(color: AppColors.hairlineStrong))),
          child: SafeArea(
            top: false,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.xs),
              child: Row(
                children: [
                  AppIcon(AppIconType.lock, size: 14, color: AppColors.inkDim),
                  const SizedBox(width: AppSpacing.sm),
                  Expanded(
                    child: Text(
                      note == null ? 'Read-only' : 'Read-only · $note',
                      style: AppText.caption(color: AppColors.inkDim),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                  PillButton(
                    label: 'Close',
                    kind: PillButtonKind.tertiary,
                    testId: 'mirror.close',
                    onPressed: vault.closeMirror,
                  ),
                ],
              ),
            ),
          ),
        ),
      );
    },
  );
}
