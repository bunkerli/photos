import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';

/// An on/off switch in the app's flat style: a grey track that fills with
/// the cipher accent when on, and a white thumb.
class AppSwitch extends StatelessWidget {
  final bool value;
  final ValueChanged<bool> onChanged;

  /// False greys the switch out and stops it responding to taps — for a choice that isn't
  /// available yet rather than one the user turned off (e.g. importing the locked folder before
  /// its PIN has been given).
  final bool enabled;

  const AppSwitch({super.key, required this.value, required this.onChanged, this.enabled = true});

  @override
  Widget build(BuildContext context) {
    return Semantics(
      toggled: value,
      enabled: enabled,
      child: GestureDetector(
        onTap: enabled ? () => onChanged(!value) : null,
        behavior: HitTestBehavior.opaque,
        child: Opacity(
          opacity: enabled ? 1 : 0.4,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 140),
            width: 46,
            height: 28,
            padding: const EdgeInsets.all(3),
            alignment: value ? Alignment.centerRight : Alignment.centerLeft,
            decoration: BoxDecoration(
              color: value ? AppColors.cipher : AppColors.hairlineStrong,
              borderRadius: BorderRadius.circular(14),
            ),
            child: Container(
              width: 20,
              height: 20,
              decoration: BoxDecoration(shape: BoxShape.circle, color: AppColors.onPrimary),
            ),
          ),
        ),
      ),
    );
  }
}
