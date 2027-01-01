import 'dart:async';
import 'dart:math' as math;
import 'dart:ui' show ImageFilter;

import 'package:flutter/material.dart' show Curves;
import 'package:flutter/services.dart' show HardwareKeyboard, KeyDownEvent, KeyEvent, LogicalKeyboardKey;
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';
import 'package:bunkerli_photos/theme/app_text.dart';
import 'package:bunkerli_photos/widgets/sheets.dart';

import '../theme/app_platform.dart';

const _menuWidth = 250.0;
const _rowHeight = 44.0;
const _screenMargin = 8.0;
const _anchorGap = 6.0;

/// macOS gets a compact desktop dropdown (small rows, checkmark column, hover
/// highlight, quick fade) instead of the touch-sized pull-down.
final _desktopMenu = AppPlatform.isDesktop;
const _desktopMenuWidth = 220.0;
const _desktopRowHeight = 24.0;
const _desktopInset = 5.0;
const _desktopGap = 4.0;

/// A button that opens a pull-down menu out of itself ([showAnchoredMenu]),
/// scaling from the trigger's corner; on macOS the desktop dropdown.
///
/// [actions] is read once, when the menu opens: the items then stay the same
/// object while it's open, so the parent rebuilding (a progress tick) doesn't
/// rebuild the rows under the pointer and reset their hover highlight.
class ActionMenuButton extends StatelessWidget {
  final List<SheetAction> Function() actions;
  final ValueChanged<String> onSelected;
  final Widget Function(BuildContext context, VoidCallback open) builder;
  final String semanticLabel;

  /// A row above the actions that keeps the menu open while it is used (a zoom stepper).
  final Widget? header;

  const ActionMenuButton({
    super.key,
    required this.actions,
    required this.onSelected,
    required this.builder,
    this.semanticLabel = 'More',
    this.header,
  });

  @override
  Widget build(BuildContext context) => Builder(
    builder: (anchor) => builder(anchor, () async {
      final choice = await showAnchoredMenu(anchor, actions(), anchor: anchor, header: header);
      if (choice != null) onSelected(choice);
    }),
  );
}

/// An iOS-style pull-down menu that grows out of [anchor] (the button that
/// opened it) instead of rising from the bottom of the screen. Returns the
/// selected action's key, or null if dismissed.
Future<String?> showAnchoredMenu(
  BuildContext context,
  List<SheetAction> actions, {
  required BuildContext anchor,
  Widget? header,
}) {
  final navigator = Navigator.of(context);
  final overlay = navigator.overlay!.context.findRenderObject()! as RenderBox;
  final box = anchor.findRenderObject()! as RenderBox;
  final rect = box.localToGlobal(Offset.zero, ancestor: overlay) & box.size;
  if (_desktopMenu) return _showDesktopMenu(navigator.overlay!, rect, actions);
  return navigator.push(_AnchoredMenuRoute(anchor: rect, actions: actions, header: header));
}

/// The macOS dropdown lives in an overlay entry rather than a route: a route's barrier swallows
/// the click that dismisses it, so clicking another menu button would only close the open menu.
/// The dismiss listener here lets the pointer through, so that button opens its own menu at once.
void Function(String? key)? _closeDesktopMenu;
({Rect anchor, DateTime at})? _dismissedByPointer;
const _reopenWindow = Duration(milliseconds: 400);

Future<String?> _showDesktopMenu(OverlayState overlay, Rect anchor, List<SheetAction> actions) {
  final dismissed = _dismissedByPointer;
  _dismissedByPointer = null;
  if (dismissed != null && dismissed.anchor == anchor && DateTime.now().difference(dismissed.at) < _reopenWindow) {
    return Future.value();
  }
  _closeDesktopMenu?.call(null);

  final result = Completer<String?>();
  late final OverlayEntry entry;
  late final bool Function(KeyEvent) onKey;
  void close(String? key, {bool byPointer = false}) {
    if (result.isCompleted) return;
    HardwareKeyboard.instance.removeHandler(onKey);
    if (byPointer) _dismissedByPointer = (anchor: anchor, at: DateTime.now());
    if (_closeDesktopMenu == close) _closeDesktopMenu = null;
    entry.remove();
    entry.dispose();
    result.complete(key);
  }

  onKey = (event) {
    if (event is! KeyDownEvent || event.logicalKey != LogicalKeyboardKey.escape) {
      return false;
    }
    close(null);
    return true;
  };
  HardwareKeyboard.instance.addHandler(onKey);

  entry = OverlayEntry(
    builder: (context) => _DesktopMenuOverlay(
      anchor: anchor,
      actions: actions,
      onSelected: close,
      onDismiss: () => close(null, byPointer: true),
    ),
  );
  _closeDesktopMenu = close;
  overlay.insert(entry);
  return result.future;
}

