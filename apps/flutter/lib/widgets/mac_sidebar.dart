import 'dart:io' show Platform;

import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:flutter/material.dart' show Material, MaterialType;
import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_icons.dart';
import 'package:bunkerli_photos/theme/app_text.dart';
import 'package:bunkerli_photos/theme/mac_window.dart';
import 'package:bunkerli_photos/widgets/mac_title_bar.dart';

/// macOS: the window's left sidebar (both apps), full height and flush with the window's edges,
/// painting nothing so the window's own sidebar shows through (the desktop picture, blurred, and
/// the divider; see `setMacSidebar`). Elsewhere there is no such window sidebar, so it paints its own
/// background. Dragging the divider resizes it, and the width is
/// remembered. Its empty space drags the window and the traffic lights sit over
/// its top. It lays out [content] beside it, since the divider's grab area reaches into it,
/// and sits outside any screen's `Scaffold`, so it brings its own `Material` for text styles.
class MacSidebar extends StatefulWidget {
  static const defaultWidth = 220.0;
  static const minWidth = 170.0;
  static const maxWidth = 360.0;

  /// How far either side of the divider it can be grabbed.
  static const grabLeft = 5.0;
  static const grabRight = 6.0;

  /// The width it was last left at, and where a new width is kept.
  final double? width;
  final ValueChanged<double> onWidthChanged;
  final List<Widget> children;

  /// What fills the window right of the sidebar.
  final Widget content;

  final Widget? footer;

  const MacSidebar({
    super.key,
    this.width,
    required this.onWidthChanged,
    required this.children,
    required this.content,
    this.footer,
  });

  @override
  State<MacSidebar> createState() => _MacSidebarState();
}

class _MacSidebarState extends State<MacSidebar> {
  static const _step = 20.0;
  static var _live = 0;
  static final _paints = kIsWeb || !Platform.isMacOS;

  late double _width = _clamp(widget.width ?? MacSidebar.defaultWidth);

  static double _clamp(double width) => width.clamp(MacSidebar.minWidth, MacSidebar.maxWidth);

  @override
  void initState() {
    super.initState();
    _live++;
    setMacSidebar(_width);
  }

  @override
  void dispose() {
    if (--_live == 0) setMacSidebar(0);
    super.dispose();
  }

  void _resize(double width) {
    final clamped = _clamp(width);
    if (clamped == _width) return;
    setState(() => _width = clamped);
    setMacSidebar(_width);
  }

  void _save() => widget.onWidthChanged(_width);

  void _nudge(double delta) {
    _resize(_width + delta);
    _save();
  }

  @override
  Widget build(BuildContext context) {
    return Stack(
      children: [
        Row(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Material(
              type: _paints ? MaterialType.canvas : MaterialType.transparency,
              color: _paints ? AppColors.sunken : null,
              child: _sidebar(),
            ),
            Expanded(child: Semantics(container: true, child: widget.content)),
          ],
        ),
        Positioned(
          top: 0,
          bottom: 0,
          left: _width - MacSidebar.grabLeft,
          width: MacSidebar.grabLeft + MacSidebar.grabRight,
          child: MouseRegion(
            cursor: SystemMouseCursors.resizeColumn,
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              onHorizontalDragUpdate: (d) => _resize(_width + d.delta.dx),
              onHorizontalDragEnd: (_) => _save(),
            ),
          ),
        ),
      ],
    );
  }

  Widget _sidebar() {
    return SizedBox(
      width: _width,
      child: Stack(
        fit: StackFit.expand,
        children: [
          const WindowDragArea(),
          Padding(
            padding: const EdgeInsets.fromLTRB(
              AppSpacing.sm,
              MacTitleBarInset.inlineHeight + AppSpacing.lg,
              AppSpacing.sm,
              AppSpacing.lg,
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Expanded(
                  child: SingleChildScrollView(
                    child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: widget.children),
                  ),
                ),
                if (widget.footer case final footer?) footer,
              ],
            ),
          ),
          Positioned(
            top: 0,
            bottom: 0,
            right: 0,
            width: 1,
            child: Semantics(
              label: 'Sidebar width',
              value: '${_width.round()} points',
              increasedValue: '${_clamp(_width + _step).round()} points',
              decreasedValue: '${_clamp(_width - _step).round()} points',
              onIncrease: () => _nudge(_step),
              onDecrease: () => _nudge(-_step),
              child: const SizedBox.expand(),
            ),
          ),
        ],
      ),
    );
  }
}

