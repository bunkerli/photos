import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';

/// The round mark showing whether an item is selected, everywhere one is: a filled `cipher`
/// disc with a check when selected, a dash when only some of what is inside is ([mixed]), an
/// empty ring otherwise. [onScrim] is for marks drawn over photos, where the ring sits on the
/// app's dark scrim.
class SelectMark extends StatelessWidget {
  static const size = 22.0;

  final bool selected;
  final bool mixed;
  final bool onScrim;

  const SelectMark({super.key, required this.selected, this.mixed = false, this.onScrim = false});

  @override
  Widget build(BuildContext context) {
    final on = selected || mixed;
    return Container(
      width: size,
      height: size,
      alignment: Alignment.center,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: on
            ? AppColors.cipher
            : onScrim
            ? AppColors.scrim
            : AppColors.raised,
        border: Border.all(
          color: on
              ? AppColors.cipher
              : onScrim
              ? AppColors.onScrim
              : AppColors.hairlineStrong,
          width: 1.5,
        ),
      ),
      child: selected
          ? AppIcon(AppIconType.check, size: 13, color: AppColors.void_)
          : mixed
          ? Container(width: 9, height: 2, color: AppColors.void_)
          : null,
    );
  }
}
