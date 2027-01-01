import BunkerliUI
import BunkerliKit
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

let tileGap: CGFloat = 1


/// A round 22 pt mark on a tile (a badge, or the select mark).
func circle(_ symbol: String, tint: PlatformColor, fill: PlatformColor, stroke: PlatformColor? = nil) -> CGImage? {
    let size = CGSize(width: 22, height: 22)
    let glyph = symbol.isEmpty ? nil : symbolImage(symbol, pointSize: 11, weight: .medium, tint: tint)
    return drawnImage(size: size) { context in
        let rect = CGRect(origin: .zero, size: size)
        context.setFillColor(fill.cgColor)
        context.fillEllipse(in: rect.insetBy(dx: stroke == nil ? 0 : 0.75, dy: stroke == nil ? 0 : 0.75))
        if let stroke {
            context.setStrokeColor(stroke.cgColor)
            context.setLineWidth(1.5)
            context.strokeEllipse(in: rect.insetBy(dx: 0.75, dy: 0.75))
        }
        if let glyph {
            let w = CGFloat(glyph.width) / symbolScale, h = CGFloat(glyph.height) / symbolScale
            let at = CGRect(x: (size.width - w) / 2, y: (size.height - h) / 2, width: w, height: h)
            context.saveGState()
            context.translateBy(x: 0, y: at.maxY + at.minY)
            context.scaleBy(x: 1, y: -1)
            context.draw(glyph, in: at)
            context.restoreGState()
        }
    }
}

/// The dots the tiles show until their picture arrives (`PatternBackground`, dots at 0.1).
func dotsPattern() -> PlatformColor {
    let spacing: CGFloat = 13
    let dot = drawnImage(size: CGSize(width: spacing, height: spacing), scale: 2) { context in
        context.setFillColor(Theme.labelNS.withAlphaComponent(0.1).cgColor)
        context.fillEllipse(in: CGRect(x: spacing / 2 - 1, y: spacing / 2 - 1, width: 2, height: 2))
    }
    guard let dot else { return .clear }
    #if os(macOS)
    return NSColor(patternImage: NSImage(cgImage: dot, size: NSSize(width: spacing, height: spacing)))
    #else
    return UIColor(patternImage: UIImage(cgImage: dot, scale: 2, orientation: .up))
    #endif
}

/// One photo's square in the grid, drawn in layers so it is the same on both platforms.
final class TileView: PlatformView {
    let imageLayer = PhotoTileLayer()
    let dots = CALayer()
    let overlay = CALayer()
    let marks = CALayer()
    private var badgeLayers: [CALayer] = []
    private static let scrim = Theme.scrimNS
    private static let onScrim = Theme.onScrimNS
    private static let badges: [String: CGImage?] = [
        "stack": circle("square.on.square", tint: onScrim, fill: scrim),
        "play": circle("play.fill", tint: onScrim, fill: scrim),
        "star": circle("star.fill", tint: onScrim, fill: scrim),
        "clock": circle("clock", tint: onScrim, fill: scrim),
        "alert": circle("exclamationmark.circle", tint: Theme.alertNS, fill: scrim),
        "conflict": circle("exclamationmark.triangle", tint: Theme.alertNS, fill: scrim),
    ]
    private static let selectOn = circle("checkmark", tint: Theme.backgroundNS, fill: Theme.cipherNS)
    private static let selectOff = circle("", tint: .clear, fill: scrim, stroke: onScrim)
    private let selectMark = CALayer()
    #if os(macOS)
    /// Around the tile the arrow keys are on.
    private let ring = CALayer()
    /// What a press through VoiceOver does.
    var onPress: (() -> Void)?
    #endif

    private var root: CALayer {
        #if os(macOS)
        layer!
        #else
        layer
        #endif
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        #if os(macOS)
        wantsLayer = true
        layer = stillRootLayer()
        #endif
        root.backgroundColor = Theme.sunkenNS.cgColor
        dots.backgroundColor = dotsPattern().cgColor
        root.addSublayer(dots)
        root.addSublayer(imageLayer)
        overlay.backgroundColor = Theme.cipherNS.withAlphaComponent(0.14).cgColor
        overlay.borderColor = Theme.cipherNS.cgColor
        overlay.borderWidth = 2
        overlay.isHidden = true
        root.addSublayer(overlay)
        root.addSublayer(marks)
        selectMark.isHidden = true
        root.addSublayer(selectMark)
        #if os(macOS)
        ring.borderColor = NSColor.keyboardFocusIndicatorColor.cgColor
        ring.borderWidth = 4
        ring.isHidden = true
        root.addSublayer(ring)
        #endif
    }

