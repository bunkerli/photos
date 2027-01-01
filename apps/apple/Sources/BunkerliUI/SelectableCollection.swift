import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

#if os(macOS)
/// The same selection gestures in every grid (`SelectableGrid`): a click opens an item, or toggles
/// it once something is selected; a Cmd-click selects; a right click opens the item's menu, or
/// selects it where there is none; Cmd-dragging sweeps more in; Cmd-A selects all; a click on empty space clears (Esc clears through `EscapeKey`).
public final class SelectableCollectionView: NSCollectionView {
    /// The collection's own width changed: the width its flow layout lays the items out in, which
    /// a legacy scroller appearing narrows without the scroll view's frame changing.
    public var onResize: (() -> Void)?
    public var onClick: ((Int) -> Void)?
    /// A second click on the item just clicked; true when it was handled, otherwise it is a click.
    public var onDoubleClick: ((Int) -> Bool)?
    private var lastClicked: Int?
    public var onSelect: ((Int) -> Void)?
    public var onEmpty: (() -> Void)?
    public var onSelectAll: (() -> Void)?
    public var onSweep: (Int) -> Void = { _ in }
    public var onUnsweep: (Int) -> Void = { _ in }
    public var isSelected: (Int) -> Bool = { _ in false }
    /// A key the screen handles itself (Delete, Return); true when it did.
    public var onKey: ((NSEvent) -> Bool)?
    /// A right click or Control-click on item `index`: opens its menu.
    public var onMenu: ((Int, NSEvent) -> Void)?
    /// A Shift-click: selects from the last item clicked or selected to `index`.
    public var onRange: ((Int) -> Void)?
    /// What dragging item `index` carries (the file list's move); none when it cannot be dragged.
    /// With it set, a click opens on release, so a drag never also opens.
    public var dragItem: ((Int) -> (writer: NSPasteboardWriting, label: String)?)?
    private var swept = Set<Int>()
    private var pressed: (index: Int, at: NSPoint)?

    public override var acceptsFirstResponder: Bool { true }

    public override func setFrameSize(_ newSize: NSSize) {
        let widthChanged = newSize.width != frame.width
        super.setFrameSize(newSize)
        if widthChanged { onResize?() }
    }

    /// A grid of several sections numbers its items across them.
    public var flatten: (IndexPath) -> Int = { $0.item }
    /// A click on no item, before it clears the selection: true when something else took it (a
    /// section's header).
    public var onBackground: ((CGPoint) -> Bool)?

    public override func mouseDown(with event: NSEvent) {
        if event.modifierFlags.contains(.control), onMenu != nil { return rightMouseDown(with: event) }
        window?.makeFirstResponder(self)
        let point = convert(event.locationInWindow, from: nil)
        guard let path = indexPathForItem(at: point) else {
            lastClicked = nil
            if onBackground?(point) != true { onEmpty?() }
            return
        }
        let index = flatten(path)
        defer { lastClicked = index }
        if event.clickCount == 2, lastClicked == index, onDoubleClick?(index) == true {
            pressed = nil
            return
        }
        if event.modifierFlags.contains(.shift), let onRange {
            swept = []
            onRange(index)
        } else if event.modifierFlags.contains(.command) {
            swept = [index]
            onSelect?(index)
        } else if dragItem != nil {
            swept = []
            pressed = (index, point)
        } else {
            swept = []
            onClick?(index)
        }
    }

    public override func mouseUp(with event: NSEvent) {
        if let pressed { onClick?(pressed.index) }
        pressed = nil
    }

    public override func mouseDragged(with event: NSEvent) {
        if let start = pressed, let dragItem {
            let point = convert(event.locationInWindow, from: nil)
            guard hypot(point.x - start.at.x, point.y - start.at.y) > 4 else { return }
            pressed = nil
            guard let carried = dragItem(start.index) else { return }
            let item = NSDraggingItem(pasteboardWriter: carried.writer)
            let chip = Self.chip(carried.label)
            item.setDraggingFrame(NSRect(x: point.x, y: point.y - chip.size.height, width: chip.size.width, height: chip.size.height), contents: chip)
            beginDraggingSession(with: [item], event: event, source: self)
            return
        }
        guard event.modifierFlags.contains(.command) else { return }
        let point = convert(event.locationInWindow, from: nil)
        if let path = indexPathForItem(at: point), swept.insert(flatten(path)).inserted { onSweep(flatten(path)) }
    }

