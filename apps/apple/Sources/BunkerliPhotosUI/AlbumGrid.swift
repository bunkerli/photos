import BunkerliUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif
import BunkerliKit
import SwiftUI

private let tileExtent: CGFloat = 170
private let columnGap: CGFloat = 12
private let rowGap: CGFloat = 16
private let edge: CGFloat = 16
private let rowArt: CGFloat = 52

/// A tile's name and count at a text size: their fonts and line heights, and the room they take.
struct AlbumText: Equatable {
    var type: DynamicTypeSize = .large
    var nameFont: PlatformFont { Theme.Text.row.platformFont(type) }
    var countFont: PlatformFont { Theme.Text.data.platformFont(type) }
    var nameLine: CGFloat { Theme.Text.row.scaled(18, type) }
    var countLine: CGFloat { Theme.Text.data.scaled(16, type) }
    /// Under a tile's mosaic.
    var label: CGFloat { 8 + nameLine + countLine }
    /// A row of the list layout.
    var row: CGFloat { max(rowArt, nameLine + countLine) + 12 * 2 }
}

/// An album tile: up to four covers in a rounded square (`_Mosaic`), the name and count under it;
/// or, in the list layout, a row with the first cover, the name and count, and a chevron.
final class AlbumTileView: LayerView {
    var listMode = false { didSet { if listMode != oldValue { chevron.isHidden = !listMode || selecting; setNeedsRelayout() } } }
    var isLast = false { didSet { divider.isHidden = !listMode || isLast } }
    private let chevron = CALayer()
    private let divider = CALayer()
    private var selecting = false
    let mosaic = CALayer()
    private let dots = CALayer()
    private let empty = CALayer()
    private(set) var covers: [PhotoTileLayer] = (0..<4).map { _ in PhotoTileLayer() }
    private var coverFrames: [CGRect] = Array(repeating: .zero, count: 4)
    private var coverTurns = [0, 0, 0, 0]
    private let selectMark = CALayer()
    let name = TileLabel()
    let count = TileLabel()
    var shown = 0
    var text = AlbumText() {
        didSet {
            guard text != oldValue else { return }
            name.font = text.nameFont
            count.font = text.countFont
            setNeedsRelayout()
        }
    }
    private static let selectOn = circle("checkmark", tint: Theme.backgroundNS, fill: Theme.cipherNS)
    private static let selectOff = circle("", tint: .clear, fill: Theme.scrimNS, stroke: Theme.onScrimNS)

    override init(frame: CGRect) {
        super.init(frame: frame)
        mosaic.cornerRadius = Theme.Radius.m
        mosaic.masksToBounds = true
        root.addSublayer(mosaic)
        mosaic.addSublayer(dots)
        empty.contentsGravity = .center
        mosaic.addSublayer(empty)
        for c in covers { mosaic.addSublayer(c) }
        selectMark.isHidden = true
        root.addSublayer(selectMark)
        chevron.isHidden = true
        chevron.contentsGravity = .center
        root.addSublayer(chevron)
        divider.isHidden = true
        root.addSublayer(divider)
        name.font = text.nameFont
        count.font = text.countFont
        count.textColor = Theme.tertiaryLabelNS
        addSubview(name)
        addSubview(count)
        recolor()
    }

    required init?(coder: NSCoder) { fatalError() }

    override func applyColors() {
        mosaic.backgroundColor = cg(Theme.sunkenNS)
        divider.backgroundColor = cg(Theme.hairlineNS)
        chevron.contents = tintedSymbol("chevron.right", pointSize: 13, color: Theme.tertiaryLabelNS, in: self)
        dots.backgroundColor = cg(dotsPattern())
        empty.contents = tintedSymbol("rectangle.stack", pointSize: 28, weight: .light, color: Theme.tertiaryLabelNS, in: self)
    }

