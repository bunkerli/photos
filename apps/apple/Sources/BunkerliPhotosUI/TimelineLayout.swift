import BunkerliUI
import BunkerliKit
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

let groupHeaderHeight: CGFloat = 44

/// Where a photo grid's tiles are: `count` squares `columns` across, either one continuous grid or
/// (with the core's `sections`) each month under its own header and starting a new row.
struct GridMetrics: Equatable {
    var columns = 6
    var cell: CGFloat = 180
    var width: CGFloat = 0
    var count = 0
    var sections: [GridSection] = []
    var sectionsHeight: CGFloat = 0

    var pitch: CGFloat { cell + tileGap }
    private var header: CGFloat { sections.isEmpty ? 0 : groupHeaderHeight }
    private var perRow: Int { max(columns, 1) }

    var height: CGFloat {
        sections.isEmpty ? max(0, CGFloat((count + perRow - 1) / perRow) * pitch - tileGap) : sectionsHeight
    }

    /// How many sections come before the first for which `after` holds.
    private func sectionCount(until after: (GridSection) -> Bool) -> Int {
        var (low, high) = (0, sections.count)
        while low < high {
            let mid = (low + high) / 2
            if after(sections[mid]) { high = mid } else { low = mid + 1 }
        }
        return low
    }

    private func section(of index: Int) -> GridSection? {
        let after = sectionCount { Int($0.start) > index }
        return after > 0 ? sections[after - 1] : nil
    }

    private func bottom(_ section: Int) -> CGFloat {
        section + 1 < sections.count ? CGFloat(sections[section + 1].top) : sectionsHeight
    }

    func frame(_ index: Int) -> CGRect {
        let section = section(of: index)
        let within = index - Int(section?.start ?? 0)
        let top = (section.map { CGFloat($0.top) + header } ?? 0) + CGFloat(within / perRow) * pitch
        let step = perRow > 1 && width > cell ? (width - cell) / CGFloat(perRow - 1) : pitch
        return CGRect(x: CGFloat(within % perRow) * step, y: top, width: cell, height: cell)
    }

    /// The tile above or below `index`: the one nearest across in the next row, which may be
    /// shorter or another month's. `index` itself in the first and last rows.
    func neighbour(of index: Int, below: Bool) -> Int {
        let here = frame(index)
        let step = below ? 1 : -1
        var tile = index
        while tile >= 0, tile < count, frame(tile).minY == here.minY { tile += step }
        guard tile >= 0, tile < count else { return index }
        let y = frame(tile).minY
        var nearest = tile
        while tile >= 0, tile < count, frame(tile).minY == y {
            if abs(frame(tile).minX - here.minX) < abs(frame(nearest).minX - here.minX) { nearest = tile }
            tile += step
        }
        return nearest
    }

    /// How far the grid is scrolled when tile `index` is `below` the top of the viewport (no tile:
    /// at its top).
    func offset(keeping index: Int?, below: CGFloat) -> CGFloat {
        guard let index, index < count else { return 0 }
        return frame(index).minY - below
    }

    func headerFrame(_ section: Int) -> CGRect {
        CGRect(x: 0, y: CGFloat(sections[section].top), width: width, height: groupHeaderHeight)
    }

    /// Where the header of a month that starts at tile `start` sits in this layout: just above that
    /// tile, so a header that comes or goes rides with its photos.
    func headerFrame(over start: Int) -> CGRect {
        CGRect(x: 0, y: frame(start).minY - groupHeaderHeight, width: width, height: groupHeaderHeight)
    }

    /// The month whose photos are at the top of `from`'s row, if the grid is grouped.
    func section(at from: CGFloat) -> Int? {
        let after = sectionCount { CGFloat($0.top) > from }
        return after > 0 ? after - 1 : nil
    }

    /// The sections whose headers reach into `from..<to` of the content.
    func headers(_ from: CGFloat, _ to: CGFloat) -> Range<Int> {
        let first = sectionCount { CGFloat($0.top) + groupHeaderHeight > from }
        let end = sectionCount { CGFloat($0.top) >= to }
        return first..<max(first, end)
    }