    /// The pill that follows the pointer while rows are dragged (`_DragChip`).
    private static func chip(_ label: String) -> NSImage {
        let text = NSAttributedString(string: label, attributes: [.font: NSFont.systemFont(ofSize: 14.5), .foregroundColor: NSColor.labelColor])
        let size = NSSize(width: ceil(text.size().width) + 32, height: ceil(text.size().height) + 16)
        return NSImage(size: size, flipped: false) { rect in
            let path = NSBezierPath(roundedRect: rect.insetBy(dx: 0.75, dy: 0.75), xRadius: rect.height / 2, yRadius: rect.height / 2)
            Theme.raisedNS.setFill()
            path.fill()
            Theme.cipherNS.setStroke()
            path.lineWidth = 1
            path.stroke()
            text.draw(at: NSPoint(x: 16, y: 8))
            return true
        }
    }

    public override func rightMouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let point = convert(event.locationInWindow, from: nil)
        guard let path = indexPathForItem(at: point) else { return }
        if let onMenu { onMenu(flatten(path), event) } else { onSelect?(flatten(path)) }
    }

    public override func keyDown(with event: NSEvent) {
        if event.modifierFlags.contains(.command), event.charactersIgnoringModifiers == "a" {
            onSelectAll?()
        } else if onKey?(event) == true {
            return
        } else {
            super.keyDown(with: event)
        }
    }
}

public typealias GridCollectionItem = NSCollectionViewItem
public typealias GridIdentifier = NSUserInterfaceItemIdentifier
public typealias GridFlowLayout = NSCollectionViewFlowLayout

#else

/// The same selection gestures in every grid (`SelectableGrid` on a phone): a tap opens an item, or
/// toggles it once something is selected; a long press selects it and dragging on from there sweeps
/// the items between in (and out again when the finger comes back), scrolling when it nears the
/// top or bottom edge. `onTouchDown` hears a finger landing on an item before any of these decide;
/// it only reports, so the tap, the long press and scrolling go on as if it were not there.
public final class SelectableCollectionView: UICollectionView, UIGestureRecognizerDelegate {
    public var onClick: ((Int) -> Void)?
    public var onTouchDown: ((Int) -> Void)?
    public var onSelect: ((Int) -> Void)?
    public var onEmpty: (() -> Void)?
    public var onSelectAll: (() -> Void)?
    public var onSweep: (Int) -> Void = { _ in }
    public var onUnsweep: (Int) -> Void = { _ in }
    public var isSelected: (Int) -> Bool = { _ in false }
    public var flatten: (IndexPath) -> Int = { $0.item }
    public var onBackground: ((CGPoint) -> Bool)?
    /// The scroll indicator was grabbed (true) or let go (false).
    public var onDragIndicator: ((Bool) -> Void)?

    public var onResize: (() -> Void)?
    private var laidOutWidth: CGFloat = 0
    private var anchor: Int?
    private var swept = Set<Int>()
    private var finger: CGPoint?
    private var autoScroll: CADisplayLink?
    private var refresh: RefreshAction?
    private var refreshing: Task<Void, Never>?

    /// Pull to refresh runs `action`, the `refreshable` of the grid's SwiftUI environment, as a
    /// SwiftUI scroll view would; none takes the control away.
    public func follow(refresh action: RefreshAction?) {
        refresh = action
        guard action != nil else {
            refreshing?.cancel()
            refreshControl = nil
            return
        }
        guard refreshControl == nil else { return }
        let control = UIRefreshControl()
        control.addTarget(self, action: #selector(pulled(_:)), for: .valueChanged)
        refreshControl = control
    }

    @objc private func pulled(_ control: UIRefreshControl) {
        refreshing?.cancel()
        guard let refresh else { return control.endRefreshing() }
        refreshing = Task { @MainActor [weak control] in
            await refresh()
            control?.endRefreshing()
        }
    }

    public override func didMoveToWindow() {
        super.didMoveToWindow()
        if window == nil {
            refreshing?.cancel()
            refreshControl?.endRefreshing()
        }
    }

    public override init(frame: CGRect, collectionViewLayout layout: UICollectionViewLayout) {
        super.init(frame: frame, collectionViewLayout: layout)
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped(_:)))
        tap.cancelsTouchesInView = false
        addGestureRecognizer(tap)
        let press = UILongPressGestureRecognizer(target: self, action: #selector(pressed(_:)))
        press.minimumPressDuration = 0.35
        press.delegate = self
        addGestureRecognizer(press)
        touch.minimumPressDuration = 0
        touch.cancelsTouchesInView = false
        touch.delaysTouchesEnded = false
        touch.delegate = self
        addGestureRecognizer(touch)
    }

