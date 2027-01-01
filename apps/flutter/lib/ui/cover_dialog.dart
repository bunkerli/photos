import 'dart:math' as math;

import 'package:flutter/widgets.dart';

import '../grid/key_thumb.dart';
import '../grid/timeline_grid.dart' show tileGap;
import '../src/rust/api/bunkerli.dart';
import '../theme/app_dimens.dart';
import '../theme/app_text.dart';
import '../theme/app_colors.dart';
import '../widgets/app_dialog.dart';
import '../widgets/pill_button.dart';

/// Asks which photo a new stack shows in the grid: the photos five to a row, a tap picks one.
Future<String?> showCoverDialog(BuildContext context, PhotosApp app, List<PhotoInfo> photos) => showAppDialog<String>(
  context,
  builder: (context) => AppDialog(
    width: 460 + AppSpacing.xxl * 2,
    children: [
      const AppDialogTitle('Choose the cover'),
      AppDialogPadding(
        child: Text(
          'The stack shows this photo in the grid; the others are in the strip when you open it.',
          style: AppText.body(color: AppColors.inkDim),
        ),
      ),
      AppDialogPadding(
        child: LayoutBuilder(
          builder: (context, constraints) {
            const columns = 5;
            final side = (constraints.maxWidth - tileGap * (columns - 1)) / columns;
            final rows = (photos.length + columns - 1) ~/ columns;
            return ClipRRect(
              borderRadius: BorderRadius.circular(AppRadius.s),
              child: SizedBox(
                height: math.min(rows * (side + tileGap), 320),
                child: GridView.count(
                  crossAxisCount: columns,
                  mainAxisSpacing: tileGap,
                  crossAxisSpacing: tileGap,
                  children: [
                    for (final photo in photos)
                      Semantics(
                        button: true,
                        label: photo.name,
                        child: GestureDetector(
                          onTap: () => Navigator.of(context).pop(photo.key),
                          child: KeyThumb(key: ValueKey(photo.key), app: app, photo: photo),
                        ),
                      ),
                  ],
                ),
              ),
            );
          },
        ),
      ),
      AppDialogPadding(
        child: Align(
          alignment: Alignment.centerRight,
          child: PillButton(
            label: 'Cancel',
            kind: PillButtonKind.secondary,
            onPressed: () => Navigator.of(context).pop(),
          ),
        ),
      ),
    ],
  ),
);
