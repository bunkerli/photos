import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_text.dart';

/// A thin bar showing [value] (0 to 1), or a segment sliding along it while [value] is null.
/// Below it, the optional [detail] text sits at the left and the percentage at the right (none
/// while [value] is null).
class AppProgressBar extends StatefulWidget {
  final double? value;
  final String label;
  final String? detail;
  final double height;

  const AppProgressBar({super.key, this.value, this.label = 'Progress', this.detail, this.height = 4});

  @override
  State<AppProgressBar> createState() => _AppProgressBarState();
}

class _AppProgressBarState extends State<AppProgressBar> with SingleTickerProviderStateMixin {
  late final _slide = AnimationController(vsync: this, duration: const Duration(milliseconds: 1400));

  @override
  void initState() {
    super.initState();
    if (widget.value == null) _slide.repeat();
  }

  @override
  void didUpdateWidget(AppProgressBar old) {
    super.didUpdateWidget(old);
    if (widget.value == null && !_slide.isAnimating) {
      _slide.repeat();
    } else if (widget.value != null && _slide.isAnimating) {
      _slide.stop();
    }
  }

  @override
  void dispose() {
    _slide.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final value = widget.value;
    final detail = widget.detail;
    return Semantics(
      label: widget.label,
      value: value == null ? null : '${(value * 100).floor()} percent',
      child: ExcludeSemantics(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            _bar(value),
            if (detail != null || value != null)
              Padding(
                padding: const EdgeInsets.only(top: AppSpacing.xs),
                child: Row(
                  children: [
                    Expanded(
                      child: detail == null
                          ? const SizedBox.shrink()
                          : Text(detail, style: AppText.data(color: AppColors.inkFaint)),
                    ),
                    if (value != null) ...[
                      const SizedBox(width: AppSpacing.md),
                      Text('${(value.clamp(0.0, 1.0) * 100).floor()}%', style: AppText.data(color: AppColors.inkDim)),
                    ],
                  ],
                ),
              ),
          ],
        ),
      ),
    );
  }

  Widget _bar(double? value) {
    return ClipRRect(
      borderRadius: BorderRadius.circular(AppRadius.full),
      child: SizedBox(
        height: widget.height,
        child: Stack(
          children: [
            Container(color: AppColors.hairline),
            if (value != null)
              FractionallySizedBox(
                alignment: Alignment.centerLeft,
                widthFactor: value.clamp(0.0, 1.0),
                child: Container(color: AppColors.cipher),
              )
            else
              AnimatedBuilder(
                animation: _slide,
                builder: (_, _) => FractionallySizedBox(
                  alignment: Alignment(-1 + 2 * _slide.value, 0),
                  widthFactor: 0.3,
                  child: Container(color: AppColors.cipher),
                ),
              ),
          ],
        ),
      ),
    );
  }
}
