import BunkerliKit
import BunkerliDriveKit
import BunkerliUI
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// How the file list draws its items (`fileView`'s layout and density).
struct FileListStyle: Equatable {
    var icons = false
    var compact = false
    var thumbnails = true
    /// The reader's text size: the names and captions, and the rows holding them, follow it.
    var type: DynamicTypeSize = .large

    init(_ options: FileViewOptionsInfo) {
        icons = options.layout == "icons"
        compact = options.density == "compact"
        thumbnails = options.showThumbnails
    }

    /// The row's icon square (`BrowserListRow.tileSize`).
    var tile: CGFloat { compact ? 28 : 40 }
    var rowPadding: CGFloat { compact ? Theme.Space.xs + 2 : Theme.Space.md }
    var rowHeight: CGFloat { max(tile, textBlock) + rowPadding * 2 }
    /// The icon view's cell (`BrowserIconTile`).
    var iconWidth: CGFloat { compact ? 88 : 112 }
    var iconHeight: CGFloat { (compact ? 86 : 108) + nameLine - 18 }
    var iconSize: CGFloat { compact ? 52 : 72 }

    var nameFont: AppFont { icons ? .app(size: compact ? 11.5 : 12.5) : Theme.Text.row }
    var nameLine: CGFloat { nameFont.scaled(icons || compact ? 18 : 20, type) }
    var captionLine: CGFloat { Theme.Text.data.scaled(compact ? 16 : 17, type) }
    /// A row's text: the name, with the caption under it unless the rows are compact.
    var textBlock: CGFloat { compact ? nameLine : nameLine + 1 + captionLine }
}

/// One item drawn by the file list: the row the core gave and how it is selected.
struct FileCellState: Equatable {
    var row: FileRowInfo
    var selected: Bool
    var selecting: Bool
    var style: FileListStyle
}

private let folderNS: PlatformColor = {
    #if os(macOS)
    NSColor(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? NSColor(red: 0xE6 / 255, green: 0xBE / 255, blue: 0x5A / 255, alpha: 1) : NSColor(red: 0xBD / 255, green: 0x87 / 255, blue: 0x30 / 255, alpha: 1) }
    #else
    UIColor { $0.userInterfaceStyle == .dark ? UIColor(red: 0xE6 / 255, green: 0xBE / 255, blue: 0x5A / 255, alpha: 1) : UIColor(red: 0xBD / 255, green: 0x87 / 255, blue: 0x30 / 255, alpha: 1) }
    #endif
}()

private let inkDimNS: PlatformColor = {
    #if os(macOS)
    NSColor(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? NSColor(white: 0.66, alpha: 1) : NSColor(white: 0.42, alpha: 1) }
    #else
    UIColor { $0.userInterfaceStyle == .dark ? UIColor(white: 0.66, alpha: 1) : UIColor(white: 0.42, alpha: 1) }
    #endif
}()

private let inkFaintNS: PlatformColor = {
    #if os(macOS)
    NSColor(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? NSColor(white: 0.45, alpha: 1) : NSColor(white: 0.62, alpha: 1) }
    #else
    UIColor { $0.userInterfaceStyle == .dark ? UIColor(white: 0.45, alpha: 1) : UIColor(white: 0.62, alpha: 1) }
    #endif
}()

/// "Oct 3", "Oct 3, 2024" or "4:12 PM" for today (`formatShortDate`).
func shortDate(_ ms: Int64) -> String {
    let date = Date(timeIntervalSince1970: Double(ms) / 1000)
    let calendar = Calendar.current
    if calendar.isDateInToday(date) {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.dateFormat = "h:mm a"
        return f.string(from: date)
    }
    let f = DateFormatter()
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = calendar.component(.year, from: date) == calendar.component(.year, from: Date()) ? "MMM d" : "MMM d, yyyy"
    return f.string(from: date)
}