    override func layoutLayers() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        empty.contentsScale = symbolScale
        chevron.contentsScale = symbolScale
        if listMode {
            let pad = Theme.Space.lg
            mosaic.frame = CGRect(x: pad, y: (bounds.height - rowArt) / 2, width: rowArt, height: rowArt)
            dots.frame = mosaic.bounds
            empty.frame = mosaic.bounds
            placeCovers(rowArt)
            selectMark.frame = CGRect(x: bounds.width - pad - 22, y: (bounds.height - 22) / 2, width: 22, height: 22)
            chevron.frame = CGRect(x: bounds.width - pad - 18, y: (bounds.height - 18) / 2, width: 18, height: 18)
            divider.frame = CGRect(x: 0, y: bounds.height - 1, width: bounds.width, height: 1)
            CATransaction.commit()
            let x = pad + rowArt + Theme.Space.md
            let textWidth = bounds.width - x - pad - 22 - Theme.Space.md
            let top = (bounds.height - text.nameLine - text.countLine) / 2
            name.frame = CGRect(x: x, y: top, width: textWidth, height: text.nameLine)
            count.frame = CGRect(x: x, y: top + text.nameLine, width: textWidth, height: text.countLine)
            return
        }
        let side = bounds.width
        mosaic.frame = CGRect(x: 0, y: 0, width: side, height: side)
        dots.frame = mosaic.bounds
        empty.frame = mosaic.bounds
        placeCovers(side)
        selectMark.frame = CGRect(x: side - 8 - 22, y: 8, width: 22, height: 22)
        CATransaction.commit()
        name.frame = CGRect(x: 0, y: side + 8, width: side, height: text.nameLine)
        count.frame = CGRect(x: 0, y: side + 8 + text.nameLine, width: side, height: text.countLine)
    }

    /// One whole, two side by side, one tall beside two, or a two-by-two.
    private func placeCovers(_ side: CGFloat) {
        let gap: CGFloat = 2
        let half = (side - gap) / 2
        let frames: [CGRect]
        switch shown {
        case 1: frames = [CGRect(x: 0, y: 0, width: side, height: side)]
        case 2: frames = [CGRect(x: 0, y: 0, width: half, height: side), CGRect(x: half + gap, y: 0, width: half, height: side)]
        case 3: frames = [CGRect(x: 0, y: 0, width: half, height: side), CGRect(x: half + gap, y: 0, width: half, height: half), CGRect(x: half + gap, y: half + gap, width: half, height: half)]
        case 4...: frames = [CGRect(x: 0, y: 0, width: half, height: half), CGRect(x: half + gap, y: 0, width: half, height: half), CGRect(x: 0, y: half + gap, width: half, height: half), CGRect(x: half + gap, y: half + gap, width: half, height: half)]
        default: frames = []
        }
        for (i, c) in covers.enumerated() {
            c.isHidden = i >= frames.count
            if i < frames.count {
                coverFrames[i] = frames[i]
                c.place(in: frames[i], turns: coverTurns[i])
            }
        }
    }

    /// `loading`: the preview hasn't been read yet (dots); an album read with no covers shows the icon.
    func setCovers(_ n: Int, loading: Bool) {
        let n = min(n, 4)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        dots.isHidden = !loading
        empty.isHidden = loading || n > 0
        CATransaction.commit()
        guard n != shown else { return }
        shown = n
        for c in covers.dropFirst(n) { c.clear() }
        setNeedsRelayout()
    }

    /// Turns cover `i`; its picture is drawn by the cover itself (`PhotoTileLayer`).
    func turnCover(_ i: Int, _ turns: Int) {
        guard coverTurns[i] != turns & 3 else { return }
        coverTurns[i] = turns & 3
        covers[i].place(in: coverFrames[i], turns: coverTurns[i])
    }

    func select(selecting: Bool, selected: Bool) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        self.selecting = selecting
        chevron.isHidden = !listMode || selecting
        selectMark.isHidden = !selecting
        selectMark.contents = selected ? Self.selectOn : Self.selectOff
        CATransaction.commit()
    }
}

