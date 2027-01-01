import 'package:flutter/widgets.dart';

import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import 'app_text_field.dart';

/// A whole number typed in a field, or stepped with the arrows beside it, kept within [min] and
/// [max]. With [zeroPlaceholder], an empty field means 0 and shows that text.
class NumberField extends StatefulWidget {
  const NumberField({
    super.key,
    required this.value,
    required this.min,
    required this.max,
    required this.label,
    this.zeroPlaceholder,
    required this.onChanged,
  });

  final int value;
  final int min;
  final int max;
  final String label;
  final String? zeroPlaceholder;
  final ValueChanged<int> onChanged;

  @override
  State<NumberField> createState() => _NumberFieldState();
}

class _NumberFieldState extends State<NumberField> {
  late final _controller = TextEditingController(text: _shown(widget.value));
  final _focus = FocusNode();

  String _shown(int n) => n == 0 && widget.zeroPlaceholder != null ? '' : '$n';

  int? get _typed {
    final trimmed = _controller.text.trim();
    if (trimmed.isEmpty && widget.zeroPlaceholder != null) return 0;
    return int.tryParse(trimmed);
  }

  @override
  void initState() {
    super.initState();
    _focus.addListener(() {
      if (!_focus.hasFocus) _commit();
    });
  }

  @override
  void didUpdateWidget(NumberField old) {
    super.didUpdateWidget(old);
    if (old.value != widget.value) _controller.text = _shown(widget.value);
  }

  @override
  void dispose() {
    _controller.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _commit() {
    final n = _typed;
    if (n == null || n < widget.min || n > widget.max) {
      _controller.text = _shown(widget.value);
      return;
    }
    _controller.text = _shown(n);
    if (n != widget.value) widget.onChanged(n);
  }

  void _step(int by) {
    final next = ((_typed ?? widget.value) + by).clamp(widget.min, widget.max);
    _controller.text = _shown(next);
    if (next != widget.value) widget.onChanged(next);
  }

  Widget _arrow(AppIconType icon, String help, int by) => Semantics(
    button: true,
    label: help,
    excludeSemantics: true,
    child: GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: () => _step(by),
      child: SizedBox(
        width: 22,
        height: 18,
        child: Center(child: AppIcon(icon, size: 10, color: AppColors.inkDim)),
      ),
    ),
  );

  @override
  Widget build(BuildContext context) => Row(
    mainAxisSize: MainAxisSize.min,
    children: [
      SizedBox(
        width: widget.zeroPlaceholder == null ? 64 : 92,
        child: Semantics(
          label: widget.label,
          child: AppTextField(
            controller: _controller,
            placeholder: widget.zeroPlaceholder ?? '0',
            focusNode: _focus,
            keyboardType: TextInputType.number,
            onSubmitted: (_) => _commit(),
          ),
        ),
      ),
      const SizedBox(width: AppSpacing.xs),
      Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          _arrow(AppIconType.arrowUp, 'Increase ${widget.label.toLowerCase()}', 1),
          _arrow(AppIconType.arrowDown, 'Decrease ${widget.label.toLowerCase()}', -1),
        ],
      ),
    ],
  );
}
