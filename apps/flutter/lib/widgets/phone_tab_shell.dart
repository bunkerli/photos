import 'dart:async';

import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import '../theme/app_icons.dart';
import '../theme/app_route.dart';
import 'adaptive_tab_bar.dart';
import 'mac_sidebar.dart' show TopRouteObserver;

class PhoneTab {
  final AppIconType icon;
  final String label;

  /// The tab's first screen; everything opened from it stacks on the tab's own navigator.
  final WidgetBuilder root;

  const PhoneTab({required this.icon, required this.label, required this.root});
}

/// iOS: a bottom tab bar ([AdaptiveTabBar]) over one navigator per tab, so each tab keeps its
/// own stack while you look at another, and tapping the tab you are on goes back to its first
/// screen and, once there, scrolls its main list to the top. The bar stays over everything opened inside a tab; it slides away for a route named
/// [fullScreenRoute] (a photo on screen), while a screen holds it hidden
/// ([PhoneTabShellState.holdBarHidden], a selection's action bar), and with the keyboard up.
/// Screens inside a tab see the bar as bottom padding, so a `SafeArea` ends above it and a list
/// that scrolls under it adds `MediaQuery.paddingOf(context).bottom` to its end.
class PhoneTabShell extends StatefulWidget {
  static const fullScreenRoute = 'fullscreen';

  final List<PhoneTab> tabs;

  /// Called once after the first frame, with the shell (dev runs open a screen at launch).
  final ValueSetter<PhoneTabShellState>? onReady;

  const PhoneTabShell({super.key, required this.tabs, this.onReady});

  /// The room a list that scrolls under the bar leaves at its end, or [other] outside the shell.
  static double roomBelow(BuildContext context, {required double other}) =>
      maybeOf(context) == null ? other : MediaQuery.paddingOf(context).bottom + AppSpacing.lg;

  static PhoneTabShellState? maybeOf(BuildContext context) =>
      context.getInheritedWidgetOfExactType<_PhoneTabShellScope>()?.state;

  @override
  State<PhoneTabShell> createState() => PhoneTabShellState();
}

class _PhoneTabShellScope extends InheritedWidget {
  final PhoneTabShellState state;

  const _PhoneTabShellScope({required this.state, required super.child});

  @override
  bool updateShouldNotify(_PhoneTabShellScope oldWidget) => false;
}

class PhoneTabShellState extends State<PhoneTabShell> {
  late final _keys = [for (final _ in widget.tabs) GlobalKey<NavigatorState>()];
  late final _observers = [
    for (var i = 0; i < widget.tabs.length; i++) TopRouteObserver((name) => _onTopRoute(i, name)),
  ];
  final _visited = {0};
  final _fullScreen = <int>{};
  final _holders = <Object>{};
  int _index = 0;

  int get index => _index;

  @override
  void initState() {
    super.initState();
    final ready = widget.onReady;
    if (ready != null) WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? ready(this) : null);
  }

  /// Opens [route] on tab [tab]'s own stack, once that tab has been built.
  Future<void> push(int tab, Route<void> route) async {
    if (!_visited.contains(tab)) {
      setState(() => _visited.add(tab));
    }
    if (_keys[tab].currentState == null) await WidgetsBinding.instance.endOfFrame;
    _keys[tab].currentState?.push(route);
  }

  void select(int index) {
    if (index == _index) {
      final navigator = _keys[index].currentState;
      if (navigator == null) return;
      if (navigator.canPop()) {
        navigator.popUntil((route) => route.isFirst);
      } else {
        _scrollToTop(_keys[index].currentContext);
      }
      return;
    }
    setState(() {
      _index = index;
      _visited.add(index);
    });
  }

  /// Every tab back at its first screen, then the tab [index] shown.
  void reset(int index) {
    for (final key in _keys) {
      key.currentState?.popUntil((route) => route.isFirst);
    }
    setState(() {
      _index = index;
      _visited.add(index);
    });
  }

  /// Scrolls the tab's main list, the tallest vertical one on screen, back to its top.
  void _scrollToTop(BuildContext? root) {
    ScrollPosition? main;
    void visit(Element element) {
      final widget = element.widget;
      if (widget is Offstage && widget.offstage) return;
      if (element is StatefulElement && element.state is ScrollableState) {
        final state = element.state as ScrollableState;
        final position = state.position;
        if (axisDirectionToAxis(state.axisDirection) == Axis.vertical &&
            position.hasPixels &&
            position.hasViewportDimension &&
            (main == null || position.viewportDimension > main!.viewportDimension)) {
          main = position;
        }
      }
      element.visitChildren(visit);
    }

    (root as Element?)?.visitChildren(visit);
    final position = main;
    if (position == null || position.pixels <= position.minScrollExtent) return;
    unawaited(
      position.animateTo(
        position.minScrollExtent,
        duration: const Duration(milliseconds: 450),
        curve: Curves.easeOutCubic,
      ),
    );
  }

  /// Keeps the bar away while [owner] needs the bottom of the screen.
  void holdBarHidden(Object owner, bool hidden) {
    if (_holders.contains(owner) == hidden) return;
    _later(() => hidden ? _holders.add(owner) : _holders.remove(owner));
  }

  void _onTopRoute(int tab, String? name) {
    final full = name == PhoneTabShell.fullScreenRoute;
    if (_fullScreen.contains(tab) == full) return;
    _later(() => full ? _fullScreen.add(tab) : _fullScreen.remove(tab));
  }

  void _later(VoidCallback change) {
    if (!mounted) return;
    if (SchedulerBinding.instance.schedulerPhase == SchedulerPhase.idle) {
      setState(change);
      return;
    }
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) setState(change);
    });
  }

  @override
  Widget build(BuildContext context) {
    final media = MediaQuery.of(context);
    final shown = _holders.isEmpty && !_fullScreen.contains(_index) && media.viewInsets.bottom == 0;
    final inset = MediaQuery(
      data: media.copyWith(padding: media.padding.copyWith(bottom: shown ? AdaptiveTabBar.extentOf(context) : null)),
      child: Stack(
        children: [
          for (var i = 0; i < widget.tabs.length; i++)
            if (_visited.contains(i))
              Positioned.fill(
                child: Offstage(
                  offstage: i != _index,
                  child: TickerMode(
                    enabled: i == _index,
                    child: Navigator(
                      key: _keys[i],
                      observers: [_observers[i]],
                      onGenerateRoute: (settings) => AppRoute(settings: settings, builder: widget.tabs[i].root),
                    ),
                  ),
                ),
              ),
        ],
      ),
    );

    return _PhoneTabShellScope(
      state: this,
      child: ColoredBox(
        color: AppColors.void_,
        child: Stack(
          children: [
            Positioned.fill(child: inset),
            Positioned(
              left: 0,
              right: 0,
              bottom: 0,
              child: IgnorePointer(
                ignoring: !shown,
                child: AnimatedSlide(
                  offset: shown ? Offset.zero : const Offset(0, 1),
                  duration: const Duration(milliseconds: 200),
                  curve: Curves.easeOut,
                  child: AdaptiveTabBar(
                    items: [for (final tab in widget.tabs) (icon: tab.icon, label: tab.label)],
                    selectedIndex: _index,
                    onSelected: select,
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// For a screen's own scrolling padding: adds the room the tab bar takes at the bottom, so the
/// list runs the full height of the screen, under the bar, and still scrolls clear of it.
extension UnderTabBar on EdgeInsets {
  EdgeInsets underBar(BuildContext context) => copyWith(bottom: bottom + MediaQuery.paddingOf(context).bottom);
}
