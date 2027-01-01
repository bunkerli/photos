#if os(iOS)
import SwiftUI
import UIKit

/// The tab bar always shows in full: iOS 26 would shrink it to its selected item while the content
/// scrolls.
public struct FullTabBar: ViewModifier {
    public init() {}

    public func body(content: Content) -> some View {
        if #available(iOS 26.0, *) {
            content.tabBarMinimizeBehavior(.never)
        } else {
            content
        }
    }
}

/// The leading title of a tab's first screen (iOS 26 `inlineLarge`) in the headline text style,
/// the size of the header's title before it was the system's, rather than the 34 pt large title.
/// Still the system's title, so the bar lays it out and truncates it before the actions.
@MainActor
public enum BarTitle {
    public static func apply() {
        UINavigationBar.appearance().largeTitleTextAttributes = [.font: UIFont.preferredFont(forTextStyle: .headline)]
    }
}
#endif