    /// The tiles whose rows reach into `from..<to` of the content.
    func indices(_ from: CGFloat, _ to: CGFloat) -> Range<Int> {
        guard count > 0, pitch > 0, to > from else { return 0..<0 }
        guard !sections.isEmpty else {
            let first = max(0, Int(floor(from / pitch)))
            let last = max(0, Int(floor(min(to, height) / pitch)))
            return min(count, first * perRow)..<min(count, (last + 1) * perRow)
        }
        let first = sectionCount { CGFloat($0.top) > from } - 1
        let last = sectionCount { CGFloat($0.top) > to } - 1
        guard last >= 0 else { return 0..<0 }
        func rows(_ section: GridSection, above y: CGFloat) -> Int {
            max(0, Int(floor((min(y, sectionsHeight) - CGFloat(section.top) - header) / pitch)))
        }
        let start: Int
        if first < 0 {
            start = 0
        } else if from >= bottom(first) - tileGap {
            start = Int(sections[first].start + sections[first].len)
        } else {
            start = Int(sections[first].start) + min(Int(sections[first].len), rows(sections[first], above: from) * perRow)
        }
        let b = sections[last]
        let end = to < CGFloat(b.top) + header ? Int(b.start) : Int(b.start) + min(Int(b.len), (rows(b, above: to) + 1) * perRow)
        let low = min(start, count)
        return low..<max(low, min(end, count))
    }
}

#if os(macOS)
typealias GridLayoutBase = NSCollectionViewLayout
typealias GridLayoutAttributes = NSCollectionViewLayoutAttributes
#else
typealias GridLayoutBase = UICollectionViewLayout
typealias GridLayoutAttributes = UICollectionViewLayoutAttributes
#endif

/// Lays a photo grid out from its `GridMetrics`: one section of tiles, numbered as the photos are,
/// with a header (a supplementary view numbered by its group) over each month when grouped.
final class TimelineLayout: GridLayoutBase {
    static let headerKind = "group-header"

    var metrics = GridMetrics() {
        didSet { if metrics != oldValue { invalidateLayout() } }
    }
    /// While the grouping changes: the tile that keeps its place, `below` the top of the viewport
    /// (none: the grid stays at its top), whose content starts `inset` under the scroll view's own
    /// origin.
    var anchor: (index: Int?, below: CGFloat, inset: CGFloat, viewport: CGFloat)?
    /// While the grouping changes: the layout it changes from, so every tile and header coming into
    /// view starts where it was (or would have been) and moves with the rest.
    var previous: GridMetrics?
    private var items = 0

    override func prepare() {
        super.prepare()
        guard let collectionView, collectionView.numberOfSections > 0 else { return items = 0 }
        items = collectionView.numberOfItems(inSection: 0)
    }

    override var collectionViewContentSize: CGSize {
        CGSize(width: metrics.width, height: metrics.height)
    }

    override func shouldInvalidateLayout(forBoundsChange newBounds: CGRect) -> Bool { false }

    private func tile(_ index: Int) -> GridLayoutAttributes {
        #if os(macOS)
        let attributes = GridLayoutAttributes(forItemWith: IndexPath(item: index, section: 0))
        #else
        let attributes = GridLayoutAttributes(forCellWith: IndexPath(item: index, section: 0))
        #endif
        attributes.frame = metrics.frame(index)
        return attributes
    }

    private func header(_ section: Int) -> GridLayoutAttributes {
        let attributes = GridLayoutAttributes(forSupplementaryViewOfKind: Self.headerKind, with: IndexPath(item: section, section: 0))
        attributes.frame = metrics.headerFrame(section)
        return attributes
    }

    private func elements(in rect: CGRect) -> [GridLayoutAttributes] {
        let tiles = metrics.indices(rect.minY, rect.maxY).clamped(to: 0..<items)
        return metrics.headers(rect.minY, rect.maxY).map(header) + tiles.map(tile)
    }

    private func target(_ proposed: CGPoint) -> CGPoint {
        guard let anchor else { return proposed }
        let reach = max(-anchor.inset, metrics.height - anchor.viewport)
        return CGPoint(x: proposed.x, y: min(max(metrics.offset(keeping: anchor.index, below: anchor.below) - anchor.inset, -anchor.inset), reach))
    }

    /// The headers the switch adds or removes. Told to the collection view as inserted or deleted,
    /// so they animate with the tiles; otherwise it only adds them once the tiles have moved.
    private func headerPaths(inserted: Bool) -> [IndexPath] {
        guard let previous else { return [] }
        let (now, before) = (metrics.sections.count, previous.sections.count)
        let range = inserted ? before..<max(before, now) : now..<max(now, before)
        return range.map { IndexPath(item: $0, section: 0) }
    }

    private func appearingTile(_ index: Int) -> GridLayoutAttributes? {
        guard let previous, index < previous.count else { return nil }
        let attributes = tile(index)
        attributes.frame = previous.frame(index)
        return attributes
    }

