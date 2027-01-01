import 'package:flutter/material.dart' show Scaffold;
import 'package:flutter/widgets.dart';

import '../theme/app_colors.dart';
import '../theme/app_dimens.dart';
import 'app_header.dart';
import 'app_scrollbar.dart';
import 'screen_header.dart';
import 'settings_layout.dart' show settingsPagePadding;

/// How an [AppScreen.page]'s header sits relative to its body.
enum HeaderSticky {
  /// Above the body, in the column.
  none,

  /// An `AppHeader(floating: true)`: over the body, which scrolls under it (blurred band on iOS and
  /// macOS, in the column elsewhere). Takes the status bar's room itself.
  floating,

  /// An `AppHeader(overlay: true)`: over the body on the blurred band, below the status bar.
  overlay,
}

/// What an [AppScreen.page] leaves clear for its sticky header: the room a scrollable in the body
/// leaves at its top so the first row starts below it. Zero when the header is not over the body.
class ScreenInsets extends InheritedWidget {
  final double top;

  const ScreenInsets({super.key, required this.top, required super.child});

  static double topOf(BuildContext context) => context.dependOnInheritedWidgetOfExactType<ScreenInsets>()?.top ?? 0;

  @override
  bool updateShouldNotify(ScreenInsets old) => top != old.top;
}

/// The one layout of a full screen: the app's background, a safe area that stops at the top (or
/// not at all under a macOS title bar) and runs the full height at the bottom, and a header over
/// a body.
///
/// Running to the bottom is what lets a list scroll under the iOS tab bar's glass. A list in the
/// body keeps clear of the bar by leaving `MediaQuery.paddingOf(context).bottom` at its end: a
/// `ListView` with no `padding` does it by itself, one with a `padding` adds
/// [UnderTabBar.underBar]. Screens use this instead of their own `Scaffold` + `SafeArea`, so the
/// rule lives here.
///
/// It takes the [AppHeader], keeps it sticky (over the body, which scrolls under it) when asked,
/// and can hold a footer that stays at the bottom. It works out the room the sticky header takes
/// and hands it to the body ([ScreenInsets], and to scroll bars as a `ScrollInset`), so no screen
/// measures its own header.
class AppScreen extends StatelessWidget {
  final Widget header;
  final Widget body;
  final Widget? footer;
  final HeaderSticky sticky;

  /// A [header], the [body] filling the rest, and a [footer] under it that stays put.
  ///
  /// [sticky] says how the header was built; the body then runs under it and finds the room to
  /// leave through [ScreenInsets.topOf]. The body
  /// starts flush under the header, on every screen: neither adds space between them. With a
  /// footer, the footer clears the tab bar and the home indicator, so the body does not.
  const AppScreen({super.key, required this.header, required this.body, this.footer, this.sticky = HeaderSticky.none});

  /// How much of the top of the body a sticky header covers.
  double _extent(BuildContext context) {
    if (sticky == HeaderSticky.overlay) return ScreenHeader.extent;
    if (sticky == HeaderSticky.floating && AppHeader.floats) {
      return AppHeader.extentOf(context);
    }
    return 0;
  }

  @override
  Widget build(BuildContext context) {
    final floatsOverStatusBar = sticky == HeaderSticky.floating && AppHeader.floats;
    return Scaffold(
      backgroundColor: AppColors.void_,
      body: SafeArea(top: !floatsOverStatusBar && !ScreenHeader.inline, bottom: false, child: _page(context)),
    );
  }

  Widget _page(BuildContext context) {
    final extent = _extent(context);
    Widget content = ScrollInset(
      top: extent,
      child: ScreenInsets(top: extent, child: body),
    );
    if (footer != null) {
      content = MediaQuery.removePadding(context: context, removeBottom: true, child: content);
    }
    final bar = footer == null ? null : _footerBar(context);
    if (extent > 0) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Expanded(
            child: Stack(
              children: [
                Positioned.fill(child: content),
                Positioned(top: 0, left: 0, right: 0, child: header),
              ],
            ),
          ),
          ?bar,
        ],
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        header,
        Expanded(child: content),
        ?bar,
      ],
    );
  }

  Widget _footerBar(BuildContext context) => DecoratedBox(
    decoration: BoxDecoration(
      color: AppColors.void_,
      border: Border(top: BorderSide(color: AppColors.hairline, width: 0.5)),
    ),
    child: Padding(
      padding: EdgeInsets.fromLTRB(
        settingsPagePadding.left,
        AppSpacing.md,
        settingsPagePadding.right,
        AppSpacing.md + MediaQuery.paddingOf(context).bottom,
      ),
      child: footer,
    ),
  );
}