/// A list row (`BrowserListRow`) or an icon tile (`BrowserIconTile`), drawn in layers with two
/// labels: the icon square with the thumbnail or a symbol, the name, the caption (offline mark,
/// size, date), and the status glyph or selection mark.
final class FileCellView: LayerView {
    private let back = CALayer()
    private let tile = CALayer()
    private let glyph = CALayer()
    private let badge = CALayer()
    private let offlineMark = CALayer()
    private let divider = CALayer()
    private let name = TileLabel()
    private let caption = TileLabel()
    private(set) var state: FileCellState?
    private var picture: CGImage?
    /// The symbol's side when no picture is shown.
    private var glyphSide: CGFloat?
    private var hovering = false
    #if os(macOS)
    private var tracking: NSTrackingArea?
    #endif

    override init(frame: CGRect) {
        super.init(frame: frame)
        for layer in [back, tile, badge, offlineMark, divider] { root.addSublayer(layer) }
        tile.addSublayer(glyph)
        back.actions = ["backgroundColor": NSNull()]
        tile.masksToBounds = true
        tile.borderWidth = 1
        glyph.contentsGravity = .resizeAspect
        badge.contentsGravity = .resizeAspect
        offlineMark.contentsGravity = .resizeAspect
        for label in [name, caption] { addSubview(label) }
    }

    required init?(coder: NSCoder) { fatalError() }

    /// Draws `state`; the thumbnail stays while the row still shows the same picture.
    func show(_ next: FileCellState) {
        let samePicture = state?.row.thumbnail == next.row.thumbnail && state?.style.thumbnails == next.style.thumbnails
        if !samePicture { picture = nil }
        state = next
        let row = next.row
        name.stringValue = row.name
        name.font = next.style.nameFont.platformFont(next.style.type)
        caption.font = Theme.Text.data.platformFont(next.style.type)
        #if os(macOS)
        name.alignment = next.style.icons ? .center : .left
        #else
        name.textAlignment = next.style.icons ? .center : .left
        #endif
        caption.stringValue = captionText(row)
        caption.isHidden = next.style.icons || (!row.purged && row.isDir && row.parent.isEmpty && row.modified.map { $0 <= 0 } ?? true && row.offline == "none")
        describe(row.name)
        #if os(macOS)
        updateHover()
        #else
        accessibilityTraits = next.selected ? [.button, .selected] : .button
        #endif
        recolor()
        setNeedsRelayout()
        if !samePicture { loadPicture() }
    }

