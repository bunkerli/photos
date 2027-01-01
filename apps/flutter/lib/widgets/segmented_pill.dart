import 'package:flutter/material.dart' show Tooltip;
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_text.dart';

/// One pill split into equal segments, the chosen one filled: a single choice among a few short
/// options, all visible at once. [tooltips], when given, label each segment for hover and
/// screen readers.
class SegmentedPill extends StatelessWidget {
  final List<String> labels;
  final int index;
  final ValueChanged<int> onChanged;
  final List<String>? tooltips;

  const SegmentedPill({super.key, required this.labels, required this.index, required this.onChanged, this.tooltips});

  @override
  Widget build(BuildContext context) {
    return Container(
      height: AppDimens.headerControl + AppSpacing.xs,
      padding: const EdgeInsets.all(2),
      decoration: BoxDecoration(color: AppColors.sunken, borderRadius: BorderRadius.circular(AppRadius.full)),
      child: Row(children: [for (var i = 0; i < labels.length; i++) _segment(i)]),
    );
  }

  Widget _segment(int i) {
    final tip = tooltips?[i] ?? labels[i];
    final selected = i == index;
    return Expanded(
      child: Tooltip(
        message: tip,
        child: Semantics(
          button: true,
          selected: selected,
          label: tip,
          excludeSemantics: true,
          child: GestureDetector(
            onTap: () => onChanged(i),
            behavior: HitTestBehavior.opaque,
            child: Container(
              alignment: Alignment.center,
              decoration: BoxDecoration(
                color: selected ? AppColors.raised : null,
                borderRadius: BorderRadius.circular(AppRadius.full),
                border: selected ? Border.all(color: AppColors.hairlineStrong) : null,
              ),
              child: FittedBox(
                fit: BoxFit.scaleDown,
                child: Text(
                  labels[i],
                  maxLines: 1,
                  style: AppText.row(color: selected ? AppColors.paper : AppColors.inkDim),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