class _DesktopMenuOverlay extends StatelessWidget {
  final Rect anchor;
  final List<SheetAction> actions;
  final ValueChanged<String> onSelected;
  final VoidCallback onDismiss;

  const _DesktopMenuOverlay({
    required this.anchor,
    required this.actions,
    required this.onSelected,
    required this.onDismiss,
  });

  @override
  Widget build(BuildContext context) {
    return Stack(
      fit: StackFit.expand,
      children: [
        Listener(behavior: HitTestBehavior.translucent, onPointerDown: (_) => onDismiss()),
        CustomSingleChildLayout(
          delegate: MenuLayout(anchor: anchor, padding: EdgeInsets.zero, opensUp: false, alignsRight: false),
          child: TweenAnimationBuilder<double>(
            tween: Tween(begin: 0, end: 1),
            duration: const Duration(milliseconds: 120),
            curve: Curves.easeOut,
            builder: (context, opacity, child) => Opacity(opacity: opacity, child: child),
            child: _DesktopMenuPanel(actions: actions, onSelected: onSelected),
          ),
        ),
      ],
    );
  }
}

class _AnchoredMenuRoute extends PopupRoute<String> {
  final Rect anchor;
  final List<SheetAction> actions;

  final Widget? header;

  _AnchoredMenuRoute({required this.anchor, required this.actions, this.header});

  @override
  Color? get barrierColor => null;

  @override
  bool get barrierDismissible => true;

  @override
  String? get barrierLabel => 'Dismiss menu';

  @override
  Duration get transitionDuration => const Duration(milliseconds: 320);

  @override
  Duration get reverseTransitionDuration => const Duration(milliseconds: 160);

  @override
  Widget buildPage(BuildContext context, Animation<double> animation, Animation<double> secondaryAnimation) {
    final size = MediaQuery.sizeOf(context);
    final padding = MediaQuery.paddingOf(context);
    final estimatedHeight = (actions.length + (header == null ? 0 : 1)) * _rowHeight;
    final roomBelow = size.height - padding.bottom - _screenMargin - anchor.bottom;
    final roomAbove = anchor.top - padding.top - _screenMargin;
    // Up when it doesn't fit below and there is more room above, so a menu too long for either
    // side scrolls on the roomier one.
    final opensUp =
        anchor.bottom + _anchorGap + estimatedHeight > size.height - padding.bottom - _screenMargin &&
        roomAbove > roomBelow;
    final alignsRight = anchor.center.dx > size.width / 2;
    final origin = Alignment(alignsRight ? 1 : -1, opensUp ? 1 : -1);

    final scale = CurvedAnimation(
      parent: animation,
      curve: const Cubic(0.2, 1.25, 0.35, 1),
      reverseCurve: Curves.easeIn,
    );
    final fade = CurvedAnimation(
      parent: animation,
      curve: const Interval(0, 0.5, curve: Curves.easeOut),
      reverseCurve: Curves.easeIn,
    );

    final layout = MenuLayout(anchor: anchor, padding: padding, opensUp: opensUp, alignsRight: alignsRight);
    return CustomSingleChildLayout(
      delegate: layout,
      child: FadeTransition(
        opacity: fade,
        child: ScaleTransition(
          scale: Tween(begin: 0.25, end: 1.0).animate(scale),
          alignment: origin,
          child: _MenuPanel(actions: actions, header: header, onSelected: (key) => Navigator.of(context).pop(key)),
        ),
      ),
    );
  }
}

