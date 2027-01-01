import 'package:flutter/material.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';
import 'package:bunkerli_photos/theme/app_platform.dart';
import 'package:bunkerli_photos/theme/app_text.dart';
import 'package:bunkerli_photos/widgets/mac_icon_button.dart';

/// The search field in the header. macOS: always showing, like Finder's; ⌘F focuses it; Escape
/// clears it and gives focus back to the list; flat like [MacIconButton], a soft `hairline` fill,
/// no outline, stronger on hover and while focused. Elsewhere: a full-width pill that replaces
/// the header while searching.
class HeaderSearch extends StatefulWidget {
  static const width = 220.0;

  final TextEditingController controller;
  final FocusNode focusNode;
  final ValueChanged<String> onChanged;
  final String label;
  final String? shortcut;
  final String? testId;

  const HeaderSearch({
    super.key,
    required this.controller,
    required this.focusNode,
    required this.onChanged,
    required this.label,
    this.shortcut,
    this.testId,
  });

  @override
  State<HeaderSearch> createState() => _HeaderSearchState();
}

class _HeaderSearchState extends State<HeaderSearch> {
  bool _hover = false;

  void _clear() {
    widget.controller.clear();
    widget.onChanged('');
    widget.focusNode.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    final desktop = AppPlatform.isDesktop;
    final text = desktop ? AppText.control(color: AppColors.paper) : AppText.body();
    return Tooltip(
      message: desktop && widget.shortcut != null ? '${widget.label} (${widget.shortcut})' : widget.label,
      excludeFromSemantics: true,
      child: Semantics(
        container: true,
        child: MouseRegion(
          onEnter: (_) => setState(() => _hover = true),
          onExit: (_) => setState(() => _hover = false),
          child: ListenableBuilder(
            listenable: Listenable.merge([widget.focusNode, widget.controller]),
            builder: (context, _) => Container(
              width: desktop ? HeaderSearch.width : null,
              height: desktop ? MacIconButton.size : AppDimens.headerControl,
              padding: EdgeInsets.only(left: desktop ? AppSpacing.sm : AppSpacing.md),
              decoration: BoxDecoration(
                color: _hover || widget.focusNode.hasFocus ? AppColors.hairlineStrong : AppColors.hairline,
                borderRadius: BorderRadius.circular(desktop ? AppRadius.s : AppRadius.full),
              ),
              child: Row(
                children: [
                  AppIcon(AppIconType.search, size: 15),
                  const SizedBox(width: AppSpacing.sm),
                  Expanded(
                    child: Semantics(
                      identifier: widget.testId,
                      child: TextField(
                        controller: widget.controller,
                        focusNode: widget.focusNode,
                        autofocus: !desktop,
                        onChanged: widget.onChanged,
                        style: text,
                        cursorColor: AppColors.cipher,
                        maxLines: 1,
                        decoration: InputDecoration(
                          border: InputBorder.none,
                          isCollapsed: true,
                          hintText: widget.label,
                          hintStyle: text.copyWith(color: AppColors.inkFaint),
                        ),
                      ),
                    ),
                  ),
                  if (widget.controller.text.isNotEmpty)
                    Tooltip(
                      message: 'Clear search',
                      child: Semantics(
                        button: true,
                        label: 'Clear search',
                        excludeSemantics: true,
                        child: MouseRegion(
                          cursor: SystemMouseCursors.click,
                          child: GestureDetector(
                            onTap: _clear,
                            behavior: HitTestBehavior.opaque,
                            child: const SizedBox(
                              width: MacIconButton.size,
                              height: MacIconButton.size,
                              child: Center(child: AppIcon(AppIconType.close, size: 13)),
                            ),
                          ),
                        ),
                      ),
                    )
                  else
                    const SizedBox(width: AppSpacing.sm),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