#if os(macOS)
final class AlbumTileItem: NSCollectionViewItem {
    var tileView: AlbumTileView { view as! AlbumTileView }
    override func loadView() { view = AlbumTileView() }
    var album = ""
    var tickets: [TileLoad] = []
    var wanted: [String?] = []

    func cancel() {
        tickets.forEach { $0.cancel() }
        tickets = []
    }

    override func prepareForReuse() {
        super.prepareForReuse()
        cancel()
        album = ""
        wanted = []
    }
}
#else
final class AlbumTileItem: UICollectionViewCell {
    let tileView = AlbumTileView()
    var album = ""
    var tickets: [TileLoad] = []
    var wanted: [String?] = []

    override init(frame: CGRect) {
        super.init(frame: frame)
        tileView.frame = contentView.bounds
        tileView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        contentView.addSubview(tileView)
    }

    required init?(coder: NSCoder) { fatalError() }

    func cancel() {
        tickets.forEach { $0.cancel() }
        tickets = []
    }

    override func prepareForReuse() {
        super.prepareForReuse()
        cancel()
        album = ""
        wanted = []
    }
}
#endif

/// The album tiles (`albums_view.dart`): about 170 pt columns with 12 pt gaps, rows 16 pt apart.
/// A collection view, like the photo grid, so scrolling stays smooth with many albums.
@MainActor
struct AlbumGrid {
    let model: PhotosModel
    let entries: [AlbumEntry]
    var list = false
    let selected: Set<String>
    let tap: (String) -> Void
    let toggle: (String) -> Void
    let insert: (String) -> Void
    var remove: (String) -> Void = { _ in }
    let clear: () -> Void
    let selectAll: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    func makeCoordinator() -> AlbumGridCoordinator { AlbumGridCoordinator(model: model) }

    fileprivate func make(_ coordinator: AlbumGridCoordinator) -> GridHost {
        let layout = GridFlowLayout()
        layout.minimumInteritemSpacing = columnGap
        layout.minimumLineSpacing = rowGap
        layout.sectionInset = PlatformEdgeInsets(top: edge, left: edge, bottom: edge, right: edge)
        let made = makeGridHost(coordinator, layout: layout, resized: { [weak coordinator] in coordinator?.resized() }) { collection in
            #if os(macOS)
            collection.register(AlbumTileItem.self, forItemWithIdentifier: AlbumGridCoordinator.identifier)
            #else
            collection.register(AlbumTileItem.self, forCellWithReuseIdentifier: AlbumGridCoordinator.identifier.rawValue)
            #endif
        }
        coordinator.attach(collection: made.collection, layout: layout)
        return made.host
    }

    fileprivate func update(_ c: AlbumGridCoordinator) {
        c.tap = tap
        c.toggle = toggle
        c.insert = insert
        c.remove = remove
        c.clear = clear
        c.selectAll = selectAll
        c.update(entries: entries, list: list, zoom: model.zoom(.albums), selected: selected, text: AlbumText(type: typeSize))
    }
}

#if os(macOS)
extension AlbumGrid: NSViewRepresentable {
    func makeNSView(context: Context) -> GridHost { make(context.coordinator) }
    func updateNSView(_ host: GridHost, context: Context) { update(context.coordinator) }
}
#else
extension AlbumGrid: UIViewRepresentable {
    func makeUIView(context: Context) -> GridHost { make(context.coordinator) }
    func updateUIView(_ host: GridHost, context: Context) {
        host.follow(refresh: context.environment.refresh)
        update(context.coordinator)
    }
}
#endif

@MainActor
final class AlbumGridCoordinator: NSObject, GridDataSource {
    static let identifier = GridIdentifier("album")