    private func captionText(_ row: FileRowInfo) -> String {
        var parts: [String] = row.parent.isEmpty ? [] : ["in \(row.parent.joined(separator: "/"))"]
        if row.purged { parts.append("Permanently deleted") } else if !row.isDir { parts.append(formatBytes(row.sizeBytes)) }
        if let ms = row.modified, ms > 0 { parts.append(shortDate(ms)) }
        return parts.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    private func loadPicture() {
        guard let state, state.style.thumbnails, !state.row.isDir, let path = state.row.thumbnail else { return }
        let side = state.style.icons ? state.style.iconSize : state.style.tile
        let pixels = Int(side * displayScale)
        FileListCoordinator.decoded.decode(hash: path, path: path, maxPixel: pixels) { [weak self] image in
            DispatchQueue.main.async {
                guard let self, self.state?.row.thumbnail == path, let image else { return }
                self.picture = image
                self.recolor()
            }
        }
    }

    override func applyColors() {
        guard let state else { return }
        let row = state.row
        back.backgroundColor = state.selected ? cg(Theme.cipherNS.withAlphaComponent(0.14)) : hovering ? cg(Theme.labelNS.withAlphaComponent(0.05)) : nil
        tile.backgroundColor = cg(Theme.raisedNS)
        tile.borderColor = cg(Theme.hairlineNS)
        divider.backgroundColor = cg(Theme.hairlineNS)
        name.textColor = row.purged ? Theme.secondaryLabelNS : Theme.labelNS
        caption.textColor = Theme.secondaryLabelNS
        let symbolSize: CGFloat = state.style.icons ? state.style.iconSize * 0.45 : (state.style.compact ? 16 : 19)
        if let picture {
            glyph.contents = picture
            glyph.contentsGravity = .resizeAspectFill
        } else {
            glyph.contents = tintedSymbol(row.isDir ? "folder" : "doc", pointSize: symbolSize, color: row.isDir ? folderNS : inkDimNS, in: self)
            glyph.contentsGravity = .resizeAspect
        }
        glyphSide = picture == nil ? symbolSize : nil
        setNeedsRelayout()
        let offline = row.offline != "none" && row.hash != nil && row.pendingStatus == nil
        offlineMark.contents = offline && !state.style.icons ? tintedSymbol("arrow.down.circle", pointSize: 10, color: row.offline == "ready" ? Theme.cipherNS : inkFaintNS, in: self) : nil

        badge.contents = badgeImage(state, offline: offline)

    }

    private func badgeImage(_ state: FileCellState, offline: Bool) -> CGImage? {
        let row = state.row
        if state.selecting {
            return state.selected
                ? tintedSymbol("checkmark.circle.fill", pointSize: 18, color: Theme.cipherNS, in: self)
                : tintedSymbol("circle", pointSize: 18, color: Theme.hairlineStrongNS, in: self)
        }
        switch row.pendingStatus {
        case "pending", "syncing": return tintedSymbol("clock", pointSize: state.style.icons ? 12 : 13, color: inkFaintNS, in: self)
        case "failed", "conflicted": return tintedSymbol("exclamationmark.circle", pointSize: state.style.icons ? 12 : 14, color: Theme.alertNS, in: self)
        default: break
        }
        if state.style.icons, offline {
            return tintedSymbol("arrow.down.circle", pointSize: 11, color: row.offline == "ready" ? Theme.cipherNS : inkFaintNS, in: self)
        }
        return nil
    }

    override func layoutLayers() {
        guard let state else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        let size = bounds.size
        let style = state.style
        back.frame = CGRect(origin: .zero, size: size)
        if style.icons {
            back.cornerRadius = Theme.Radius.m
            let side = style.iconSize
            let pad = Theme.Space.xs + 2
            tile.frame = CGRect(x: (size.width - side) / 2, y: pad, width: side, height: side)
            tile.cornerRadius = style.compact ? Theme.Radius.s - 3 : Theme.Radius.s
            glyph.frame = glyphFrame(in: tile.bounds)
            badge.frame = CGRect(x: tile.frame.maxX - 12, y: tile.frame.maxY - 12, width: 16, height: 16)
            name.frame = CGRect(x: pad, y: tile.frame.maxY + Theme.Space.xs + 2, width: size.width - pad * 2, height: style.nameLine)
            divider.frame = .zero
            offlineMark.frame = .zero
            return
        }
        back.cornerRadius = 0
        let t = style.tile
        let left = Theme.Space.lg
        tile.frame = CGRect(x: left, y: (size.height - t) / 2, width: t, height: t)
        tile.cornerRadius = style.compact ? Theme.Radius.s : Theme.Radius.m
        glyph.frame = glyphFrame(in: tile.bounds)
        let trailing = state.selecting || state.row.pendingStatus != nil ? style.rowHeight : Theme.Space.lg
        let mark: CGFloat = state.selecting ? 22 : 15
        badge.frame = CGRect(x: size.width - (style.rowHeight + mark) / 2, y: (style.rowHeight - mark) / 2, width: mark, height: mark)
        let textX = tile.frame.maxX + Theme.Space.md
        let textWidth = max(size.width - textX - trailing, 0)
        let markWidth: CGFloat = offlineMark.contents == nil ? 0 : 16
        if style.compact {
            let captionWidth = caption.isHidden ? 0 : min(caption.intrinsicContentSize.width + markWidth, textWidth * 0.45)
            name.frame = CGRect(x: textX, y: (size.height - style.nameLine) / 2, width: max(textWidth - captionWidth - Theme.Space.sm, 0), height: style.nameLine)
            let captionX = textX + textWidth - captionWidth
            offlineMark.frame = CGRect(x: captionX, y: (size.height - 12) / 2, width: markWidth == 0 ? 0 : 12, height: 12)
            caption.frame = CGRect(x: captionX + markWidth, y: (size.height - style.captionLine) / 2, width: max(captionWidth - markWidth, 0), height: style.captionLine)
        } else {
            let top = (size.height - (caption.isHidden ? style.nameLine - 2 : style.textBlock)) / 2
            name.frame = CGRect(x: textX, y: top, width: textWidth, height: style.nameLine)
            offlineMark.frame = CGRect(x: textX, y: top + style.nameLine + 4 + (style.captionLine - 17) / 2, width: markWidth == 0 ? 0 : 12, height: 12)
            caption.frame = CGRect(x: textX + markWidth, y: top + style.nameLine + 1, width: max(textWidth - markWidth, 0), height: style.captionLine)
        }
        let indent = left + t + Theme.Space.md
        divider.frame = CGRect(x: indent, y: size.height - 0.5, width: size.width - indent, height: 0.5)
    }

    private func glyphFrame(in bounds: CGRect) -> CGRect {
        guard let side = glyphSide else { return bounds }
        return CGRect(x: (bounds.width - side) / 2, y: (bounds.height - side) / 2, width: side, height: side)
    }

    #if os(macOS)
    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(rect: bounds, options: [.mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect], owner: self)
        addTrackingArea(area)
        tracking = area
    }