    private lazy var touch = UILongPressGestureRecognizer(target: self, action: #selector(touched(_:)))

    public override func addGestureRecognizer(_ recognizer: UIGestureRecognizer) {
        super.addGestureRecognizer(recognizer)
        // UIKit gives no public handle on the recognizer that drags the scroll indicator, and the
        // content pan runs alongside it, so its class is the only way to tell the two apart.
        if NSStringFromClass(type(of: recognizer)).contains("KnobLongPress") {
            recognizer.addTarget(self, action: #selector(indicatorDragged(_:)))
        }
    }

    @objc private func indicatorDragged(_ gesture: UIGestureRecognizer) {
        onDragIndicator?(gesture.state == .began || gesture.state == .changed)
    }

    @objc private func touched(_ gesture: UILongPressGestureRecognizer) {
        guard gesture.state == .began, let onTouchDown, let path = indexPathForItem(at: gesture.location(in: self)) else { return }
        onTouchDown(flatten(path))
    }

    public required init?(coder: NSCoder) { fatalError() }

    public override func layoutSubviews() {
        super.layoutSubviews()
        if viewportWidth != laidOutWidth {
            laidOutWidth = viewportWidth
            onResize?()
        }
    }

    @objc private func tapped(_ gesture: UITapGestureRecognizer) {
        let point = gesture.location(in: self)
        guard let path = indexPathForItem(at: point) else {
            _ = onBackground?(point)
            return
        }
        onClick?(flatten(path))
    }

    @objc private func pressed(_ gesture: UILongPressGestureRecognizer) {
        let point = gesture.location(in: self)
        switch gesture.state {
        case .began:
            guard let path = indexPathForItem(at: point) else { return }
            let index = flatten(path)
            anchor = index
            swept = []
            isScrollEnabled = false
            if !isSelected(index) {
                onSelect?(index)
                swept.insert(index)
            }
            UIImpactFeedbackGenerator(style: .medium).impactOccurred()
        case .changed:
            finger = gesture.location(in: superview)
            sweep(to: point)
            updateAutoScroll()
        default:
            isScrollEnabled = true
            anchor = nil
            swept = []
            finger = nil
            autoScroll?.invalidate()
            autoScroll = nil
        }
    }

    private func sweep(to point: CGPoint) {
        guard let anchor, let path = indexPathForItem(at: point) else { return }
        let index = flatten(path)
        let range = Set(min(anchor, index)...max(anchor, index))
        for i in range.subtracting(swept).sorted() where !isSelected(i) {
            onSweep(i)
            swept.insert(i)
        }
        for i in swept.subtracting(range) where i != anchor {
            onUnsweep(i)
            swept.remove(i)
        }
    }

    private func edgeDirection() -> CGFloat {
        guard let finger, let superview else { return 0 }
        let frame = convert(bounds, to: superview)
        let top = frame.minY + adjustedContentInset.top
        let bottom = frame.maxY - adjustedContentInset.bottom
        if finger.y < top + 72 { return -1 }
        if finger.y > bottom - 72 { return 1 }
        return 0
    }

    private func updateAutoScroll() {
        if edgeDirection() == 0 {
            autoScroll?.invalidate()
            autoScroll = nil
            return
        }
        guard autoScroll == nil else { return }
        let link = CADisplayLink(target: self, selector: #selector(step))
        link.add(to: .main, forMode: .common)
        autoScroll = link
    }

    @objc private func step() {
        let direction = edgeDirection()
        guard direction != 0, let finger, let superview else { return }
        let minY = -adjustedContentInset.top
        let maxY = max(minY, contentSize.height + adjustedContentInset.bottom - bounds.height)
        contentOffset.y = min(max(contentOffset.y + direction * 14, minY), maxY)
        sweep(to: superview.convert(finger, to: self))
    }

    public func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
        gestureRecognizer === touch || other === touch
    }
}

public typealias GridCollectionItem = UICollectionViewCell

public struct GridIdentifier {
    public let rawValue: String
    public init(_ rawValue: String) { self.rawValue = rawValue }
}
public typealias GridFlowLayout = UICollectionViewFlowLayout
#endif

#if os(macOS)
public typealias GridHost = NSScrollView

public extension SelectableCollectionView {
    var viewportWidth: CGFloat { bounds.width }
    var viewport: CGRect { visibleRect }
    var scale: CGFloat { window?.backingScaleFactor ?? 2 }
    func cellItem(at path: IndexPath) -> AnyObject? { item(at: path) }
    var visibleCellItems: [AnyObject] { visibleItems() }
    var visiblePaths: [IndexPath] { Array(indexPathsForVisibleItems()) }
    func headerFrame(section: Int) -> CGRect? {
        layoutAttributesForSupplementaryElement(ofKind: NSCollectionView.elementKindSectionHeader, at: IndexPath(item: 0, section: section))?.frame
    }
}
#else
public typealias GridHost = SelectableCollectionView

public extension SelectableCollectionView {
    /// Less the side safe-area insets (a side tab bar, the sensor housing in landscape), which the
    /// flow layout leaves out.
    var viewportWidth: CGFloat { bounds.width - adjustedContentInset.left - adjustedContentInset.right }
    var viewport: CGRect { bounds }
    var scale: CGFloat { traitCollection.displayScale > 0 ? traitCollection.displayScale : 3 }
    func cellItem(at path: IndexPath) -> AnyObject? { cellForItem(at: path) }
    var visibleCellItems: [AnyObject] { visibleCells }
    var visiblePaths: [IndexPath] { indexPathsForVisibleItems }
    func headerFrame(section: Int) -> CGRect? {
        layoutAttributesForSupplementaryElement(ofKind: UICollectionView.elementKindSectionHeader, at: IndexPath(item: 0, section: section))?.frame
    }
}
#endif

/// Makes a grid's selectable collection view and what hosts it: an `NSScrollView` with room
/// for the header on macOS, the collection itself (inset by the navigation and tab bars) on iOS.
/// `resized` is called when the grid's width changes.
@MainActor
public func makeGridHost(_ delegate: AnyObject, layout: GridFlowLayout, topInset: CGFloat = Theme.headerHeight, background: PlatformColor = .clear, resized: @escaping () -> Void, register: (SelectableCollectionView) -> Void) -> (host: GridHost, collection: SelectableCollectionView) {
    #if os(macOS)
    let collection = SelectableCollectionView()
    collection.collectionViewLayout = layout
    collection.dataSource = delegate as? NSCollectionViewDataSource
    collection.delegate = delegate as? NSCollectionViewDelegate
    collection.backgroundColors = [background]
    collection.isSelectable = false
    register(collection)
    let scroll = NSScrollView()
    scroll.documentView = collection
    scroll.hasVerticalScroller = true
    scroll.drawsBackground = false
    scroll.automaticallyAdjustsContentInsets = false
    scroll.contentInsets = NSEdgeInsets(top: topInset, left: 0, bottom: 0, right: 0)
    scroll.scrollerStyle = .overlay
    collection.onResize = resized
    return (scroll, collection)
    #else
    let collection = SelectableCollectionView(frame: .zero, collectionViewLayout: layout)
    collection.dataSource = delegate as? UICollectionViewDataSource
    collection.delegate = delegate as? UICollectionViewDelegate
    collection.backgroundColor = background
    collection.alwaysBounceVertical = true
    collection.contentInsetAdjustmentBehavior = .always
    collection.onResize = resized
    register(collection)
    return (collection, collection)
    #endif
}

public extension SelectableCollectionView {
    /// The data source now has `new` items instead of `old`, with the same items in the same
    /// places otherwise: adds or removes the difference at the end, without animation and without
    /// re-creating the tiles on screen (as `reloadData` does), so the caller re-configures those.
    /// On the phone, a collection that has not counted its items yet (a relaunch's cached
    /// timeline arriving before the first layout) already reads `new` from the data source, and a
    /// batch on top of that is invalid, so it reloads instead, and lays out at once so the caller
    /// finds the tiles on screen to configure.
    func resizeItems(from old: Int, to new: Int) {
        guard old != new else { return }
        let changed = (min(old, new)..<max(old, new)).map { IndexPath(item: $0, section: 0) }
        #if os(macOS)
        NSAnimationContext.beginGrouping()
        NSAnimationContext.current.duration = 0
        NSAnimationContext.current.allowsImplicitAnimation = false
        performBatchUpdates {
            if new > old { insertItems(at: Set(changed)) } else { deleteItems(at: Set(changed)) }
        }
        NSAnimationContext.endGrouping()
        #else
        guard numberOfItems(inSection: 0) == old else {
            reloadData()
            layoutIfNeeded()
            return
        }
        UIView.performWithoutAnimation {
            performBatchUpdates {
                if new > old { insertItems(at: changed) } else { deleteItems(at: changed) }
            }
        }
        #endif
    }

    func invalidateGrid() {
        #if os(macOS)
        collectionViewLayout?.invalidateLayout()
        #else
        collectionViewLayout.invalidateLayout()
        #endif
    }

    var flowLayout: GridFlowLayout? { collectionViewLayout as? GridFlowLayout }
}