    let model: PhotosModel
    var tap: (String) -> Void = { _ in }
    var toggle: (String) -> Void = { _ in }
    var insert: (String) -> Void = { _ in }
    var remove: (String) -> Void = { _ in }
    var clear: () -> Void = {}
    var selectAll: () -> Void = {}
    private weak var collection: SelectableCollectionView?
    private var layout: GridFlowLayout?
    private var entries: [AlbumEntry] = []
    private var selected: Set<String> = []
    private var side: CGFloat = 0
    private var list = false
    private var zoom = 0
    private var width: CGFloat = 0
    private var text = AlbumText()
    private let loader = TileLoader()

    init(model: PhotosModel) { self.model = model }

    func attach(collection: SelectableCollectionView, layout: GridFlowLayout) {
        self.collection = collection
        loader.follow(collection)
        self.layout = layout
        collection.onClick = { [weak self] i in
            guard let self, let name = self.name(i) else { return }
            if self.selected.isEmpty { self.tap(name) } else { self.toggle(name) }
        }
        collection.onSelect = { [weak self] i in
            guard let self, let name = self.name(i) else { return }
            self.toggle(name)
        }
        collection.onSweep = { [weak self] i in
            guard let self, let name = self.name(i) else { return }
            self.insert(name)
        }
        collection.onUnsweep = { [weak self] i in
            guard let self, let name = self.name(i) else { return }
            self.remove(name)
        }
        collection.isSelected = { [weak self] i in
            guard let self, let name = self.name(i) else { return false }
            return self.selected.contains(name)
        }
        collection.onEmpty = { [weak self] in self?.clear() }
        collection.onSelectAll = { [weak self] in self?.selectAll() }
    }

    private func name(_ i: Int) -> String? { i >= 0 && i < entries.count ? entries[i].name : nil }

    func update(entries: [AlbumEntry], list: Bool, zoom: Int, selected: Set<String>, text: AlbumText) {
        if list != self.list || zoom != self.zoom || text != self.text {
            self.list = list
            self.zoom = zoom
            self.text = text
            width = 0
            side = 0
            relayout()
            collection?.invalidateGrid()
            self.entries = entries
            self.selected = selected
            collection?.reloadData()
            return
        }
        relayout()
        let old = self.entries
        let selectionChanged = selected != self.selected
        self.selected = selected
        if entries.map(\.name) != old.map(\.name) {
            self.entries = entries
            collection?.reloadData()
            return
        }
        self.entries = entries
        guard let collection else { return }
        for path in collection.visiblePaths {
            guard let item = collection.cellItem(at: path) as? AlbumTileItem, path.item < entries.count else { continue }
            if entries[path.item] != old[path.item] {
                configure(item, index: path.item)
            } else if selectionChanged {
                item.tileView.select(selecting: !selected.isEmpty, selected: selected.contains(item.album))
            }
        }
    }

    @discardableResult
    private func relayout() -> Bool {
        guard let collection, let layout else { return false }
        let width = collection.viewportWidth
        guard width > 0 else { return false }
        if list {
            guard width != self.width || side != rowArt else { return false }
            self.width = width
            side = rowArt
            layout.minimumInteritemSpacing = 0
            layout.minimumLineSpacing = 0
            layout.sectionInset = PlatformEdgeInsets(top: Theme.Space.lg, left: 0, bottom: edge, right: 0)
            layout.itemSize = CGSize(width: width, height: text.row)
            return true
        }
        self.width = width
        layout.minimumInteritemSpacing = columnGap
        layout.minimumLineSpacing = rowGap
        layout.sectionInset = PlatformEdgeInsets(top: edge, left: edge, bottom: edge, right: edge)
        let columns = model.columns(.albums, base: max(2, Int(((width - edge * 2) / tileExtent).rounded(.down))))
        let side = ((width - edge * 2 - columnGap * CGFloat(columns - 1)) / CGFloat(columns)).rounded(.down)
        guard side != self.side else { return false }
        self.side = side
        layout.itemSize = CGSize(width: side, height: side + text.label)
        return true
    }

    func resized() {
        if relayout() {
            collection?.invalidateGrid()
            for path in collection?.visiblePaths ?? [] {
                if let item = collection?.cellItem(at: path) as? AlbumTileItem { configure(item, index: path.item) }
            }
        }
    }