    override func mouseEntered(with event: NSEvent) { updateHover() }
    override func mouseExited(with event: NSEvent) { updateHover() }

    /// Whether the pointer is over the row now: tracking areas say nothing when the list scrolls
    /// under a still pointer, or when a row is reused for another item.
    func updateHover() {
        let over = window.map { $0.isKeyWindow && bounds.contains(convert($0.mouseLocationOutsideOfEventStream, from: nil)) } ?? false
        guard over != hovering else { return }
        hovering = over
        recolor()
        if over, state?.row.isDir == true { NSCursor.pointingHand.set() } else if !over { NSCursor.arrow.set() }
    }

    /// The row takes its own clicks (not its labels'), which go up to the collection view.
    override func hitTest(_ point: NSPoint) -> NSView? { frame.contains(point) ? self : nil }

    #endif
}

#if os(macOS)
final class FileItem: NSCollectionViewItem {
    var cell: FileCellView { view as! FileCellView }
    var index = -1
    override func loadView() { view = FileCellView(frame: .zero) }

    /// Shows the folder it can be dropped on.
    var dropTarget = false {
        didSet {
            cell.layer?.borderWidth = dropTarget ? 1.5 : 0
            cell.layer?.borderColor = Theme.cipherNS.cgColor
            cell.layer?.cornerRadius = Theme.Radius.s
        }
    }
}
#else
final class FileItem: UICollectionViewCell {
    let cell = FileCellView(frame: .zero)
    var index = -1

    override init(frame: CGRect) {
        super.init(frame: frame)
        cell.frame = contentView.bounds
        cell.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        contentView.addSubview(cell)
    }

    required init?(coder: NSCoder) { fatalError() }
}
#endif

/// What the file list reports up: opening an item, selecting, a key, a drag onto a folder or a
/// drop from outside the app.
struct FileListActions {
    var open: (FileRowInfo) -> Void = { _ in }
    /// A finger has landed on this row (phone): a likely open is coming.
    var touched: (FileRowInfo) -> Void = { _ in }
    var toggle: (String) -> Void = { _ in }
    /// Selects these names too (a Shift-click's range).
    var add: ([String]) -> Void = { _ in }
    var sweep: (String, Bool) -> Void = { _, _ in }
    var selectAll: () -> Void = {}
    var clear: () -> Void = {}
    /// Makes `name` the whole selection (a drag of a row outside it).
    var only: (String) -> Void = { _ in }
    var key: (FileListKey) -> Bool = { _ in false }
    /// What a right click on this row offers, for the selection when the row is in it, and what runs
    /// a choice (macOS).
    var menu: (FileRowInfo) async -> (actions: [SheetAction], run: (String) -> Void) = { _ in ([], { _ in }) }
    /// Rows dragged onto the folder called `into` (macOS).
    var moveInto: ([String], String) -> Void = { _, _ in }
    /// Files or folders from outside the app dropped on the list (macOS).
    var dropped: ([URL]) -> Void = { _ in }
    var scrolled: (CGFloat) -> Void = { _ in }
}