    required init?(coder: NSCoder) { fatalError() }

    /// `y` measured from the top, in this platform's layer coordinates.
    private func top(_ y: CGFloat, height: CGFloat) -> CGFloat {
        #if os(macOS)
        bounds.height - y - height
        #else
        y
        #endif
    }

    #if os(macOS)
    override func layout() {
        super.layout()
        place()
    }
    #else
    override func layoutSubviews() {
        super.layoutSubviews()
        place()
    }
    #endif

    private func place() {
        imageLayer.place(in: bounds, turns: turns)
        guard bounds != placedBounds else { return }
        placedBounds = bounds
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        dots.frame = bounds
        overlay.frame = bounds
        #if os(macOS)
        ring.frame = bounds
        #endif
        selectMark.frame = CGRect(x: 6, y: top(6, height: 22), width: 22, height: 22)
        placeBadges()
        CATransaction.commit()
    }

    private var placedBounds = CGRect.null
    private var turns = 0
    private var badgeNames: [String] = []
    private var statusName: String?
    private var selection: (selecting: Bool, selected: Bool)?

    private func placeBadges() {
        badgeLayers.forEach { $0.removeFromSuperlayer() }
        badgeLayers = []
        var x: CGFloat = 6
        let y = top(bounds.height - 28, height: 22)
        for name in badgeNames {
            badgeLayers.append(badge(name, at: CGPoint(x: x, y: y)))
            x += 26
        }
        if let status = statusName {
            badgeLayers.append(badge(status, at: CGPoint(x: bounds.width - 6 - 22, y: y)))
        }
    }

    private func badge(_ name: String, at origin: CGPoint) -> CALayer {
        let l = CALayer()
        l.contents = Self.badges[name] ?? nil
        l.frame = CGRect(origin: origin, size: CGSize(width: 22, height: 22))
        root.addSublayer(l)
        return l
    }

    /// Draws the photo's badges again, only when they changed.
    private func setBadges(_ names: [String], status: String?) {
        guard names != badgeNames || status != statusName else { return }
        badgeNames = names
        statusName = status
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        placeBadges()
        CATransaction.commit()
    }

    func decorate(_ photo: PhotoInfo?, selecting: Bool, selected: Bool) {
        #if os(macOS)
        setAccessibilityElement(photo != nil)
        setAccessibilityRole(.button)
        setAccessibilityLabel(photo?.name)
        #else
        isAccessibilityElement = photo != nil
        accessibilityLabel = photo?.name
        #endif
        guard let photo else {
            turns = 0
            setBadges([], status: nil)
            select(selecting: false, selected: false)
            return
        }
        turns = Int(photo.quarterTurns & 3)
        imageLayer.place(in: bounds, turns: turns)
        var names: [String] = []
        if photo.stackSize > 1 { names.append("stack") }
        if photo.isVideo { names.append("play") }
        let status: String? = switch photo.pendingStatus {
        case nil: nil
        case "failed": "alert"
        case "conflicted": "conflict"
        default: "clock"
        }
        setBadges(names, status: status)
        select(selecting: selecting, selected: selected)
    }

    /// The whole tile fades in: its photo just arrived on screen (an import or sync) while the grid
    /// stood still. Added explicitly, so the root layer's disabled actions do not stop it.
    func fadeIn() {
        let fade = CABasicAnimation(keyPath: "opacity")
        fade.fromValue = 0
        fade.toValue = 1
        fade.duration = 0.2
        root.add(fade, forKey: "arrive")
    }

    #if os(macOS)
    func focus(_ on: Bool) {
        guard ring.isHidden == on else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        ring.isHidden = !on
        CATransaction.commit()
    }