    #if os(macOS)
    func collectionView(_ collectionView: NSCollectionView, numberOfItemsInSection section: Int) -> Int { entries.count }

    func collectionView(_ collectionView: NSCollectionView, itemForRepresentedObjectAt indexPath: IndexPath) -> NSCollectionViewItem {
        let item = collectionView.makeItem(withIdentifier: Self.identifier, for: indexPath) as! AlbumTileItem
        configure(item, index: indexPath.item)
        return item
    }

    func collectionView(_ collectionView: NSCollectionView, didEndDisplaying item: NSCollectionViewItem, forRepresentedObjectAt indexPath: IndexPath) {
        (item as? AlbumTileItem)?.cancel()
    }
    #else
    func collectionView(_ collectionView: UICollectionView, numberOfItemsInSection section: Int) -> Int { entries.count }

    func collectionView(_ collectionView: UICollectionView, cellForItemAt indexPath: IndexPath) -> UICollectionViewCell {
        let item = collectionView.dequeueReusableCell(withReuseIdentifier: Self.identifier.rawValue, for: indexPath) as! AlbumTileItem
        configure(item, index: indexPath.item)
        return item
    }

    func collectionView(_ collectionView: UICollectionView, didEndDisplaying cell: UICollectionViewCell, forItemAt indexPath: IndexPath) {
        (cell as? AlbumTileItem)?.cancel()
    }
    #endif

    private func configure(_ item: AlbumTileItem, index: Int) {
        let entry = entries[index]
        let view = item.tileView
        view.listMode = list
        view.text = text
        view.isLast = index == entries.count - 1
        view.name.stringValue = entry.name
        view.count.stringValue = entry.shownCount.map { $0 == 1 ? "1 item" : "\($0) items" } ?? ""
        view.select(selecting: !selected.isEmpty, selected: selected.contains(entry.name))
        let covers = Array((entry.preview?.covers ?? []).prefix(list ? 1 : 4))
        let wanted = covers.map(\.thumb)
        let drawn = covers.indices.allSatisfy { view.covers[$0].pictureID != nil && view.covers[$0].pictureID == wanted[$0] }
        view.setCovers(covers.count, loading: entry.preview == nil)
        if item.album == entry.name && item.wanted == wanted && (!item.tickets.isEmpty || drawn) { return }
        let sameAlbum = item.album == entry.name
        item.cancel()
        item.album = entry.name
        item.wanted = wanted
        guard let app = model.app else { return }
        let scale = collection?.scale ?? 2
        let half = (side - 2) / 2
        for (i, cover) in covers.enumerated() {
            let edgeLength = list || covers.count == 1 || (i == 0 && covers.count <= 3) || (covers.count == 2) ? side : half
            let maxPixel = Int(ceil(edgeLength * scale))
            let turns = Int(cover.quarterTurns)
            let layer = view.covers[i]
            guard let hash = cover.thumb else {
                if !sameAlbum { layer.clear() }
                continue
            }
            if layer.pictureID == hash { view.turnCover(i, turns); continue }
            if let image = Coordinator.decoded.image(for: hash) {
                view.turnCover(i, turns)
                layer.show(image, id: hash, scale: scale)
                continue
            }
            if !sameAlbum { layer.clear() }
            let album = entry.name
            let sink: @Sendable (String, String) -> Void = { [weak item] hash, path in
                Coordinator.decoded.decode(hash: hash, path: path, maxPixel: maxPixel) { image in
                    DispatchQueue.main.async {
                        guard let image, let item, item.album == album, item.wanted.indices.contains(i), item.wanted[i] == hash else { return }
                        item.tileView.turnCover(i, turns)
                        item.tileView.covers[i].show(image, id: hash, scale: scale, fadeIn: true)
                    }
                }
            }
            item.tickets.append(loader.request(app: app, key: cover.key, high: true, loaded: sink))
        }
    }
}
