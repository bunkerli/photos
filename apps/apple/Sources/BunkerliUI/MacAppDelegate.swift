#if os(macOS)
import AppKit

/// Quits the app once its last window closes, as the Flutter apps did. SwiftUI only does this by
/// itself when a `Window` is the app's sole scene, and both apps also have a Mirror window group.
public final class MacAppDelegate: NSObject, NSApplicationDelegate {
    public func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}
#endif