    override func accessibilityPerformPress() -> Bool {
        guard let onPress else { return false }
        onPress()
        return true
    }
    #endif

    func stopFade() { root.removeAnimation(forKey: "arrive") }

    func select(selecting: Bool, selected: Bool) {
        if let selection, selection == (selecting, selected) { return }
        selection = (selecting, selected)
        #if os(iOS)
        accessibilityTraits = selected ? [.button, .selected] : .button
        #else
        setAccessibilitySelected(selected)
        #endif
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        overlay.isHidden = !selected
        selectMark.isHidden = !selecting
        selectMark.contents = selected ? Self.selectOn : Self.selectOff
        CATransaction.commit()
    }
}

/// One tile's thumbnail request (`_PhotoTileState`): a tile is built while it is within a viewport
/// of the screen, and asks at once, at high priority on screen and low off it, ranked live by
/// where it is against where the grid is scrolled. `pause` drops the request in flight and leaves
/// the tile to ask again; `cancel` ends it. A request deferred by a fast scroll is asked again when
/// the scroll settles (`TileLoader`).
final class TileLoad: TileSink, @unchecked Sendable {
    let index: Int
    let hash: String
    var ticket: TileTicket?
    var high = false
    var waitingUntilVisible = false
    var waitingForSettle = false
    var done = false
    /// Its decoded picture was handed to the tiles showing it.
    var delivered = false
    fileprivate var released = false
    fileprivate let ask: (TileLoad) -> TileTicket?
    fileprivate let onLoaded: (TileLoad, String, String) -> Void
    fileprivate weak var loader: TileLoader?

    fileprivate init(index: Int, hash: String, loader: TileLoader, ask: @escaping (TileLoad) -> TileTicket?, loaded: @escaping (TileLoad, String, String) -> Void) {
        self.index = index
        self.hash = hash
        self.loader = loader
        self.ask = ask
        self.onLoaded = loaded
    }

    func pause() {
        ticket?.cancel()
        ticket = nil
    }

    func cancel() {
        released = true
        pause()
        loader?.drop(self)
    }

    func loaded(hash: String, path: String) {
        DispatchQueue.main.async { [weak self] in
            guard let self, !released else { return }
            done = true
            ticket = nil
            loader?.drop(self)
            onLoaded(self, hash, path)
        }
    }

    func deferred() {
        DispatchQueue.main.async { [weak self] in
            guard let self, !released else { return }
            ticket = nil
            loader?.deferred(self)
        }
    }

    func failed(hash: String, message: String) {}
}

/// How long a grid goes without a scroll update before it counts as stopped: a few frames. Only for
/// a finger or the scroll bar held still, which report no end; every other stop is reported at once.
let scrollStall: DispatchTimeInterval = .milliseconds(50)

/// How every grid asks for its thumbnails, so the rules are in one place: while the grid is scrolled
/// fast no request makes a network fetch (only what is on the device is delivered, the rest is
/// deferred), requests on their way when it turns fast are asked again, and deferred ones are
/// asked again when the scroll stops. A grid either tells it the scroll (`scroll`, from its
/// scroll view) or, when it has a forecast of its own, whether it is fast (`setFast`). Main thread.
final class TileLoader {
    let focus = ScrollFocus()
    private(set) var isFast = false
    private var requests: [ObjectIdentifier: TileLoad] = [:]
    private var app: PhotosApp?
    private var idle: DispatchWorkItem?
    private var onStopped: (() -> Void)?
    private var lastOffset: CGFloat = 0
    private let start = ContinuousClock.now
    private var scrollView: AnyObject?
    private var observation: NSObjectProtocol?
    private var endObservation: NSObjectProtocol?
    #if os(iOS)
    private var kvo: NSKeyValueObservation?
    #endif

    /// A request for `hash`, `index` being the tile's own number. `ask` makes the core's request
    /// (and reads where the tile is now), `loaded` hears the picture's path.
    func load(app: PhotosApp, index: Int, hash: String, ask: @escaping (TileLoad) -> TileTicket?, loaded: @escaping (TileLoad, String, String) -> Void) -> TileLoad {
        self.app = app
        let load = TileLoad(index: index, hash: hash, loader: self, ask: ask, loaded: loaded)
        requests[ObjectIdentifier(load)] = load
        return load
    }

