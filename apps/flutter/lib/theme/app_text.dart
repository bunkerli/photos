import 'package:flutter/widgets.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';

import 'app_platform.dart';

/// Type roles from design-system.md §3. One family (Geist); roles differ by size and weight.
abstract final class AppText {
  /// [style] at [weight]. `copyWith(fontWeight:)` alone doesn't work on these styles: google_fonts
  /// picks the font file (the family name) when the style is made, so the weight must be
  /// resolved again.
  static TextStyle weighted(TextStyle style, FontWeight weight) => style.copyWith(fontWeight: weight);

  static TextStyle display({Color? color}) =>
      TextStyle(fontSize: 40, height: 1.1, fontWeight: FontWeight.w600, color: color ?? AppColors.paper);

  static TextStyle heading({Color? color}) =>
      TextStyle(fontSize: 21, height: 1.25, fontWeight: FontWeight.w500, color: color ?? AppColors.paper);

  /// A screen's title in its header row (and the macOS breadcrumb), the one title style of every
  /// navbar. On macOS it is 17 pt, like a native title bar; on iOS 16.5 pt, the Albums title.
  static TextStyle screenTitle({Color? color}) => TextStyle(
    fontSize: AppPlatform.isDesktop ? 17 : 16.5,
    height: AppPlatform.isDesktop ? 1.25 : 1.3,
    fontWeight: FontWeight.w400,
    color: color ?? AppColors.paper,
  );

  /// A row in the macOS sidebar.
  static TextStyle sidebar({Color? color}) =>
      TextStyle(fontSize: 13.5, height: 1.4, fontWeight: FontWeight.w400, color: color ?? AppColors.paper);

  static TextStyle body({Color? color}) =>
      TextStyle(fontSize: 15.5, height: 1.5, fontWeight: FontWeight.w400, color: color ?? AppColors.paper);

  static TextStyle row({Color? color}) =>
      TextStyle(fontSize: 14.5, height: 1.4, fontWeight: FontWeight.w400, color: color ?? AppColors.paper);

  /// Text in macOS controls (search field, menu rows, buttons), which are smaller than touch ones.
  static TextStyle control({Color? color}) => row(color: color).copyWith(fontSize: 13, height: 1.2);

  /// A name under an icon in the file grid.
  static TextStyle tileName({bool compact = false}) => row().copyWith(fontSize: compact ? 11.5 : 12.5, height: 1.25);

  /// A tab bar label.
  static TextStyle tabLabel({Color? color}) => caption(color: color).copyWith(fontSize: 10);

  static TextStyle caption({Color? color}) => TextStyle(
    fontSize: 12,
    height: 1.4,
    fontWeight: FontWeight.w400,
    letterSpacing: 0.3,
    color: color ?? AppColors.inkDim,
  );

  /// Sizes, dates, hosts and other values: Geist with tabular figures so numbers line up.
  static TextStyle data({Color? color}) => TextStyle(
    fontSize: 12.5,
    height: 1.5,
    fontWeight: FontWeight.w400,
    fontFeatures: const [FontFeature.tabularFigures()],
    color: color ?? AppColors.inkDim,
  );
}
