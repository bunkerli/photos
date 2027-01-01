import 'dart:ui' show ImageFilter;

import 'package:flutter/material.dart' show Curves, Tooltip;
import 'package:flutter/widgets.dart';

import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_text.dart';
import 'anchored_menu.dart' show MenuLayout;
import 'sheets.dart' show SheetAction;

const _panelWidth = 300.0;
const _rowHeight = 44.0;

/// The ⋯ button of a phone header: opens a panel of [children] below it, which can hold
/// [PanelSegments] and [PanelToggle]s that change things in place and [PanelAction]s that close
/// the panel and report their key to [onSelected]. [children] is read once, when the panel opens.
class ActionPanelButton extends StatelessWidget {
  final List<Widget> Function() children;
  final ValueChanged<String> onSelected;
  final String label;
  final AppIconType icon;

  const ActionPanelButton({
    super.key,
    required this.children,
    required this.onSelected,
    this.label = 'More',
    this.icon = AppIconType.more,
  });

  @override
  Widget build(BuildContext context) => Builder(
    builder: (anchor) {
      Future<void> open() async {
        final key = await showActionPanel(anchor, children());
        if (key != null) onSelected(key);
      }

      return Tooltip(
        message: label,
        child: Semantics(
          button: true,
          label: label,
          excludeSemantics: true,
          child: GestureDetector(
            onTap: open,
            child: Container(
              width: AppDimens.headerControl,
              height: AppDimens.headerControl,
              decoration: BoxDecoration(
                color: AppColors.raised,
                borderRadius: BorderRadius.circular(AppRadius.full),
                border: Border.all(color: AppColors.hairlineStrong),
              ),
              child: Center(child: AppIcon(icon, size: 17)),
            ),
          ),
        ),
      );
    },
  );
}

/// Opens a panel of [children] below [anchor], over everything including a tab bar. Returns the
/// key of the [PanelAction] chosen, or null if it was dismissed.
Future<String?> showActionPanel(BuildContext anchor, List<Widget> children) {
  final navigator = Navigator.of(anchor, rootNavigator: true);
  final overlay = navigator.overlay!.context.findRenderObject()! as RenderBox;
  final box = anchor.findRenderObject()! as RenderBox;
  final rect = box.localToGlobal(Offset.zero, ancestor: overlay) & box.size;
  return navigator.push(_PanelRoute(anchor: rect, children: children));
}

class _PanelScope extends InheritedWidget {
  final ValueChanged<String> pick;

  const _PanelScope({required this.pick, required super.child});

  @override
  bool updateShouldNotify(_PanelScope oldWidget) => false;
}

class _PanelRoute extends PopupRoute<String> {
  final Rect anchor;
  final List<Widget> children;

  _PanelRoute({required this.anchor, required this.children});

  @override
  Color? get barrierColor => null;

  @override
  bool get barrierDismissible => true;

  @override
  String? get barrierLabel => 'Dismiss menu';

  @override
  Duration get transitionDuration => const Duration(milliseconds: 280);

  @override
  Duration get reverseTransitionDuration => const Duration(milliseconds: 160);

  @override
  Widget buildPage(BuildContext context, Animation<double> animation, Animation<double> secondaryAnimation) {
    final size = MediaQuery.sizeOf(context);
    final alignsRight = anchor.center.dx > size.width / 2;
    final scale = CurvedAnimation(
      parent: animation,
      curve: const Cubic(0.2, 1.15, 0.35, 1),
      reverseCurve: Curves.easeIn,
    );
    final fade = CurvedAnimation(
      parent: animation,
      curve: const Interval(0, 0.5, curve: Curves.easeOut),
      reverseCurve: Curves.easeIn,
    );
    return CustomSingleChildLayout(
      delegate: MenuLayout(
        anchor: anchor,
        padding: MediaQuery.paddingOf(context),
        opensUp: false,
        alignsRight: alignsRight,
        width: _panelWidth,
      ),
      child: FadeTransition(
        opacity: fade,
        child: ScaleTransition(
          scale: Tween(begin: 0.3, end: 1.0).animate(scale),
          alignment: Alignment(alignsRight ? 1 : -1, -1),
          child: _PanelScope(
            pick: (key) => Navigator.of(context).pop(key),
            child: _Panel(children: children),
          ),
        ),
      ),
    );
  }
}

class _Panel extends StatelessWidget {
  final List<Widget> children;

  const _Panel({required this.children});

  @override
  Widget build(BuildContext context) {
    final content = SingleChildScrollView(
      padding: const EdgeInsets.symmetric(vertical: AppSpacing.sm),
      child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: children),
    );
    return DefaultTextStyle(
      style: AppText.body(),
      child: DecoratedBox(
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(AppRadius.m),
          boxShadow: const [BoxShadow(color: Color(0x33000000), blurRadius: 32, offset: Offset(0, 10))],
        ),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(AppRadius.m),
          child: BackdropFilter(
            filter: ImageFilter.blur(sigmaX: 24, sigmaY: 24),
            child: ColoredBox(color: AppColors.raised.withValues(alpha: 0.88), child: content),
          ),
        ),
      ),
    );
  }
}

