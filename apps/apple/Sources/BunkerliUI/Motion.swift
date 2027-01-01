import Accessibility
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// The system's Reduce Motion setting: what would grow, slide or fly across the screen fades instead.
@MainActor
public enum Motion {
    public static var reduced: Bool {
        #if os(macOS)
        NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        #else
        UIAccessibility.isReduceMotionEnabled
        #endif
    }

    /// `moving`, or a fade with Reduce Motion on.
    public static func transition(_ moving: AnyTransition) -> AnyTransition { reduced ? .opacity : moving }

    /// `moving`, or none with Reduce Motion on, for what scrolls or changes place.
    public static func animation(_ moving: Animation) -> Animation? { reduced ? nil : moving }

    /// Has VoiceOver read out something that appears on its own and goes away again.
    static func announce(_ text: String) { AccessibilityNotification.Announcement(text).post() }
}
