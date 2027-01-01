#if os(macOS)
import AppKit

/// The menu a right click opens over an item of a collection, made from the same actions the
/// selection's header shows.
@MainActor
public enum ContextMenu {
    private final class Choice: NSObject {
        let key: String
        let choose: (String) -> Void

        init(key: String, choose: @escaping (String) -> Void) {
            self.key = key
            self.choose = choose
        }

        @objc func picked() { choose(key) }
    }

    /// Opens the menu where `event` happened; `closed` is called when it is gone. An open menu runs
    /// its own event loop, so it is opened from the run loop: inside a main queue block (a `Task`)
    /// it would hold up everything else on the main queue for as long as it is open.
    public static func show(_ actions: [SheetAction], at event: NSEvent, in view: NSView, choose: @escaping (String) -> Void, closed: @escaping () -> Void = {}) {
        guard !actions.isEmpty, view.window != nil else { return closed() }
        let menu = menu(actions, choose)
        RunLoop.main.perform {
            MainActor.assumeIsolated {
                NSMenu.popUpContextMenu(menu, with: event, for: view)
                closed()
            }
        }
    }

    private static func menu(_ actions: [SheetAction], _ choose: @escaping (String) -> Void) -> NSMenu {
        let menu = NSMenu()
        for action in actions {
            if action.separatorBefore, menu.numberOfItems > 0 { menu.addItem(.separator()) }
            let item = NSMenuItem(title: action.label, action: nil, keyEquivalent: "")
            item.image = NSImage(systemSymbolName: action.symbol, accessibilityDescription: nil)
            item.state = action.selected ? .on : .off
            if action.children.isEmpty {
                let choice = Choice(key: action.key, choose: choose)
                item.representedObject = choice
                item.target = choice
                item.action = #selector(Choice.picked)
            } else {
                item.submenu = self.menu(action.children, choose)
            }
            menu.addItem(item)
        }
        return menu
    }
}
#endif
