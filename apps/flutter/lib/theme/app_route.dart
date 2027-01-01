import 'dart:io';

import 'package:flutter/material.dart';

/// The one route type the app pushes. On iOS it gets the platform slide and,
/// with it, the swipe-from-the-left-edge back gesture (which a hand-rolled
/// fade route can't have), in 200 ms — the stock 300 ms reads as sluggish in a
/// browser where you're constantly going in and out of folders. On macOS
/// there's no transition at all, like a desktop app switching views (sidebar
/// places, folders, libraries); elsewhere it fades in 200 ms.
class AppRoute<T> extends MaterialPageRoute<T> {
  AppRoute({required super.builder, super.fullscreenDialog, super.settings});

  static Duration get duration => Platform.isMacOS ? Duration.zero : const Duration(milliseconds: 200);

  @override
  Duration get transitionDuration => duration;

  @override
  Duration get reverseTransitionDuration => duration;
}

/// [AppRoute] for a navigator's `pages` (the macOS shells' content), so switching the page (e.g.
/// the library) has the same transition, none on macOS.
class AppPage<T> extends Page<T> {
  final Widget child;

  const AppPage({super.key, required this.child});

  @override
  Route<T> createRoute(BuildContext context) => AppRoute<T>(settings: this, builder: (_) => child);
}

/// No transition: the new page is simply there.
class NoPageTransitionsBuilder extends PageTransitionsBuilder {
  const NoPageTransitionsBuilder();

  @override
  Widget buildTransitions<T>(
    PageRoute<T> route,
    BuildContext context,
    Animation<double> animation,
    Animation<double> secondaryAnimation,
    Widget child,
  ) => child;
}

/// A plain fade, for platforms with no edge-swipe convention.
class FadePageTransitionsBuilder extends PageTransitionsBuilder {
  const FadePageTransitionsBuilder();

  @override
  Widget buildTransitions<T>(
    PageRoute<T> route,
    BuildContext context,
    Animation<double> animation,
    Animation<double> secondaryAnimation,
    Widget child,
  ) {
    return FadeTransition(
      opacity: CurvedAnimation(parent: animation, curve: Curves.easeOut),
      child: child,
    );
  }
}
