/// Spacing and radius scales from design-system.md §4.
abstract final class AppSpacing {
  static const xs = 4.0;
  static const sm = 8.0;
  static const md = 12.0;
  static const lg = 16.0;
  static const xl = 20.0;
  static const xxl = 24.0;
  static const xxxl = 32.0;
  static const huge = 40.0;
}

abstract final class AppRadius {
  static const s = 8.0;
  static const m = 14.0;
  static const l = 22.0;
  static const full = 999.0;
}

/// The header row's round icon buttons ([HeaderIconButton], [StatusIndicatorButton]) are a
/// fixed 36px tall; every pill-shaped control sharing that row ([StatusBadge], [SegmentedPills])
/// matches it exactly instead of sizing to its own padding, so a row mixing both never has one
/// control taller than its neighbor.
abstract final class AppDimens {
  static const headerControl = 36.0;
}