    /// A request for the thumbnail of the photo `key`, asked at once.
    func request(app: PhotosApp, key: String, high: Bool, loaded: @escaping @Sendable (String, String) -> Void) -> TileLoad {
        let focus = focus
        let load = load(app: app, index: 0, hash: key, ask: { app.requestBrowseThumbnailIn(key: key, high: high, focus: focus, sink: $0) }, loaded: { _, hash, path in loaded(hash, path) })
        resolve(load)
        return load
    }

    func resolve(_ load: TileLoad) {
        load.pause()
        load.waitingUntilVisible = false
        load.waitingForSettle = false
        load.ticket = load.ask(load)
    }

    fileprivate func drop(_ load: TileLoad) {
        requests[ObjectIdentifier(load)] = nil
    }

    fileprivate func deferred(_ load: TileLoad) {
        if isFast { load.waitingForSettle = true } else { resolve(load) }
    }

    func setFast(_ fast: Bool) {
        guard fast != isFast else { return }
        isFast = fast
        if fast {
            for load in requests.values.sorted(by: { $0.index < $1.index }) where load.ticket != nil { resolve(load) }
        } else {
            settled()
        }
    }

    func settled() {
        for load in requests.values.sorted(by: { $0.index < $1.index }) where load.waitingForSettle { resolve(load) }
    }

    /// The grid scrolled to `offset` in a viewport `viewport` high. `stopped` is called when the
    /// scroll stops.
    func scroll(offset: CGFloat, viewport: CGFloat, stopped: (() -> Void)? = nil) {
        if let stopped { onStopped = stopped }
        let delta = offset - lastOffset
        lastOffset = offset
        let elapsed = ContinuousClock.now - start
        let micros = Int64(elapsed.components.seconds) * 1_000_000 + Int64(elapsed.components.attoseconds / 1_000_000_000_000)
        _ = focus.scroll(pixels: Double(offset), viewport: Double(viewport), delta: Double(delta), nowMicros: micros)
        setFast(focus.isFast())
        idle?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.stopped() }
        idle = work
        DispatchQueue.main.asyncAfter(deadline: .now() + scrollStall, execute: work)
    }

    /// The scroll stopped: the finger or the scroll bar let go, a fling came to rest, or no update
    /// came for `scrollStall`.
    func stopped() {
        idle?.cancel()
        idle = nil
        _ = focus.ended()
        setFast(false)
        onStopped?()
    }

    /// Follows `collection`'s scrolling.
    func follow(_ collection: SelectableCollectionView) {
        #if os(macOS)
        guard let scroll = collection.enclosingScrollView else { return }
        let clip = scroll.contentView
        clip.postsBoundsChangedNotifications = true
        observation = NotificationCenter.default.addObserver(forName: NSView.boundsDidChangeNotification, object: clip, queue: .main) { [weak self, weak collection, weak clip] _ in
            guard let self, let collection, let clip else { return }
            MainActor.assumeIsolated { self.scroll(offset: clip.bounds.origin.y, viewport: collection.visibleRect.height) }
        }
        endObservation = NotificationCenter.default.addObserver(forName: NSScrollView.didEndLiveScrollNotification, object: scroll, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.stopped() }
        }
        #else
        kvo = collection.observe(\.contentOffset, options: [.new]) { [weak self] collection, _ in
            MainActor.assumeIsolated { self?.scroll(offset: collection.contentOffset.y, viewport: collection.bounds.height) }
        }
        #endif
    }

    deinit {
        if let observation { NotificationCenter.default.removeObserver(observation) }
        if let endObservation { NotificationCenter.default.removeObserver(endObservation) }
    }
}

/// Photos the grid shows instead of the timeline (an album's), with their own selection.
struct GridList {
    let photos: [PhotoInfo]
    let version: Int
    /// None where a photo can only be opened.
    var selection: Binding<Set<String>>? = nil
    let open: (Int) -> Void
    /// What can be done with some of the photos: a right click's menu and the Delete key (Mac).
    var actions: ((Set<String>) -> PhotoActions)? = nil
}
