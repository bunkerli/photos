import 'dart:io' show Platform;
import 'dart:ui' show ImageFilter;

import 'package:flutter/widgets.dart';
import 'package:flutter/material.dart' show NavigationBar, NavigationDestination, NavigationDestinationLabelBehavior;

import '../theme/app_colors.dart';
import '../theme/app_icons.dart';
import '../theme/app_text.dart';

typedef TabBarItem = ({AppIconType icon, String label});

/// The bottom tab bar, drawn the platform's way: on iOS a flat blurred bar with a hairline, on
/// Android Material 3's navigation bar. It always shows in full; screens never know which they got.
class AdaptiveTabBar extends StatelessWidget {
  static const _flatHeight = 50.0;
  static const _androidHeight = 64.0;

  final List<TabBarItem> items;
  final int selectedIndex;
  final ValueChanged<int> onSelected;

  const AdaptiveTabBar({super.key, required this.items, required this.selectedIndex, required this.onSelected});

  static bool get _android => Platform.isAndroid;

  /// How far the bar reaches up from the bottom of the screen; content that scrolls under it
  /// leaves this much room at its end.
  static double extentOf(BuildContext context) =>
      MediaQuery.viewPaddingOf(context).bottom + (_android ? _androidHeight : _flatHeight);

  /// The shell sits outside any `Scaffold`, so without a [DefaultTextStyle] its labels would get
  /// Flutter's fallback style: yellow double underlines.
  @override
  Widget build(BuildContext context) =>
      DefaultTextStyle(style: AppText.caption(), child: _android ? _material(context) : _flat(context));

  Widget _material(BuildContext context) =>
      MediaQuery.removePadding(context: context, removeTop: true, child: _navigationBar());

  Widget _navigationBar() => NavigationBar(
    height: _androidHeight,
    selectedIndex: selectedIndex,
    onDestinationSelected: onSelected,
    labelBehavior: NavigationDestinationLabelBehavior.alwaysShow,
    backgroundColor: AppColors.raised,
    indicatorColor: AppColors.primary.withValues(alpha: 0.24),
    destinations: [
      for (final item in items)
        NavigationDestination(
          icon: AppIcon(item.icon, size: 24, color: AppColors.inkDim),
          selectedIcon: AppIcon(item.icon, size: 24, color: AppColors.paper),
          label: item.label,
        ),
    ],
  );

  Widget _flat(BuildContext context) => ClipRect(
    child: BackdropFilter(
      filter: ImageFilter.blur(sigmaX: 20, sigmaY: 20),
      child: DecoratedBox(
        decoration: BoxDecoration(
          color: AppColors.void_.withValues(alpha: 0.8),
          border: Border(top: BorderSide(color: AppColors.hairline, width: 0.5)),
        ),
        child: Padding(
          padding: EdgeInsets.only(bottom: MediaQuery.viewPaddingOf(context).bottom),
          child: SizedBox(
            height: _flatHeight,
            child: Row(children: [for (var i = 0; i < items.length; i++) Expanded(child: _flatItem(i))]),
          ),
        ),
      ),
    ),
  );

  Widget _flatItem(int index) {
    final item = items[index];
    final selected = index == selectedIndex;
    final color = selected ? AppColors.cipher : AppColors.paper;
    return Semantics(
      button: true,
      selected: selected,
      label: item.label,
      excludeSemantics: true,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: () => onSelected(index),
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            AppIcon(item.icon, size: 24, color: color),
            const SizedBox(height: 2),
            Text(item.label, maxLines: 1, style: AppText.tabLabel(color: color)),
          ],
        ),
      ),
    );
  }
}