    private func disappearingTile(_ index: Int) -> GridLayoutAttributes? {
        guard previous != nil, index < metrics.count else { return nil }
        return tile(index)
    }

    private func appearingHeader(_ section: Int) -> GridLayoutAttributes? {
        guard let previous, section < metrics.sections.count else { return nil }
        let attributes = header(section)
        attributes.frame = previous.headerFrame(over: Int(metrics.sections[section].start))
        attributes.alpha = 0
        return attributes
    }

    private func disappearingHeader(_ section: Int) -> GridLayoutAttributes? {
        guard let previous, section < previous.sections.count else { return nil }
        let attributes = GridLayoutAttributes(forSupplementaryViewOfKind: Self.headerKind, with: IndexPath(item: section, section: 0))
        attributes.frame = metrics.headerFrame(over: Int(previous.sections[section].start))
        attributes.alpha = 0
        return attributes
    }

    #if os(macOS)
    override func indexPathsToInsertForSupplementaryView(ofKind elementKind: NSCollectionView.SupplementaryElementKind) -> Set<IndexPath> {
        Set(headerPaths(inserted: true)).union(super.indexPathsToInsertForSupplementaryView(ofKind: elementKind))
    }
    override func indexPathsToDeleteForSupplementaryView(ofKind elementKind: NSCollectionView.SupplementaryElementKind) -> Set<IndexPath> {
        Set(headerPaths(inserted: false)).union(super.indexPathsToDeleteForSupplementaryView(ofKind: elementKind))
    }
    override func initialLayoutAttributesForAppearingItem(at itemIndexPath: IndexPath) -> NSCollectionViewLayoutAttributes? {
        appearingTile(itemIndexPath.item) ?? super.initialLayoutAttributesForAppearingItem(at: itemIndexPath)
    }
    override func finalLayoutAttributesForDisappearingItem(at itemIndexPath: IndexPath) -> NSCollectionViewLayoutAttributes? {
        disappearingTile(itemIndexPath.item) ?? super.finalLayoutAttributesForDisappearingItem(at: itemIndexPath)
    }
    override func initialLayoutAttributesForAppearingSupplementaryElement(ofKind elementKind: NSCollectionView.SupplementaryElementKind, at elementIndexPath: IndexPath) -> NSCollectionViewLayoutAttributes? {
        appearingHeader(elementIndexPath.item) ?? super.initialLayoutAttributesForAppearingSupplementaryElement(ofKind: elementKind, at: elementIndexPath)
    }
    override func finalLayoutAttributesForDisappearingSupplementaryElement(ofKind elementKind: NSCollectionView.SupplementaryElementKind, at elementIndexPath: IndexPath) -> NSCollectionViewLayoutAttributes? {
        disappearingHeader(elementIndexPath.item) ?? super.finalLayoutAttributesForDisappearingSupplementaryElement(ofKind: elementKind, at: elementIndexPath)
    }
    override func layoutAttributesForElements(in rect: NSRect) -> [NSCollectionViewLayoutAttributes] { elements(in: rect) }
    override func layoutAttributesForItem(at indexPath: IndexPath) -> NSCollectionViewLayoutAttributes? { tile(indexPath.item) }
    override func layoutAttributesForSupplementaryView(ofKind elementKind: NSCollectionView.SupplementaryElementKind, at indexPath: IndexPath) -> NSCollectionViewLayoutAttributes? {
        indexPath.item < metrics.sections.count ? header(indexPath.item) : nil
    }
    override func targetContentOffset(forProposedContentOffset proposedContentOffset: NSPoint) -> NSPoint { target(proposedContentOffset) }
    #else
    override func indexPathsToInsertForSupplementaryView(ofKind elementKind: String) -> [IndexPath] {
        headerPaths(inserted: true) + super.indexPathsToInsertForSupplementaryView(ofKind: elementKind)
    }
    override func indexPathsToDeleteForSupplementaryView(ofKind elementKind: String) -> [IndexPath] {
        headerPaths(inserted: false) + super.indexPathsToDeleteForSupplementaryView(ofKind: elementKind)
    }
    override func initialLayoutAttributesForAppearingItem(at itemIndexPath: IndexPath) -> UICollectionViewLayoutAttributes? {
        appearingTile(itemIndexPath.item) ?? super.initialLayoutAttributesForAppearingItem(at: itemIndexPath)
    }
    override func finalLayoutAttributesForDisappearingItem(at itemIndexPath: IndexPath) -> UICollectionViewLayoutAttributes? {
        disappearingTile(itemIndexPath.item) ?? super.finalLayoutAttributesForDisappearingItem(at: itemIndexPath)
    }
    override func initialLayoutAttributesForAppearingSupplementaryElement(ofKind elementKind: String, at elementIndexPath: IndexPath) -> UICollectionViewLayoutAttributes? {
        appearingHeader(elementIndexPath.item) ?? super.initialLayoutAttributesForAppearingSupplementaryElement(ofKind: elementKind, at: elementIndexPath)
    }
    override func finalLayoutAttributesForDisappearingSupplementaryElement(ofKind elementKind: String, at elementIndexPath: IndexPath) -> UICollectionViewLayoutAttributes? {
        disappearingHeader(elementIndexPath.item) ?? super.finalLayoutAttributesForDisappearingSupplementaryElement(ofKind: elementKind, at: elementIndexPath)
    }
    override func layoutAttributesForElements(in rect: CGRect) -> [UICollectionViewLayoutAttributes]? { elements(in: rect) }
    override func layoutAttributesForItem(at indexPath: IndexPath) -> UICollectionViewLayoutAttributes? { tile(indexPath.item) }
    override func layoutAttributesForSupplementaryView(ofKind elementKind: String, at indexPath: IndexPath) -> UICollectionViewLayoutAttributes? {
        indexPath.item < metrics.sections.count ? header(indexPath.item) : nil
    }
    override func targetContentOffset(forProposedContentOffset proposedContentOffset: CGPoint) -> CGPoint { target(proposedContentOffset) }
    #endif
}