enum FileListKey { case delete, open }

/// The folder's items: an AppKit or UIKit collection that reads the rows it shows, a window at
/// a time, from the core's folder view, and tells it which rows are in view.
@MainActor
struct FileList {
    let handle: FolderHandle
    /// Bumped whenever the folder changes.
    let version: Int
    let count: Int
    let style: FileListStyle
    let selected: Set<String>
    let actions: FileListActions
    var topInset: CGFloat = Theme.headerHeight
    var initialOffset: CGFloat = 0
    @Environment(\.dynamicTypeSize) private var typeSize

    func makeCoordinator() -> FileListCoordinator { FileListCoordinator() }

    fileprivate func update(_ c: FileListCoordinator) {
        c.actions = actions
        var style = style
        style.type = typeSize
        c.update(handle: handle, version: version, count: count, style: style, selected: selected)
    }
}

#if os(macOS)
extension FileList: NSViewRepresentable {
    func makeNSView(context: Context) -> NSScrollView {
        let c = context.coordinator
        let layout = GridFlowLayout()
        let (host, collection) = makeGridHost(c, layout: layout, topInset: topInset, background: .clear, resized: { [weak c] in c?.relayout() }) { collection in
            collection.register(FileItem.self, forItemWithIdentifier: FileListCoordinator.identifier)
            collection.registerForDraggedTypes([FileListCoordinator.itemsType, .fileURL])
            collection.setDraggingSourceOperationMask(.move, forLocal: true)
        }
        host.contentView.postsBoundsChangedNotifications = true
        c.attach(collection, scroll: host)
        update(c)
        if initialOffset > 0 { DispatchQueue.main.async { c.scroll(to: initialOffset) } }
        return host
    }

    func updateNSView(_ view: NSScrollView, context: Context) { update(context.coordinator) }
}
#else
extension FileList: UIViewRepresentable {
    func makeUIView(context: Context) -> SelectableCollectionView {
        let c = context.coordinator
        let layout = GridFlowLayout()
        let (_, collection) = makeGridHost(c, layout: layout, background: .clear, resized: { [weak c] in c?.relayout() }) { collection in
            collection.register(FileItem.self, forCellWithReuseIdentifier: FileListCoordinator.identifier.rawValue)
        }
        c.attach(collection)
        update(c)
        if initialOffset > 0 { DispatchQueue.main.async { c.scroll(to: initialOffset) } }
        return collection
    }

    func updateUIView(_ view: SelectableCollectionView, context: Context) { update(context.coordinator) }
}
#endif

#if os(macOS)
typealias FileListSource = NSCollectionViewDataSource & NSCollectionViewDelegateFlowLayout
#else
typealias FileListSource = UICollectionViewDataSource & UICollectionViewDelegateFlowLayout
#endif

@MainActor
final class FileListCoordinator: NSObject, FileListSource {
    static let identifier = GridIdentifier("file")
    nonisolated static let decoded = DecodedThumbnails()
    #if os(macOS)
    static let itemsType = NSPasteboard.PasteboardType("com.bunkerli.drive.items")
    #endif
    private static let page = 64

    var actions = FileListActions()
    private weak var collection: SelectableCollectionView?
    private var handle: FolderHandle?
    private var version = -1
    private var count = 0
    private var style = FileListStyle(FileViewOptionsInfo(sort: "name", ascending: true, layout: "list", density: "comfortable", showThumbnails: true))
    private var selected: Set<String> = []
    /// The rows read last, by position: dropped whenever the folder changes.
    private var rows: [Int: FileRowInfo] = [:]
    private var visible: (Int, Int) = (-1, -1)
    /// Where a Shift-click's range starts: the last item clicked or selected.
    private var anchor: Int?
    #if os(macOS)
    private weak var scrollView: NSScrollView?
    private var boundsObserver: Any?
    private weak var dropItem: FileItem?
    #endif