/// Where a pull-down menu or panel sits against its [anchor] and how wide it is.
class MenuLayout extends SingleChildLayoutDelegate {
  final Rect anchor;
  final EdgeInsets padding;
  final bool opensUp;
  final bool alignsRight;
  final double? width;

  MenuLayout({
    required this.anchor,
    required this.padding,
    required this.opensUp,
    required this.alignsRight,
    this.width,
  });

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints constraints) {
    final fitted = math.min(
      width ?? (_desktopMenu ? _desktopMenuWidth : _menuWidth),
      constraints.maxWidth - _screenMargin * 2,
    );
    final available = math.max(0.0, constraints.maxHeight - padding.vertical - _screenMargin * 2);
    // A long menu scrolls within the room on its side of the anchor instead of covering it.
    final room = opensUp
        ? anchor.top - _anchorGap - padding.top - _screenMargin
        : constraints.maxHeight - padding.bottom - _screenMargin - anchor.bottom - _anchorGap;
    return BoxConstraints(
      minWidth: fitted,
      maxWidth: fitted,
      maxHeight: _desktopMenu ? available : math.min(available, math.max(room, _rowHeight * 3)),
    );
  }

  @override
  Offset getPositionForChild(Size size, Size childSize) {
    final top = padding.top + _screenMargin;
    final bottom = size.height - padding.bottom - _screenMargin;
    final gap = _desktopMenu ? _desktopGap : _anchorGap;
    final right = _desktopMenu ? anchor.left + childSize.width > size.width - _screenMargin : alignsRight;
    final up = _desktopMenu
        ? anchor.bottom + gap + childSize.height > bottom && anchor.top - gap - childSize.height >= top
        : opensUp;
    final x = (right ? anchor.right - childSize.width : anchor.left).clamp(
      _screenMargin,
      size.width - childSize.width - _screenMargin,
    );
    var y = up ? anchor.top - gap - childSize.height : anchor.bottom + gap;
    if (y + childSize.height > bottom) y = bottom - childSize.height;
    if (y < top) y = top;
    return Offset(x.toDouble(), y);
  }

  @override
  bool shouldRelayout(MenuLayout old) =>
      anchor != old.anchor ||
      padding != old.padding ||
      opensUp != old.opensUp ||
      alignsRight != old.alignsRight ||
      width != old.width;
}

class _MenuPanel extends StatelessWidget {
  final List<SheetAction> actions;
  final Widget? header;
  final ValueChanged<String> onSelected;

  const _MenuPanel({required this.actions, required this.onSelected, this.header});

