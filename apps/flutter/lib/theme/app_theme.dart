import 'package:flutter/cupertino.dart' show CupertinoPageTransitionsBuilder;
import 'package:flutter/material.dart';

import 'package:bunkerli_photos/theme/app_colors.dart';
import 'package:bunkerli_photos/theme/app_dimens.dart';
import 'package:bunkerli_photos/theme/app_route.dart';
import 'package:bunkerli_photos/theme/app_text.dart';

/// One `ThemeData` built from the design-system tokens (§9): no Material 3
/// dynamic color, no default elevation/shape, no ripple. If it looks like a
/// stock Material app anywhere, that's a bug against design-system.md.
ThemeData buildAppTheme() {
  final base = AppColors.brightness == Brightness.dark ? const ColorScheme.dark() : const ColorScheme.light();
  final colorScheme = base.copyWith(
    brightness: AppColors.brightness,
    surface: AppColors.void_,
    onSurface: AppColors.paper,
    primary: AppColors.primary,
    onPrimary: AppColors.onPrimary,
    secondary: AppColors.cipher,
    error: AppColors.alert,
  );

  return ThemeData(
    useMaterial3: true,
    colorScheme: colorScheme,
    scaffoldBackgroundColor: AppColors.void_,
    splashFactory: NoSplash.splashFactory,
    highlightColor: Colors.transparent,
    hoverColor: Colors.transparent,
    textTheme: TextTheme(
      displayMedium: AppText.display(),
      headlineSmall: AppText.heading(),
      bodyMedium: AppText.body(),
      bodyLarge: AppText.row(),
      labelSmall: AppText.caption(),
    ),
    dividerTheme: DividerThemeData(color: AppColors.hairline, thickness: 1, space: 1),
    cardTheme: CardThemeData(
      color: AppColors.raised,
      elevation: 0,
      margin: EdgeInsets.zero,
      shape: const RoundedRectangleBorder(borderRadius: BorderRadius.all(Radius.circular(22))),
    ),
    appBarTheme: AppBarTheme(
      backgroundColor: AppColors.void_,
      elevation: 0,
      scrolledUnderElevation: 0,
      surfaceTintColor: Colors.transparent,
    ),
    pageTransitionsTheme: const PageTransitionsTheme(
      builders: {
        TargetPlatform.iOS: CupertinoPageTransitionsBuilder(),
        TargetPlatform.macOS: NoPageTransitionsBuilder(),
        TargetPlatform.android: FadePageTransitionsBuilder(),
        TargetPlatform.linux: FadePageTransitionsBuilder(),
        TargetPlatform.windows: FadePageTransitionsBuilder(),
      },
    ),
    // Toasts: the same flat `raised` surface and hairline border as every
    // other floating element, not Material's grey pill. Floating, and lifted
    // clear of the search/add row that sits at the bottom of the browser.
    snackBarTheme: SnackBarThemeData(
      behavior: SnackBarBehavior.floating,
      backgroundColor: AppColors.raised,
      contentTextStyle: AppText.body(),
      actionTextColor: AppColors.cipher,
      elevation: 0,
      insetPadding: const EdgeInsets.fromLTRB(AppSpacing.lg, 0, AppSpacing.lg, 84),
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(AppRadius.m),
        side: BorderSide(color: AppColors.hairlineStrong),
      ),
    ),
    textSelectionTheme: TextSelectionThemeData(
      cursorColor: AppColors.cipher,
      selectionColor: AppColors.cipherDim,
      selectionHandleColor: AppColors.cipher,
    ),
    iconTheme: IconThemeData(color: AppColors.paper),
    tooltipTheme: const TooltipThemeData(waitDuration: Duration(milliseconds: 800)),
    visualDensity: VisualDensity.standard,
  );
}

/// Token getters do not register inherited-theme dependencies. Rebuild existing
/// elements on an appearance change, including retained routes and const widgets,
/// without replacing their state or navigator.
void refreshAppAppearance(BuildContext context) {
  void refresh(Element element) {
    element.markNeedsBuild();
    element.visitChildElements(refresh);
  }

  context.visitChildElements(refresh);
}