class MacSidebarItem extends StatefulWidget {
  final AppIconType icon;
  final String label;
  final String? subtitle;

  /// Shown at the item's right edge, such as the Sync activity indicator.
  final Widget? trailing;

  /// Read by screen readers after [label]; sidebar items show no tooltip.
  final String? hint;
  final bool selected;

  /// Indented under the item above.
  final bool nested;
  final VoidCallback onTap;

  const MacSidebarItem({
    super.key,
    required this.icon,
    required this.label,
    required this.onTap,
    this.hint,
    this.subtitle,
    this.trailing,
    this.selected = false,
    this.nested = false,
    this.id,
  });

  /// The id the UI tests find the row by (`nav.<screen>`).
  final String? id;

  @override
  State<MacSidebarItem> createState() => _MacSidebarItemState();
}

class _MacSidebarItemState extends State<MacSidebarItem> {
  bool _hover = false;

  @override
  Widget build(BuildContext context) {
    final MacSidebarItem(:icon, :label, :hint, :selected, :nested, :onTap) = widget;
    final color = selected ? AppColors.cipher : null;
    return Semantics(
      identifier: widget.id,
      button: true,
      selected: selected,
      label: widget.subtitle == null ? label : '$label, ${widget.subtitle}',
      hint: hint,
      onTap: onTap,
      excludeSemantics: true,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: onTap,
          child: Container(
            padding: EdgeInsets.only(
              left: AppSpacing.md + (nested ? AppSpacing.lg : 0),
              right: AppSpacing.md,
              top: AppSpacing.sm,
              bottom: AppSpacing.sm,
            ),
            decoration: BoxDecoration(
              color: selected
                  ? AppColors.cipherDim
                  : _hover
                  ? AppColors.hairline
                  : null,
              borderRadius: BorderRadius.circular(AppRadius.s),
            ),
            child: Row(
              children: [
                AppIcon(icon, size: 16, color: color ?? AppColors.inkDim),
                const SizedBox(width: AppSpacing.md),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Flexible(
                            child: Text(
                              label,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: AppText.sidebar(color: color),
                            ),
                          ),
                        ],
                      ),
                      if (widget.subtitle case final subtitle?)
                        Text(
                          subtitle,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: AppText.caption(color: AppColors.inkDim),
                        ),
                    ],
                  ),
                ),
                if (widget.trailing case final trailing?) trailing,
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Reports the name of the topmost named route of a navigator after every change, so a sidebar
/// can accent the place that's open, including while a screen opened from it is on top.
class TopRouteObserver extends NavigatorObserver {
  final ValueChanged<String?> onChanged;
  final _stack = <Route>[];

  TopRouteObserver(this.onChanged);

  void _report() =>
      onChanged(_stack.lastWhere((route) => route.settings.name != null, orElse: () => _stack.first).settings.name);

  @override
  void didPush(Route route, Route? previousRoute) {
    _stack.add(route);
    _report();
  }

  @override
  void didPop(Route route, Route? previousRoute) {
    _stack.remove(route);
    _report();
  }

  @override
  void didRemove(Route route, Route? previousRoute) {
    _stack.remove(route);
    _report();
  }

  @override
  void didReplace({Route? newRoute, Route? oldRoute}) {
    final i = oldRoute == null ? -1 : _stack.indexOf(oldRoute);
    if (newRoute != null) {
      i < 0 ? _stack.add(newRoute) : _stack[i] = newRoute;
    } else if (i >= 0) {
      _stack.removeAt(i);
    }
    _report();
  }
}
