import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_text.dart';

/// The one card of grouped rows, used wherever rows are grouped (Settings, Sync, Imports,
/// History, Duplicates). It draws the title, the card, the dividers and, for rows wrapped in
/// [InteractiveItem], the tap area and a hover highlight that fills the whole row including
/// the card's rounded ends, so screens never build their own. A row is one item: several
/// lines of information that belong to one thing are one child, separate things are separate
/// children.
class ItemGroup extends StatelessWidget {
  final String? title;
  final List<Widget> children;

  /// Shown at the right end of the label, e.g. a size.
  final String? trailing;

  /// Whether interactive items fade in a highlight under the pointer.
  final bool showHoverEffects;

  const ItemGroup(this.title, this.children, {this.trailing, this.showHoverEffects = true, super.key});

  @override
  Widget build(BuildContext context) {
    final label = AppText.caption(color: AppColors.inkFaint).copyWith(letterSpacing: 0);
    return Padding(
      padding: const EdgeInsets.only(bottom: AppSpacing.xxl),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (title != null)
            Padding(
              padding: const EdgeInsets.only(left: AppSpacing.xs, bottom: AppSpacing.sm),
              child: Row(
                children: [
                  Expanded(
                    child: Text(title!, style: label, maxLines: 1, overflow: TextOverflow.ellipsis),
                  ),
                  if (trailing != null) ...[const SizedBox(width: AppSpacing.sm), Text(trailing!, style: label)],
                ],
              ),
            ),
          ClipRRect(
            borderRadius: BorderRadius.circular(AppRadius.m),
            child: ColoredBox(
              color: AppColors.brightness == Brightness.dark ? AppColors.raised : AppColors.sunken,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  for (final (index, child) in children.indexed) ...[
                    if (index > 0) const ItemDivider(),
                    _ItemSlot(showHover: showHoverEffects, child: child),
                  ],
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// Marks a row of an [ItemGroup] as interactive: the group highlights it on hover and, when
/// [onTap] or [onTapAnchored] is given, makes the whole row, side margins included, tappable
/// (with neither, the row only highlights).
/// [onTapAnchored] receives the row's context, for menus that open next to it. Rows that only
/// hold their own buttons are not interactive and are left unwrapped.
class InteractiveItem extends StatelessWidget {
  final Widget child;
  final VoidCallback? onTap;
  final void Function(BuildContext anchor)? onTapAnchored;

  /// False stops the hover and the taps, for a dimmed row.
  final bool enabled;

  const InteractiveItem({super.key, required this.child, this.onTap, this.onTapAnchored, this.enabled = true});

  @override
  Widget build(BuildContext context) => child;
}

/// A hairline, 95% of the card's width, between two rows of a card. [ItemGroup] draws
/// one between its children itself.
class ItemDivider extends StatelessWidget {
  const ItemDivider({super.key});

  @override
  Widget build(BuildContext context) => Center(
    child: FractionallySizedBox(
      widthFactor: 0.95,
      child: SizedBox(height: 0.5, child: ColoredBox(color: AppColors.hairline)),
    ),
  );
}

class _ItemSlot extends StatefulWidget {
  final bool showHover;
  final Widget child;
  const _ItemSlot({required this.showHover, required this.child});

  @override
  State<_ItemSlot> createState() => _ItemSlotState();
}

class _ItemSlotState extends State<_ItemSlot> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final item = widget.child;
    final content = Padding(
      padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg),
      child: item is InteractiveItem ? item.child : item,
    );
    if (item is! InteractiveItem) return content;
    final active = item.enabled;
    final tap = item.onTap;
    final anchored = item.onTapAnchored;
    final tappable = active && (tap != null || anchored != null);
    return MouseRegion(
      cursor: tappable ? SystemMouseCursors.click : MouseCursor.defer,
      onEnter: (_) => setState(() => _hover = true),
      onExit: (_) => setState(() => _hover = false),
      child: GestureDetector(
        onTap: tappable ? () => tap != null ? tap() : anchored!(context) : null,
        behavior: HitTestBehavior.opaque,
        child: Stack(
          children: [
            if (widget.showHover && active)
              Positioned.fill(
                child: IgnorePointer(
                  child: AnimatedOpacity(
                    opacity: _hover ? 1 : 0,
                    duration: const Duration(milliseconds: 120),
                    curve: Curves.easeOut,
                    child: ColoredBox(color: AppColors.hairline),
                  ),
                ),
              ),
            content,
          ],
        ),
      ),
    );
  }
}