    #if os(macOS)
    func attach(_ collection: SelectableCollectionView, scroll: NSScrollView) {
        self.collection = collection
        scrollView = scroll
        boundsObserver = NotificationCenter.default.addObserver(forName: NSView.boundsDidChangeNotification, object: scroll.contentView, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.didScroll() }
        }
        wire(collection)
    }
    #else
    func attach(_ collection: SelectableCollectionView) {
        self.collection = collection
        wire(collection)
    }
    #endif

    private func wire(_ collection: SelectableCollectionView) {
        collection.onClick = { [weak self] i in
            guard let self, let row = self.row(i) else { return }
            self.anchor = i
            if !self.selected.isEmpty {
                self.actions.toggle(row.key)
            } else if row.isDir || isPhone {
                self.actions.open(row)
            }
        }
        #if os(macOS)
        collection.onDoubleClick = { [weak self] i in
            guard let self, self.selected.isEmpty, let row = self.row(i), !row.isDir else { return false }
            self.actions.open(row)
            return true
        }
        #endif
        collection.onSelect = { [weak self] i in
            guard let self, let row = self.row(i) else { return }
            self.anchor = i
            self.actions.toggle(row.key)
        }
        #if os(macOS)
        collection.onRange = { [weak self] i in
            guard let self, let handle = self.handle else { return }
            let from = min(self.anchor ?? i, self.count - 1)
            let (start, end) = (min(from, i), max(from, i))
            self.anchor = i
            self.actions.add(handle.names(start: UInt64(start), len: UInt64(end - start + 1)))
        }
        #endif
        collection.onSweep = { [weak self] i in if let row = self?.row(i) { self?.actions.sweep(row.key, true) } }
        collection.onUnsweep = { [weak self] i in if let row = self?.row(i) { self?.actions.sweep(row.key, false) } }
        collection.isSelected = { [weak self] i in self.map { s in s.row(i).map { s.selected.contains($0.key) } ?? false } ?? false }
        collection.onSelectAll = { [weak self] in self?.actions.selectAll() }
        collection.onEmpty = { [weak self] in self?.actions.clear() }
        #if os(macOS)
        collection.dragItem = { [weak self] i in self?.dragged(i) }
        collection.onMenu = { [weak self] i, event in self?.openMenu(i, event) }
        collection.onKey = { [weak self] event in
            guard let self else { return false }
            switch event.keyCode {
            case 51, 117: return self.actions.key(.delete)
            case 36, 76: return self.actions.key(.open)
            default: return false
            }
        }
        #else
        collection.onTouchDown = { [weak self] i in
            guard let self, self.selected.isEmpty, let row = self.row(i) else { return }
            self.actions.touched(row)
        }
        collection.onBackground = { [weak self] _ in self?.actions.clear(); return true }
        #endif
    }

    #if os(macOS)
    /// Opens the row's menu, with the row marked while it is open.
    private func openMenu(_ index: Int, _ event: NSEvent) {
        guard let row = row(index), let collection else { return }
        Task {
            let menu = await actions.menu(row)
            if var state = cellState(index), let item = collection.item(at: IndexPath(item: index, section: 0)) as? FileItem {
                state.selected = true
                item.cell.show(state)
            }
            ContextMenu.show(menu.actions, at: event, in: collection, choose: menu.run, closed: { [weak self] in self?.refreshVisible() })
        }
    }
    #endif

    func update(handle: FolderHandle, version: Int, count: Int, style: FileListStyle, selected: Set<String>) {
        let newHandle = self.handle !== handle
        let changed = newHandle || version != self.version || count != self.count
        let restyled = style != self.style
        let reselected = selected != self.selected
        self.handle = handle
        self.version = version
        self.selected = selected
        self.style = style
        guard let collection else { return }
        if changed { rows = [:] }
        if newHandle { anchor = nil }
        if newHandle || count != self.count || restyled {
            self.count = count
            relayout()
            collection.reloadData()
            reportVisible(force: true)
        } else if changed || reselected {
            refreshVisible()
        }
    }

    /// The row at `index`, read with the window around it when it is not read yet.
    func row(_ index: Int) -> FileRowInfo? {
        guard index >= 0, index < count else { return nil }
        if let row = rows[index] { return row }
        guard let handle else { return nil }
        let start = max(0, index - Self.page / 2)
        let window = handle.window(start: UInt64(start), len: UInt64(Self.page))
        if rows.count > 2000 { rows = [:] }
        for (i, row) in window.enumerated() { rows[start + i] = row }
        return rows[index]
    }

    private func cellState(_ index: Int) -> FileCellState? {
        guard let row = row(index) else { return nil }
        return FileCellState(row: row, selected: selected.contains(row.key), selecting: !selected.isEmpty, style: style)
    }

    /// Redraws what is on screen in place, without reloading (no blank frame).
    private func refreshVisible() {
        guard let collection else { return }
        #if os(macOS)
        for case let item as FileItem in collection.visibleItems() {
            guard let path = collection.indexPath(for: item), let state = cellState(path.item) else { continue }
            if item.cell.state != state { item.cell.show(state) }
        }
        #else
        for case let item as FileItem in collection.visibleCells {
            guard let path = collection.indexPath(for: item), let state = cellState(path.item) else { continue }
            if item.cell.state != state { item.cell.show(state) }
        }
        #endif
    }

    func relayout() {
        guard let collection, let layout = collection.flowLayout else { return }
        let width = collection.viewportWidth
        guard width > 0 else { return }
        if style.icons {
            let gap = Theme.Space.xs
            let inner = width - Theme.Space.md * 2
            let columns = max(1, Int(ceil((inner + gap) / (style.iconWidth + gap))))
            let side = floor((inner - gap * CGFloat(columns - 1)) / CGFloat(columns))
            layout.itemSize = CGSize(width: side, height: style.iconHeight)
            layout.minimumInteritemSpacing = gap
            layout.minimumLineSpacing = gap
            layout.sectionInset = PlatformEdgeInsets(top: 0, left: Theme.Space.md, bottom: isPhone ? Theme.Space.lg : Theme.Space.sm, right: Theme.Space.md)
        } else {
            layout.itemSize = CGSize(width: width, height: style.rowHeight)
            layout.minimumInteritemSpacing = 0
            layout.minimumLineSpacing = 0
            layout.sectionInset = PlatformEdgeInsets(top: 0, left: 0, bottom: isPhone ? Theme.Space.lg : Theme.Space.sm, right: 0)
        }
        collection.invalidateGrid()
    }

    func scroll(to offset: CGFloat) {
        #if os(macOS)
        guard let scrollView else { return }
        scrollView.contentView.scroll(to: NSPoint(x: 0, y: offset - scrollView.contentInsets.top))
        scrollView.reflectScrolledClipView(scrollView.contentView)
        #else
        collection?.contentOffset.y = offset - (collection?.adjustedContentInset.top ?? 0)
        #endif
    }

    private func didScroll() {
        reportVisible(force: false)
        #if os(macOS)
        for case let item as FileItem in collection?.visibleItems() ?? [] { item.cell.updateHover() }
        if let scrollView { actions.scrolled(scrollView.contentView.bounds.minY + scrollView.contentInsets.top) }
        #else
        if let collection { actions.scrolled(collection.contentOffset.y + collection.adjustedContentInset.top) }
        #endif
    }

    /// Tells the core which rows are in view, for their sizes and thumbnails.
    private func reportVisible(force: Bool) {
        guard let collection, let handle else { return }
        let paths = collection.visiblePaths.map(\.item)
        guard let first = paths.min(), let last = paths.max() else { return }
        if !force, visible == (first, last) { return }
        visible = (first, last)
        handle.setVisible(start: UInt64(first), end: UInt64(last + 1))
    }

    #if os(macOS)
    func collectionView(_ collectionView: NSCollectionView, numberOfItemsInSection section: Int) -> Int { count }

    func collectionView(_ collectionView: NSCollectionView, itemForRepresentedObjectAt indexPath: IndexPath) -> NSCollectionViewItem {
        let item = collectionView.makeItem(withIdentifier: Self.identifier, for: indexPath) as! FileItem
        item.index = indexPath.item
        if let state = cellState(indexPath.item) { item.cell.show(state) }
        return item
    }

    func collectionView(_ collectionView: NSCollectionView, willDisplay item: NSCollectionViewItem, forRepresentedObjectAt indexPath: IndexPath) {
        reportVisible(force: false)
    }

    /// What dragging a row carries: the whole selection when the row is in it, else the row,
    /// which then becomes the selection (`_withDragToMove`). Only rows on the server move.
    private func dragged(_ index: Int) -> (writer: NSPasteboardWriting, label: String)? {
        guard let row = row(index), row.hash != nil, row.pendingStatus == nil else { return nil }
        let names = selected.contains(row.key) ? Array(selected) : [row.key]
        if !selected.contains(row.key) { actions.only(row.key) }
        let item = NSPasteboardItem()
        item.setString(names.joined(separator: "\n"), forType: Self.itemsType)
        return (item, names.count == 1 ? "Move 1 item" : "Move \(names.count) items")
    }

    func collectionView(_ collectionView: NSCollectionView, validateDrop info: NSDraggingInfo, proposedIndexPath: AutoreleasingUnsafeMutablePointer<NSIndexPath>, dropOperation: UnsafeMutablePointer<NSCollectionView.DropOperation>) -> NSDragOperation {
        setDropItem(nil)
        if info.draggingPasteboard.types?.contains(Self.itemsType) == true {
            let names = Set((info.draggingPasteboard.string(forType: Self.itemsType) ?? "").split(separator: "\n").map(String.init))
            guard dropOperation.pointee == .on, let target = row(proposedIndexPath.pointee.item), target.isDir, target.pendingStatus == nil, !names.contains(target.key) else { return [] }
            setDropItem(collectionView.item(at: proposedIndexPath.pointee as IndexPath) as? FileItem)
            return .move
        }
        if info.draggingPasteboard.canReadObject(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) {
            return .copy
        }
        return []
    }

    func collectionView(_ collectionView: NSCollectionView, acceptDrop info: NSDraggingInfo, indexPath: IndexPath, dropOperation: NSCollectionView.DropOperation) -> Bool {
        setDropItem(nil)
        if let text = info.draggingPasteboard.string(forType: Self.itemsType) {
            guard let target = row(indexPath.item), target.isDir else { return false }
            actions.moveInto(text.split(separator: "\n").map(String.init), target.key)
            return true
        }
        let urls = info.draggingPasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        guard !urls.isEmpty else { return false }
        actions.dropped(urls)
        return true
    }

    func collectionView(_ collectionView: NSCollectionView, draggingSession session: NSDraggingSession, endedAt screenPoint: NSPoint, dragOperation operation: NSDragOperation) {
        setDropItem(nil)
    }

    private func setDropItem(_ item: FileItem?) {
        if dropItem !== item { dropItem?.dropTarget = false }
        dropItem = item
        item?.dropTarget = true
    }
    #else
    func collectionView(_ collectionView: UICollectionView, numberOfItemsInSection section: Int) -> Int { count }

    func collectionView(_ collectionView: UICollectionView, cellForItemAt indexPath: IndexPath) -> UICollectionViewCell {
        let item = collectionView.dequeueReusableCell(withReuseIdentifier: Self.identifier.rawValue, for: indexPath) as! FileItem
        item.index = indexPath.item
        if let state = cellState(indexPath.item) { item.cell.show(state) }
        return item
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) { didScroll() }
    #endif
}
