import 'package:flutter/material.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';
import 'package:bunkerli_photos/theme/app_text.dart';

/// The header title as a path (macOS). Every name above the last is a link to [onOpen] with its
/// index; the last one is the title.
class HeaderBreadcrumb extends StatelessWidget {
  final List<String> names;
  final ValueChanged<int> onOpen;
  final String label;
  final String currentLabel;

  const HeaderBreadcrumb({
    super.key,
    required this.names,
    required this.onOpen,
    this.label = 'Path',
    this.currentLabel = 'current page',
  });

  @override
  Widget build(BuildContext context) {
    return Semantics(
      container: true,
      label: label,
      child: Row(
        children: [
          for (var i = 0; i < names.length; i++) ...[
            if (i > 0)
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: AppSpacing.xs),
                child: AppIcon(AppIconType.chevronRight, size: 16, color: AppColors.inkFaint),
              ),
            if (i == names.length - 1)
              Flexible(
                flex: 3,
                child: Text(
                  names[i],
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: AppText.screenTitle(),
                  semanticsLabel: '${names[i]}, $currentLabel',
                ),
              )
            else
              Flexible(
                child: _Crumb(name: names[i], onTap: () => onOpen(i)),
              ),
          ],
        ],
      ),
    );
  }
}

class _Crumb extends StatefulWidget {
  final String name;
  final VoidCallback onTap;

  const _Crumb({required this.name, required this.onTap});

  @override
  State<_Crumb> createState() => _CrumbState();
}

class _CrumbState extends State<_Crumb> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    return Tooltip(
      message: 'Go to ${widget.name}',
      excludeFromSemantics: true,
      child: Semantics(
        button: true,
        label: 'Go to ${widget.name}',
        excludeSemantics: true,
        child: MouseRegion(
          cursor: SystemMouseCursors.click,
          onEnter: (_) => setState(() => _hover = true),
          onExit: (_) => setState(() => _hover = false),
          child: GestureDetector(
            onTap: widget.onTap,
            child: Text(
              widget.name,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: AppText.screenTitle(color: _hover ? AppColors.paper : AppColors.inkDim),
            ),
          ),
        ),
      ),
    );
  }
}