  @override
  Widget build(BuildContext context) {
    final radius = BorderRadius.circular(AppRadius.m);
    return DefaultTextStyle(
      style: AppText.body(),
      child: DecoratedBox(
        decoration: BoxDecoration(
          borderRadius: radius,
          boxShadow: const [BoxShadow(color: Color(0x33000000), blurRadius: 32, offset: Offset(0, 10))],
        ),
        child: ClipRRect(
          borderRadius: radius,
          child: BackdropFilter(
            filter: ImageFilter.blur(sigmaX: 24, sigmaY: 24),
            child: Container(
              decoration: BoxDecoration(
                color: AppColors.raised.withValues(alpha: 0.88),
                borderRadius: radius,
                border: Border.all(color: AppColors.hairline, width: 0.5),
              ),
              child: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (header != null) ...[
                      SizedBox(height: _rowHeight, child: header),
                      if (actions.isNotEmpty) Container(height: 6, color: AppColors.sunken),
                    ],
                    for (final (i, action) in actions.indexed) ...[
                      if (action.separatorBefore && (i > 0 || header == null))
                        Container(height: 6, color: AppColors.sunken)
                      else if (i > 0)
                        Container(height: 0.5, color: AppColors.hairline),
                      _MenuRow(action: action, onTap: () => onSelected(action.key)),
                    ],
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _MenuRow extends StatefulWidget {
  final SheetAction action;
  final VoidCallback onTap;

  const _MenuRow({required this.action, required this.onTap});

  @override
  State<_MenuRow> createState() => _MenuRowState();
}

class _MenuRowState extends State<_MenuRow> {
  var _pressed = false;

  void _setPressed(bool value) {
    if (_pressed != value) setState(() => _pressed = value);
  }

  @override
  Widget build(BuildContext context) {
    final action = widget.action;
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTapDown: (_) => _setPressed(true),
      onTapUp: (_) => _setPressed(false),
      onTapCancel: () => _setPressed(false),
      onTap: widget.onTap,
      child: Container(
        constraints: const BoxConstraints(minHeight: _rowHeight),
        color: _pressed ? AppColors.hairlineStrong : null,
        padding: const EdgeInsets.symmetric(horizontal: AppSpacing.lg, vertical: AppSpacing.sm),
        child: Row(
          children: [
            Expanded(
              child: Text(
                action.label,
                style: action.selected ? AppText.row(color: action.color) : AppText.body(color: action.color),
              ),
            ),
            const SizedBox(width: AppSpacing.md),
            AppIcon(action.icon, size: 17, color: action.color),
          ],
        ),
      ),
    );
  }
}

class _DesktopMenuPanel extends StatelessWidget {
  final List<SheetAction> actions;
  final ValueChanged<String> onSelected;

  const _DesktopMenuPanel({required this.actions, required this.onSelected});

  @override
  Widget build(BuildContext context) {
    final radius = BorderRadius.circular(10);
    return DefaultTextStyle(
      style: AppText.body(),
      child: DecoratedBox(
        decoration: BoxDecoration(
          borderRadius: radius,
          boxShadow: const [BoxShadow(color: Color(0x26000000), blurRadius: 16, offset: Offset(0, 6))],
        ),
        child: ClipRRect(
          borderRadius: radius,
          child: BackdropFilter(
            filter: ImageFilter.blur(sigmaX: 30, sigmaY: 30),
            child: Container(
              decoration: BoxDecoration(
                color: AppColors.raised.withValues(alpha: 0.9),
                borderRadius: radius,
                border: Border.all(color: AppColors.hairlineStrong, width: 0.5),
              ),
              padding: const EdgeInsets.all(_desktopInset),
              child: SingleChildScrollView(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    for (final action in actions) ...[
                      if (action.separatorBefore)
                        Container(
                          height: 1,
                          margin: const EdgeInsets.symmetric(horizontal: AppSpacing.sm, vertical: _desktopInset),
                          color: AppColors.hairline,
                        ),
                      _DesktopMenuRow(action: action, onTap: () => onSelected(action.key)),
                    ],
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _DesktopMenuRow extends StatefulWidget {
  final SheetAction action;
  final VoidCallback onTap;

  const _DesktopMenuRow({required this.action, required this.onTap});

  @override
  State<_DesktopMenuRow> createState() => _DesktopMenuRowState();
}

class _DesktopMenuRowState extends State<_DesktopMenuRow> {
  var _hovered = false;

  void _setHovered(bool value) {
    if (_hovered != value) setState(() => _hovered = value);
  }

  @override
  Widget build(BuildContext context) {
    final action = widget.action;
    final color = _hovered
        ? AppColors.onPrimary
        : action.destructive
        ? AppColors.alert
        : AppColors.paper;
    return Semantics(
      button: true,
      selected: action.selected,
      child: MouseRegion(
        onEnter: (_) => _setHovered(true),
        onExit: (_) => _setHovered(false),
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: widget.onTap,
          child: Container(
            height: _desktopRowHeight,
            decoration: BoxDecoration(
              color: _hovered ? AppColors.primary : null,
              borderRadius: BorderRadius.circular(5),
            ),
            padding: const EdgeInsets.only(right: AppSpacing.md),
            child: Row(
              children: [
                SizedBox(
                  width: 22,
                  child: action.selected ? Center(child: AppIcon(AppIconType.check, size: 12, color: color)) : null,
                ),
                Expanded(
                  child: Text(
                    action.label,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: AppText.control(color: color),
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