/// One choice of [PanelSegments]: text, an icon, or both.
class PanelSegment {
  final String? label;
  final AppIconType? icon;
  final String? semanticLabel;

  const PanelSegment({this.label, this.icon, this.semanticLabel}) : assert(label != null || icon != null);

  String get description => semanticLabel ?? label ?? '';
}

/// A titled row of mutually exclusive choices that change in place, without closing the panel.
/// [options] and [selected] are read again whenever [listenable] notifies, so the row follows
/// the setting it edits (and other rows that depend on the same setting stay in step).
class PanelSegments extends StatelessWidget {
  final String title;
  final Listenable listenable;
  final List<PanelSegment> Function() options;
  final int Function() selected;
  final ValueChanged<int> onChanged;

  const PanelSegments({
    super.key,
    required this.title,
    required this.listenable,
    required this.options,
    required this.selected,
    required this.onChanged,
  });

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: listenable,
    builder: (context, _) {
      final choices = options();
      final current = selected();
      return Padding(
        padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.sm),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(title, style: AppText.caption(color: AppColors.inkFaint).copyWith(letterSpacing: 0)),
            const SizedBox(height: AppSpacing.xs),
            Container(
              height: 32,
              padding: const EdgeInsets.all(2),
              decoration: BoxDecoration(
                color: AppColors.hairline,
                borderRadius: BorderRadius.circular(AppRadius.s + 2),
              ),
              child: Row(
                children: [
                  for (final (i, choice) in choices.indexed)
                    Expanded(
                      child: _Segment(choice: choice, selected: i == current, onTap: () => onChanged(i)),
                    ),
                ],
              ),
            ),
          ],
        ),
      );
    },
  );
}

class _Segment extends StatelessWidget {
  final PanelSegment choice;
  final bool selected;
  final VoidCallback onTap;

  const _Segment({required this.choice, required this.selected, required this.onTap});

  @override
  Widget build(BuildContext context) {
    final color = selected ? AppColors.cipher : AppColors.inkDim;
    return Tooltip(
      message: choice.description,
      child: Semantics(
        button: true,
        selected: selected,
        label: choice.description,
        excludeSemantics: true,
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: onTap,
          child: AnimatedContainer(
            duration: const Duration(milliseconds: 150),
            decoration: BoxDecoration(
              color: selected ? AppColors.cipherDim : null,
              borderRadius: BorderRadius.circular(AppRadius.s),
            ),
            alignment: Alignment.center,
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (choice.icon != null) AppIcon(choice.icon!, size: 15, color: color),
                if (choice.icon != null && choice.label != null) const SizedBox(width: AppSpacing.xs),
                if (choice.label != null)
                  Flexible(
                    child: Text(
                      choice.label!,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: AppText.caption(color: color),
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// An on/off row that flips in place, without closing the panel.
class PanelToggle extends StatelessWidget {
  final String label;
  final AppIconType icon;
  final Listenable listenable;
  final bool Function() value;
  final VoidCallback onToggle;

  const PanelToggle({
    super.key,
    required this.label,
    required this.icon,
    required this.listenable,
    required this.value,
    required this.onToggle,
  });

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: listenable,
    builder: (context, _) {
      final on = value();
      return _PanelRow(
        label: label,
        icon: icon,
        color: on ? AppColors.cipher : null,
        trailing: on ? AppIcon(AppIconType.check, size: 16, color: AppColors.cipher) : null,
        toggled: on,
        onTap: onToggle,
      );
    },
  );
}

/// A row that closes the panel and reports its key to [ActionPanelButton.onSelected].
class PanelAction extends StatelessWidget {
  final SheetAction action;

  const PanelAction(this.action, {super.key});

  @override
  Widget build(BuildContext context) {
    final scope = context.getInheritedWidgetOfExactType<_PanelScope>()!;
    return _PanelRow(
      label: action.label,
      icon: action.icon,
      color: action.destructive ? AppColors.alert : null,
      onTap: () => scope.pick(action.key),
    );
  }
}

class PanelDivider extends StatelessWidget {
  const PanelDivider({super.key});

  @override
  Widget build(BuildContext context) => Container(
    height: 0.5,
    margin: const EdgeInsets.symmetric(vertical: AppSpacing.xs),
    color: AppColors.hairline,
  );
}

class _PanelRow extends StatelessWidget {
  final String label;
  final AppIconType icon;
  final Color? color;
  final Widget? trailing;
  final bool? toggled;
  final VoidCallback onTap;

  const _PanelRow({
    required this.label,
    required this.icon,
    required this.onTap,
    this.color,
    this.trailing,
    this.toggled,
  });

  @override
  Widget build(BuildContext context) => Semantics(
    button: true,
    toggled: toggled,
    label: label,
    excludeSemantics: true,
    child: GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: onTap,
      child: Container(
        height: _rowHeight,
        padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg),
        child: Row(
          children: [
            AppIcon(icon, size: 18, color: color ?? AppColors.inkDim),
            const SizedBox(width: AppSpacing.md),
            Expanded(
              child: Text(label, style: AppText.body(color: color)),
            ),
            ?trailing,
          ],
        ),
      ),
    ),
  );
}
