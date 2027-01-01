#if os(macOS)
import AppKit
#else
import UIKit
#endif

#if os(macOS)
/// Esc does one thing per press, the topmost first: a dialog, the selection, the viewer, a screen's
/// own selection, then back out of an album. Esc that closes a menu or popover is that menu's
/// alone, so going back takes a second press; so is Esc in a text field with text in it (a search
/// field clears), while in an empty one it goes on to the screen. Esc with nothing to do is
/// swallowed so AppKit does not beep.
@MainActor
public enum EscapeKey {
    private static var monitor: Any?
    private static var menuClosedAt = Date.distantPast

    public static func install(_ responder: EscapeResponder) {
        guard monitor == nil else { return }
        for name in [NSMenu.didEndTrackingNotification, NSPopover.didCloseNotification] {
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { _ in
                MainActor.assumeIsolated { menuClosedAt = Date() }
            }
        }
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak responder] event in
            guard event.keyCode == 53, event.modifierFlags.intersection([.command, .option, .control, .shift]).isEmpty, let responder else { return event }
            guard let window = event.window, window.isKeyWindow, !(window is NSPanel), window.attachedSheet == nil else { return event }
            if Date().timeIntervalSince(menuClosedAt) < 0.3 { return nil }
            if let field = window.firstResponder as? NSTextView, !field.string.isEmpty, !responder.dialogOpen { return event }
            _ = responder.escape()
            return nil
        }
    }
}

#endif

/// Whoever answers Esc: the app's model.
@MainActor
public protocol EscapeResponder: AnyObject {
    var dialogOpen: Bool { get }
    /// What Esc does on screen now; false when it does nothing.
    func escape() -> Bool
}

/// A screen's own use of Esc (clearing its selection), registered while it is on screen.
public final class EscapeHandler {
    public let run: () -> Bool
    public init(_ run: @escaping () -> Bool) { self.run = run }
}