/// The date over a month's photos in the grouped timeline.
final class GroupHeaderLabel: PlatformView {
    #if os(macOS)
    private let label = NSTextField(labelWithString: "")
    override var isFlipped: Bool { true }
    #else
    private let label = UILabel()
    #endif

    var title: String = "" {
        didSet {
            #if os(macOS)
            label.stringValue = title
            #else
            label.text = title
            #endif
        }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        label.font = PlatformFont.systemFont(ofSize: 17, weight: .semibold)
        label.textColor = Theme.labelNS
        label.frame = CGRect(x: Theme.Space.lg, y: 14, width: max(0, bounds.width - 2 * Theme.Space.lg), height: 24)
        #if os(macOS)
        label.autoresizingMask = [.width]
        #else
        label.autoresizingMask = [.flexibleWidth]
        #endif
        addSubview(label)
    }

    required init?(coder: NSCoder) { fatalError() }
}

#if os(macOS)
final class GroupHeaderView: NSView, NSCollectionViewElement {
    static let identifier = GridIdentifier("group-header")
    let content = GroupHeaderLabel()
    override init(frame: NSRect) {
        super.init(frame: frame)
        content.autoresizingMask = [.width, .height]
        content.frame = bounds
        addSubview(content)
    }
    required init?(coder: NSCoder) { fatalError() }
}
#else
final class GroupHeaderView: UICollectionReusableView {
    static let identifier = GridIdentifier("group-header")
    let content = GroupHeaderLabel()
    override init(frame: CGRect) {
        super.init(frame: frame)
        content.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        content.frame = bounds
        addSubview(content)
    }
    required init?(coder: NSCoder) { fatalError() }
}
#endif

/// The dates beside the timeline's scrollbar: where its track starts in the grid's view, and where
/// down it each date's middle goes (the core's `scrub_marks`).
struct ScrubGuide: Equatable {
    var top: CGFloat = 0
    var marks: [ScrubMark] = []
}

/// The dates of the grouped timeline beside its scrollbar while the scrollbar is dragged, each as far down
/// as its photos are through the library.
struct DateScrubMarks: View {
    let model: PhotosModel

    var body: some View {
        let guide = model.scrubGuide
        ZStack(alignment: .topTrailing) {
            ForEach(guide.marks, id: \.at) { mark in
                Text(mark.label)
                    .font(.caption2.weight(.semibold))
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .background(.regularMaterial, in: Capsule())
                    .alignmentGuide(.top) { $0[VerticalAlignment.center] }
                    .offset(y: guide.top + mark.at)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
        .padding(.trailing, 14)
        .opacity(model.draggingScrollbar ? 1 : 0)
        .animation(model.draggingScrollbar ? .easeOut(duration: 0.15) : .easeOut(duration: 0.3).delay(0.8), value: model.draggingScrollbar)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
