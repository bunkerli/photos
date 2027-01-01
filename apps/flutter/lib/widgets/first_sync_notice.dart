import 'package:flutter/material.dart' show CircularProgressIndicator;
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_text.dart';

/// What a screen shows in place of its contents while this device takes in the vault for the
/// first time: they are not empty, they have not arrived yet.
class FirstSyncNotice extends StatelessWidget {
  const FirstSyncNotice({super.key});

  @override
  Widget build(BuildContext context) {
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(AppSpacing.xxxl),
        child: Semantics(
          liveRegion: true,
          label: 'Syncing with your other devices',
          child: ExcludeSemantics(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                SizedBox(
                  width: 22,
                  height: 22,
                  child: CircularProgressIndicator(strokeWidth: 2, color: AppColors.cipher),
                ),
                const SizedBox(height: AppSpacing.lg),
                Text('Syncing with your other devices', style: AppText.body()),
                const SizedBox(height: AppSpacing.xs),
                Text(
                  'This only happens the first time.',
                  textAlign: TextAlign.center,
                  style: AppText.row(color: AppColors.inkDim),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
