import 'package:flutter/material.dart' show TextField, InputDecoration, InputBorder;
import 'package:flutter/widgets.dart';
import 'package:flutter/services.dart' show TextInputAction, TextInputType;

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';
import 'package:bunkerli_photos/theme/app_text.dart';

import '../theme/app_platform.dart';

/// Text input per design-system.md §7: `raised` background, hairline
/// border, no Material underline/fill. Search fields are full pills;
/// everything else uses radius S. Built on Flutter's `TextField` for
/// correct focus/IME/cursor behavior, with every Material decoration
/// stripped and replaced by our own container.
class AppTextField extends StatelessWidget {
  final TextEditingController controller;
  final String placeholder;
  final bool obscureText;
  final bool pill;
  final bool autofocus;
  final AppIconType? leadingIcon;
  final TextInputAction? textInputAction;
  final ValueChanged<String>? onSubmitted;
  final ValueChanged<String>? onChanged;
  final FocusNode? focusNode;
  final List<String>? autofillHints;
  final TextInputType? keyboardType;

  /// False for values typed exactly as meant (hosts, keys): no autocorrect, suggestions or smart
  /// punctuation.
  final bool autocorrect;

  /// The id the UI tests find the field by.
  final String? testId;

  const AppTextField({
    super.key,
    required this.controller,
    required this.placeholder,
    this.obscureText = false,
    this.pill = false,
    this.autofocus = false,
    this.leadingIcon,
    this.textInputAction,
    this.onSubmitted,
    this.onChanged,
    this.focusNode,
    this.autofillHints,
    this.keyboardType,
    this.autocorrect = true,
    this.testId,
  });

  @override
  Widget build(BuildContext context) {
    final desktop = AppPlatform.isDesktop;
    final textStyle = desktop ? AppText.row() : AppText.body();
    return Container(
      constraints: BoxConstraints(minHeight: desktop ? 38 : 48),
      padding: EdgeInsets.symmetric(horizontal: desktop ? AppSpacing.sm + 2 : AppSpacing.lg),
      decoration: BoxDecoration(
        color: AppColors.raised,
        borderRadius: BorderRadius.circular(pill ? AppRadius.full : AppRadius.s),
        border: Border.all(color: AppColors.hairline),
      ),
      alignment: Alignment.centerLeft,
      child: Row(
        children: [
          if (leadingIcon != null) ...[
            AppIcon(leadingIcon!, size: 17, color: AppColors.inkFaint),
            const SizedBox(width: AppSpacing.sm),
          ],
          Expanded(
            child: _id(
              TextField(
                controller: controller,
                focusNode: focusNode,
                autofocus: autofocus,
                style: textStyle,
                cursorColor: AppColors.cipher,
                obscureText: obscureText,
                textInputAction: textInputAction,
                autofillHints: autofillHints,
                keyboardType: keyboardType,
                autocorrect: autocorrect,
                enableSuggestions: autocorrect,
                smartDashesType: autocorrect ? SmartDashesType.enabled : SmartDashesType.disabled,
                smartQuotesType: autocorrect ? SmartQuotesType.enabled : SmartQuotesType.disabled,
                onSubmitted: onSubmitted,
                onChanged: onChanged,
                maxLines: 1,
                decoration: InputDecoration(
                  border: InputBorder.none,
                  isDense: true,
                  contentPadding: desktop ? EdgeInsets.zero : null,
                  hintText: placeholder,
                  hintStyle: textStyle.copyWith(color: AppColors.inkFaint),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  Widget _id(Widget field) => testId == null ? field : Semantics(identifier: testId, child: field);
}
