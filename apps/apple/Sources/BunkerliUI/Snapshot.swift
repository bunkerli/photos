#if os(macOS)
import AppKit
import SwiftUI
/// `--snapshot <png> [seconds] [scroll px]`: writes the window's contents to a PNG after a while
/// and quits, for checking how the app looks without a screen. `--snapshot-size <w>x<h>` first sets
/// the window's content to that size and writes it at 1x, without the frame's shadow, as the
/// screenshot tests do (`tests/ui/screenshots/platforms/macos.mjs`), with legacy scroll bars. `--snapshot-on-signal <dir>` instead keeps
/// running and writes the window to <dir>/<n>.png (n = 1, 2, …) each time the process gets
/// SIGUSR1, for the cold-start tests, which decide when.
/// `--snapshot-layers` draws the layers itself instead of capturing the window.
/// `--press right,shift-down,space,delete` first presses those keys in the window, a third of a
/// second apart from halfway through the wait on. `click:600x40` clicks that far from the window's
/// top left, `select:600x40` Command-clicks and `menu:600x40` right-clicks there and logs the menu's items.
public enum Snapshot {
    private static var signalSource: DispatchSourceSignal?

    public static func scheduleIfAsked() {
        let a = DevArgs.all
        let size: NSSize? = a.firstIndex(of: "--snapshot-size").flatMap { j in
            let wh = a.count > j + 1 ? a[j + 1].split(separator: "x").compactMap { Double($0) } : []
            return wh.count == 2 ? NSSize(width: wh[0], height: wh[1]) : nil
        }
        if let i = a.firstIndex(of: "--snapshot-on-signal"), a.count > i + 1 {
            onSignal(dir: a[i + 1], size: size)
            return
        }
        guard let i = a.firstIndex(of: "--snapshot"), a.count > i + 1 else { return }
        let path = a[i + 1]
        let delay = a.count > i + 2 ? Double(a[i + 2]) ?? 6 : 6
        if let j = a.firstIndex(of: "--press"), a.count > j + 1 { press(a[j + 1].split(separator: ",").map(String.init), from: delay / 2) }
        let scroll = a.count > i + 3 ? Double(a[i + 3]) ?? 0 : 0
        let after = a.count > i + 4 ? Double(a[i + 4]) ?? 3 : 3
        if let size {
            DispatchQueue.main.async { NSApp.appearance = NSAppearance(named: .aqua) }
            DispatchQueue.main.asyncAfter(deadline: .now() + min(2, delay / 2)) { NSApp.windows.first(where: { $0.contentView != nil }).map { place($0, size) } }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) {
            if DevArgs.all.contains("--bench"), let view = NSApp.windows.first(where: { $0.contentView != nil })?.contentView {
                Snapshot.benchScroll(view) { exit(0) }
                return
            }
            guard let window = NSApp.windows.first(where: { $0.contentView != nil }), let view = window.contentView else { exit(3) }
            if let size { place(window, size) }
            if scroll > 0, let scrollView = Snapshot.find(NSScrollView.self, in: view) {
                scrollView.contentView.scroll(to: NSPoint(x: 0, y: scroll))
                scrollView.reflectScrolledClipView(scrollView.contentView)
            }
            DispatchQueue.main.asyncAfter(deadline: .now() + (scroll > 0 ? after : size != nil ? 1.5 : 0.1)) {
                view.layoutSubtreeIfNeeded()
                if DevArgs.all.contains("--scrollers") { Snapshot.dumpScrollers(view) }
                if DevArgs.all.contains("--snapshot-layers") {
                    let rep = drawnLayers(view)
                    try? rep?.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: path))
                    exit(rep == nil ? 4 : 0)
                }
                let id = CGWindowID(window.windowNumber)
                if let cg = CGWindowListCreateImage(.null, .optionIncludingWindow, id, size == nil ? [.bestResolution] : [.nominalResolution, .boundsIgnoreFraming]) {
                    let rep = NSBitmapImageRep(cgImage: cg)
                    try? rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: path))
                    exit(0)
                }
                guard let rep = view.bitmapImageRepForCachingDisplay(in: view.bounds) else { exit(4) }
                view.cacheDisplay(in: view.bounds, to: rep)
                try? rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: path))
                exit(0)
            }
        }
    }

    /// The window's layers drawn by Core Animation in this process: no materials or system chrome,
    /// but it works on a machine whose windows cannot be captured (a VM without a screen).
    private static func drawnLayers(_ view: NSView) -> NSBitmapImageRep? {
        guard let root = view.superview ?? Optional(view), let layer = root.layer,
              let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(root.bounds.width), pixelsHigh: Int(root.bounds.height), bitsPerSample: 8, samplesPerPixel: 4,
                                         hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
              let context = NSGraphicsContext(bitmapImageRep: rep)?.cgContext else { return nil }
        context.setFillColor(NSColor.windowBackgroundColor.cgColor)
        context.fill(root.bounds)
        layer.render(in: context)
        return rep
    }

    private static let keyCodes: [String: UInt16] = ["left": 123, "right": 124, "down": 125, "up": 126, "space": 49, "return": 36, "delete": 51, "escape": 53]

    private static func press(_ keys: [String], from start: Double) {
        for (n, key) in keys.enumerated() {
            DispatchQueue.main.asyncAfter(deadline: .now() + start + Double(n) / 3) {
                if let window = NSApp.windows.first(where: { $0.contentView != nil }), ["click:", "select:", "menu:"].contains(where: key.hasPrefix) { return click(key, in: window) }
                guard let window = NSApp.windows.first(where: { $0.contentView != nil }), let code = keyCodes[key.replacingOccurrences(of: "shift-", with: "")],
                      let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: key.hasPrefix("shift-") ? .shift : [], timestamp: ProcessInfo.processInfo.systemUptime,
                                                   windowNumber: window.windowNumber, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: code) else { return }
                window.sendEvent(event)
            }
        }
    }

    private static func click(_ key: String, in window: NSWindow) {
        let parts = key.split(whereSeparator: { ":x".contains($0) }).compactMap { Double($0) }
        guard parts.count == 2 else { return }
        let right = key.hasPrefix("menu:")
        let at = NSPoint(x: parts[0], y: window.frame.height - parts[1])
        func event(_ type: NSEvent.EventType) -> NSEvent? {
            NSEvent.mouseEvent(with: type, location: at, modifierFlags: key.hasPrefix("select:") ? .command : [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)
        }
        if right {
            var token: NSObjectProtocol?
            token = NotificationCenter.default.addObserver(forName: NSMenu.didBeginTrackingNotification, object: nil, queue: nil) { note in
                MainActor.assumeIsolated {
                    guard let menu = note.object as? NSMenu else { return }
                    FileHandle.standardError.write(Data("menu: \(menu.items.map { $0.isSeparatorItem ? "-" : $0.title }.joined(separator: " | "))\n".utf8))
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.2) { menu.cancelTrackingWithoutAnimation() }
                }
                token.map(NotificationCenter.default.removeObserver)
            }
        }
        // The release is queued first: a view that follows the mouse waits for it inside the press.
        event(right ? .rightMouseUp : .leftMouseUp).map { NSApp.postEvent($0, atStart: false) }
        event(right ? .rightMouseDown : .leftMouseDown).map(window.sendEvent)
    }

    private static func onSignal(dir: String, size: NSSize?) {
        stayInBackground()
        DispatchQueue.main.async { NSApp.appearance = NSAppearance(named: .aqua) }
        if let size { DispatchQueue.main.asyncAfter(deadline: .now() + 1) { NSApp.windows.first(where: { $0.contentView != nil }).map { place($0, size) } } }
        signal(SIGUSR1, SIG_IGN)
        var taken = 0
        let source = DispatchSource.makeSignalSource(signal: SIGUSR1, queue: .main)
        source.setEventHandler {
            guard let window = NSApp.windows.first(where: { $0.contentView != nil }) else { return }
            if let size { place(window, size) }
            taken += 1
            let path = URL(fileURLWithPath: dir).appendingPathComponent("\(taken).png")
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
                window.contentView?.layoutSubtreeIfNeeded()
                let id = CGWindowID(window.windowNumber)
                guard let cg = CGWindowListCreateImage(.null, .optionIncludingWindow, id, size == nil ? [.bestResolution] : [.nominalResolution, .boundsIgnoreFraming]),
                      let png = NSBitmapImageRep(cgImage: cg).representation(using: .png, properties: [:]) else { return }
                let partial = path.appendingPathExtension("partial")
                try? png.write(to: partial)
                try? FileManager.default.moveItem(at: partial, to: path)
            }
        }
        source.resume()
        signalSource = source
    }

    private static var activation: NSObjectProtocol?

    /// The screenshot tests run while someone works on the Mac: the app never takes the focus, the
    /// Dock or the menu bar, and gives the focus straight back if anything activates it.
    private static func stayInBackground() {
        NSApplication.shared.setActivationPolicy(.accessory)
        activation = NotificationCenter.default.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { NSApp.deactivate() }
        }
    }

    static func place(_ window: NSWindow, _ size: NSSize) {
        window.setContentSize(size)
        window.setFrameTopLeftPoint(NSPoint(x: 40, y: (window.screen?.visibleFrame.maxY ?? 1000) - 40))
        window.contentView.map(legacyScrollers)
    }

    /// Scroll bars as with a mouse connected, so a capture does not depend on the input devices.
    static func legacyScrollers(_ view: NSView) {
        if let scroll = view as? NSScrollView, scroll.scrollerStyle != .legacy { scroll.scrollerStyle = .legacy }
        view.subviews.forEach(legacyScrollers)
    }

    static func dumpScrollers(_ view: NSView) {
        if let s = view as? NSScrollView, let bar = s.verticalScroller {
            let w = view.window?.contentView?.bounds.height ?? 0
            let f = bar.convert(bar.bounds, to: nil)
            FileHandle.standardError.write(Data("scroller y(top)=\(w - f.maxY) height=\(f.height) window=\(w) hidden=\(bar.isHidden) insets=\(s.scrollerInsets.top) scrollTop=\(w - s.convert(s.bounds, to: nil).maxY) scrollH=\(s.bounds.height) contentInsetTop=\(s.contentInsets.top)\n".utf8))
        }
        for sub in view.subviews { dumpScrollers(sub) }
    }

    /// Scrolls the first tall scroll view from top to bottom in 150 steps and says how long the main
    /// thread took between them.
    static func benchScroll(_ view: NSView, done: @escaping () -> Void) {
        func all(_ v: NSView) -> [NSScrollView] { (v as? NSScrollView).map { [$0] } ?? [] + v.subviews.flatMap(all) }
        let found = all(view).filter { ($0.documentView?.frame.height ?? 0) > $0.bounds.height * 1.5 }
        let scroll = found.first ?? all(view).first
        let doc = scroll?.documentView
        let total = max((doc?.frame.height ?? 0) - (scroll?.bounds.height ?? 0), 0)
        var times: [Double] = []
        var last = CACurrentMediaTime()
        var step = 0
        Timer.scheduledTimer(withTimeInterval: 1.0 / 120, repeats: true) { timer in
            let now = CACurrentMediaTime()
            times.append((now - last) * 1000)
            last = now
            step += 1
            if total > 0, let scroll { scroll.contentView.scroll(to: NSPoint(x: 0, y: total * Double(step) / 150)); scroll.reflectScrolledClipView(scroll.contentView) }
            if step >= (total > 0 ? 150 : 900) {
                timer.invalidate()
                let sorted = times.sorted()
                let avg = times.reduce(0, +) / Double(times.count)
                FileHandle.standardError.write(Data(String(format: "bench: content %.0f pt (scrolling %@), avg %.1f ms, p95 %.1f ms, max %.1f ms, >33ms: %d of %d\n", doc?.frame.height ?? 0, total > 0 ? "yes" : "no", avg, sorted[Int(Double(sorted.count) * 0.95)], sorted.last ?? 0, times.filter { $0 > 33 }.count, times.count).utf8))
                done()
            }
        }
    }

    static func find<T: NSView>(_ type: T.Type, in view: NSView) -> T? {
        if let v = view as? T { return v }
        for sub in view.subviews { if let v = find(type, in: sub) { return v } }
        return nil
    }
}

#endif
