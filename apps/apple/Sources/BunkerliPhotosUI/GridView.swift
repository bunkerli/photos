import BunkerliUI
import BunkerliKit
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

#if os(macOS)
final class TileItem: NSCollectionViewItem {
    var tileView: TileView { view as! TileView }
    var index = -1
    var key = ""
    var thumbHash: String?
    /// What the tile was last drawn from, so a data update that changes nothing it shows leaves it
    /// alone (the picture on it is `tileView.imageLayer.pictureID`).
    var rendered: Int?
    /// Came on screen through a scroll: its picture then appears without fading in.
    var scrolledIn = false

    override func loadView() { view = TileView() }

    /// Keeps the picture: `configure` clears it only when the tile now shows a different photo,
    /// so a reload never blanks a tile that is already drawn (`gaplessPlayback`).
    override func prepareForReuse() {
        super.prepareForReuse()
        index = -1
        rendered = nil
        tileView.stopFade()
    }
}
#else
final class TileItem: UICollectionViewCell {
    let tileView = TileView()
    var index = -1
    var key = ""
    var thumbHash: String?
    var rendered: Int?
    var scrolledIn = false

    override init(frame: CGRect) {
        super.init(frame: frame)
        tileView.frame = contentView.bounds
        tileView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        contentView.addSubview(tileView)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func prepareForReuse() {
        super.prepareForReuse()
        index = -1
        rendered = nil
        tileView.alpha = 1
        tileView.stopFade()
    }
}
#endif

/// The grid: a collection view (AppKit's or UIKit's), so that the scroll position, tile reuse
/// and the tiles' requests are in our hands, which the Rust planner then uses. With a `list` it
/// shows those photos (an album's) the same way, without the timeline's planner.
@MainActor
struct GridView {
    let model: PhotosModel
    var list: GridList? = nil
    /// Photos per row instead of the person's choice (`PhotoGrid.columns`).
    var columns: Int? = nil
    /// Room at the top for the header floating over the grid (macOS; iOS's bars inset it).
    var topInset: CGFloat = Theme.headerHeight

    func makeCoordinator() -> Coordinator {
        let c = Coordinator(model: model)
        c.topInset = topInset
        return c
    }

    fileprivate func makeCollection(_ coordinator: Coordinator) -> SelectableCollectionView {
        let layout = TimelineLayout()
        #if os(macOS)
        let collection = SelectableCollectionView()
        collection.collectionViewLayout = layout
        collection.backgroundColors = [.windowBackgroundColor]
        collection.isSelectable = false
        collection.register(TileItem.self, forItemWithIdentifier: Coordinator.identifier)
        collection.register(GroupHeaderView.self, forSupplementaryViewOfKind: TimelineLayout.headerKind, withIdentifier: GroupHeaderView.identifier)
        #else
        let collection = SelectableCollectionView(frame: .zero, collectionViewLayout: layout)
        collection.backgroundColor = Theme.backgroundNS
        collection.register(TileItem.self, forCellWithReuseIdentifier: Coordinator.identifier.rawValue)
        collection.register(GroupHeaderView.self, forSupplementaryViewOfKind: TimelineLayout.headerKind, withReuseIdentifier: GroupHeaderView.identifier.rawValue)
        collection.alwaysBounceVertical = true
        collection.contentInsetAdjustmentBehavior = .always
        #endif
        collection.dataSource = coordinator
        collection.delegate = coordinator
        return collection
    }

    fileprivate func update(_ coordinator: Coordinator) {
        #if os(macOS)
        coordinator.viewing(model.viewing)
        #else
        // While a photo is open the grid behind it stands still: nothing it is told meanwhile
        // (sync, uploads, indexing) moves, resizes or redraws a tile; it catches up when the
        // viewer closes (the read of `viewing` brings this update back then).
        if model.viewing != nil, coordinator.isLoaded { return }
        #endif
        coordinator.list = list
        coordinator.columnsOverride = columns
        if let list {
            coordinator.update(version: list.version, count: list.photos.count, zoom: model.zoom(.timeline), grouped: false, selected: list.selection?.wrappedValue ?? [])
        } else {
            coordinator.update(version: model.version, count: model.count, zoom: model.zoom(.timeline), grouped: model.groupByDate, selected: model.selected)
        }
    }
}

#if os(macOS)
extension GridView: NSViewRepresentable {
    func makeNSView(context: Context) -> NSScrollView {
        let scroll = NSScrollView()
        scroll.verticalScroller = GridScroller()
        let collection = makeCollection(context.coordinator)
        scroll.documentView = collection
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = true
        scroll.automaticallyAdjustsContentInsets = false
        scroll.contentInsets = NSEdgeInsets(top: topInset, left: 0, bottom: 0, right: 0)
        scroll.scrollerInsets = NSEdgeInsets(top: 0, left: 0, bottom: 0, right: 0)
        scroll.scrollerStyle = .overlay
        scroll.contentView.postsBoundsChangedNotifications = true
        context.coordinator.attach(scroll: scroll, collection: collection)
        return scroll
    }

    func updateNSView(_ scroll: NSScrollView, context: Context) { update(context.coordinator) }
}
#else
extension GridView: UIViewRepresentable {
    func makeUIView(context: Context) -> SelectableCollectionView {
        let collection = makeCollection(context.coordinator)
        context.coordinator.attach(collection: collection)
        return collection
    }

    func updateUIView(_ collection: SelectableCollectionView, context: Context) {
        collection.follow(refresh: context.environment.refresh)
        update(context.coordinator)
    }
}
#endif

#if os(macOS)
/// Says when its knob or track is held, so the timeline's dates show only while it is dragged.
final class GridScroller: NSScroller {
    var onDrag: (Bool) -> Void = { _ in }

    override func mouseDown(with event: NSEvent) {
        onDrag(true)
        super.mouseDown(with: event)
        onDrag(false)
    }
}

typealias GridDataSource = NSCollectionViewDataSource & NSCollectionViewDelegateFlowLayout
#else
typealias GridDataSource = UICollectionViewDataSource & UICollectionViewDelegateFlowLayout
#endif


@MainActor
final class Coordinator: NSObject, GridDataSource {
    static let identifier = GridIdentifier("tile")
    nonisolated static let decoded = DecodedThumbnails()

    let model: PhotosModel
    var list: GridList?
    var columnsOverride: Int?
    var topInset = Theme.headerHeight
    #if os(macOS)
    private weak var scroll: NSScrollView?
    #endif
    private weak var collection: SelectableCollectionView?
    private var version = -1
    var isLoaded: Bool { version >= 0 }
    private var count = 0
    private var columns = 6
    private var cell: CGFloat = 180
    private var lastOffset: CGFloat = 0
    /// When the grid last scrolled: tiles that fill in while it moves appear without fading in.
    private var lastScroll = ContinuousClock.now - .seconds(1)
    private var shownKey: String?
    private var idle: DispatchWorkItem?
    private var selected: Set<String> = []
    private let start = ContinuousClock.now
    private var loads: [Int: TileLoad] = [:]
    /// Every tile the collection view has handed out, on screen or prepared ahead of it: a decoded
    /// picture is delivered to the ones showing its photo, which the collection view's own lookup
    /// (`cellForItem(at:)`) misses until a prepared tile is on screen.
    private let tiles = NSHashTable<TileItem>.weakObjects()
    private let loader = TileLoader()
    private var focus: ScrollFocus { loader.focus }
    private var width: CGFloat = 0
    private var metrics = GridMetrics()
    private var grouped = false
    private var scrubbed: (metrics: Int, track: CGFloat, top: CGFloat) = (-1, 0, 0)
    private var metricsChanges = 0
    /// The tile the last switch of the grouping kept in place, and where the grid was left.
    private var kept: (index: Int?, below: CGFloat, offset: CGFloat)?
    /// The grouping is switching: the scroll that keeps the top tile in place is not a scroll.
    private var regrouping = false

    #if os(macOS)
    /// The photo the arrow keys go on from: the last one clicked, viewed or gone to, with a ring on
    /// its tile once an arrow key has been used.
    private var cursor: (index: Int, key: String)?
    private var ringed = false
    /// Where a Shift-arrow or Shift-click selection starts, and what it has selected so far.
    private var range: (anchor: Int, added: Set<Int>)?
    private var viewed: String?
    #endif

    init(model: PhotosModel) { self.model = model }

    private var layout: TimelineLayout? { collection?.collectionViewLayout as? TimelineLayout }

    private var displayScale: CGFloat {
        #if os(macOS)
        collection?.window?.backingScaleFactor ?? 2
        #else
        collection?.traitCollection.displayScale ?? 3
        #endif
    }

    /// The part of the content on screen, including what is under the bars.
    private func visibleRect(_ collection: SelectableCollectionView) -> CGRect {
        #if os(macOS)
        collection.visibleRect
        #else
        collection.bounds
        #endif
    }

    /// The content's offset below its top inset, and the viewport's height.
    private var scrollPosition: (offset: CGFloat, viewport: CGFloat, inset: CGFloat) {
        #if os(macOS)
        guard let scroll else { return (0, 0, topInset) }
        let bounds = scroll.contentView.bounds
        return (bounds.origin.y + topInset, bounds.height, topInset)
        #else
        guard let collection else { return (0, 0, 0) }
        let inset = collection.adjustedContentInset.top
        return (collection.contentOffset.y + inset, collection.bounds.height, inset)
        #endif
    }

    #if os(macOS)
    func attach(scroll: NSScrollView, collection: SelectableCollectionView) {
        self.scroll = scroll
        NotificationCenter.default.addObserver(self, selector: #selector(scrolled), name: NSView.boundsDidChangeNotification, object: scroll.contentView)
        NotificationCenter.default.addObserver(self, selector: #selector(liveScrollEnded), name: NSScrollView.didEndLiveScrollNotification, object: scroll)
        (scroll.verticalScroller as? GridScroller)?.onDrag = { [weak self] in self?.draggedScrollbar($0) }
        wire(collection)
    }
    #else
    func attach(collection: SelectableCollectionView) {
        wire(collection)
        collection.onDragIndicator = { [weak self] in self?.draggedScrollbar($0) }
        TileSources.grids.add(self)
    }

    /// The cell showing the photo `key`, if it is on screen.
    func cell(forKey key: String) -> TileItem? {
        guard let collection, collection.window != nil else { return nil }
        return collection.visibleCells.compactMap { $0 as? TileItem }.first { $0.key == key }
    }

    /// The cell of the photo `key`, the grid first scrolled so it is in full view (iOS Photos keeps
    /// the grid behind the viewer on the photo it shows, for that photo to go back into).
    func reveal(key: String) -> TileItem? {
        guard let collection, collection.window != nil else { return nil }
        let found: Int? = if let list { list.photos.firstIndex { $0.key == key } } else { model.app?.indexOf(key: key).map(Int.init) }
        guard let index = found, index < count else { return nil }
        let path = IndexPath(item: index, section: 0)
        let visible = collection.bounds.inset(by: collection.adjustedContentInset)
        if let frame = collection.layoutAttributesForItem(at: path)?.frame, !visible.contains(frame) {
            collection.scrollToItem(at: path, at: .centeredVertically, animated: false)
            collection.layoutIfNeeded()
        }
        return cell(forKey: key)
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        scrolled()
    }

    func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate decelerate: Bool) {
        if !decelerate { scrollStopped() }
    }

    func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) {
        scrollStopped()
    }

    func scrollViewDidEndScrollingAnimation(_ scrollView: UIScrollView) {
        scrollStopped()
    }

    func scrollViewDidScrollToTop(_ scrollView: UIScrollView) {
        scrollStopped()
    }
    #endif

    private func wire(_ collection: SelectableCollectionView) {
        self.collection = collection
        collection.onResize = { [weak self] in self?.resized() }
        collection.onClick = { [weak self] index in self?.clicked(index) }
        collection.onSelect = { [weak self] index in self?.selectTile(index) }
        collection.onSweep = { [weak self] index in self?.sweep(index) }
        collection.onUnsweep = { [weak self] index in self?.unsweep(index) }
        collection.isSelected = { [weak self] index in
            guard let self, let key = self.keyOf(index) else { return false }
            return self.chosen.contains(key)
        }
        collection.onEmpty = { [weak self] in self?.clearSelection() }
        collection.onSelectAll = { [weak self] in
            guard let self else { return }
            if let list = self.list { self.select(Set(list.photos.map(\.key))) } else { self.model.selectAll() }
        }
        #if os(macOS)
        collection.onKey = { [weak self] in self?.pressed($0) ?? false }
        collection.onRange = { [weak self] in self?.extend(to: $0) }
        collection.onMenu = { [weak self] in self?.openMenu($0, $1) }
        // The arrow keys work without a click first, unless something else is already being typed in.
        DispatchQueue.main.async { [weak collection] in
            guard let collection, let window = collection.window, window.firstResponder === window else { return }
            window.makeFirstResponder(collection)
        }
        #endif
    }

    private var selecting: Bool { !selected.isEmpty }
    /// The selection as its owner has it now; `selected`, which the tiles show, follows on the next
    /// update and would be out of date for a key pressed right after another.
    private var chosen: Set<String> { list.map { $0.selection?.wrappedValue ?? [] } ?? model.selected }

    private func clearSelection() {
        select([])
    }

    private func photo(_ index: Int) -> PhotoInfo? {
        if let list { return index >= 0 && index < list.photos.count ? list.photos[index] : nil }
        return model.app?.photo(index: UInt64(index))
    }

    private func scrollToTop() {
        #if os(macOS)
        scroll?.contentView.scroll(to: NSPoint(x: 0, y: -topInset))
        lastOffset = -topInset
        #else
        guard let collection else { return }
        collection.contentOffset = CGPoint(x: 0, y: -collection.adjustedContentInset.top)
        lastOffset = 0
        #endif
    }

    /// Scrolls to `offset` below the top inset, as far as the content reaches.
    private func restoreOffset(_ offset: CGFloat) {
        guard let collection else { return }
        #if os(macOS)
        guard let scroll else { return }
        collection.layoutSubtreeIfNeeded()
        let clip = scroll.contentView
        let wanted = NSRect(x: 0, y: offset - topInset, width: clip.bounds.width, height: clip.bounds.height)
        clip.scroll(to: clip.constrainBoundsRect(wanted).origin)
        scroll.reflectScrolledClipView(clip)
        #else
        collection.layoutIfNeeded()
        let inset = collection.adjustedContentInset
        let reach = max(-inset.top, collection.contentSize.height - collection.bounds.height + inset.bottom)
        collection.contentOffset = CGPoint(x: 0, y: min(offset - inset.top, reach))
        #endif
        lastOffset = scrollPosition.offset
    }

    /// Works the layout out again (the core's, for the timeline) and hands it to the collection
    /// view's layout. True when the month groups changed.
    @discardableResult
    private func applyMetrics() -> Bool {
        var next = GridMetrics(columns: columns, cell: cell, width: width, count: count)
        if list == nil, let app = model.app {
            let core = app.setLayout(columns: UInt32(columns), cell: Double(cell + tileGap), header: Double(groupHeaderHeight))
            next.sections = core.sections
            next.sectionsHeight = CGFloat(core.height)
        }
        guard next != metrics else { return false }
        let regrouped = next.sections != metrics.sections
        metrics = next
        metricsChanges += 1
        layout?.metrics = next
        return regrouped
    }

    /// The dates beside the scrollbar, for the track the scrollbar has now.
    private func publishScrub() {
        guard list == nil, let app = model.app, let bar = scrollbar else { return }
        guard scrubbed != (metricsChanges, bar.track, bar.top) else { return }
        scrubbed = (metricsChanges, bar.track, bar.top)
        let marks = metrics.sections.isEmpty ? [] : app.scrubMarks(viewport: Double(bar.viewport), track: Double(bar.track), knob: Double(bar.knob), gap: 24)
        let guide = ScrubGuide(top: bar.top, marks: marks)
        if guide != model.scrubGuide { model.scrubGuide = guide }
    }

    /// The vertical scrollbar: where its track starts in the grid's view and how long it is, how
    /// long its knob is, and the height of content on screen it stands for.
    private var scrollbar: (top: CGFloat, track: CGFloat, knob: CGFloat, viewport: CGFloat)? {
        #if os(macOS)
        guard let scroll, let scroller = scroll.verticalScroller else { return nil }
        let slot = scroll.convert(scroller.rect(for: .knobSlot), from: scroller)
        let top = scroll.isFlipped ? slot.minY : scroll.bounds.height - slot.maxY
        let knob = scroller.rect(for: .knob).height
        return (top, slot.height, knob > 0 ? knob : slot.height * scroller.knobProportion, scroll.contentView.bounds.height - topInset)
        #else
        // UIKit's indicator runs 2.5 pt inside the insets and is never shorter than 36 pt
        // (measured on iOS 27); it does not say where it is.
        guard let collection, metrics.height > 0 else { return nil }
        let inset = collection.adjustedContentInset
        let viewport = collection.bounds.height - inset.top - inset.bottom
        let track = viewport - 5
        return (inset.top + 2.5, track, max(36, track * min(1, viewport / metrics.height)), viewport)
        #endif
    }

    /// The grouping was switched: the tiles move to their new places around the one at the top of
    /// the screen, which stays where it is.
    private func regroup() {
        guard let collection, let layout, count > 0 else { return }
        let position = scrollPosition
        let top = max(position.offset, 0)
        var index: Int? = top > 0 ? min(metrics.indices(top, metrics.height).lowerBound, count - 1) : nil
        var below = index.map { metrics.frame($0).minY - top } ?? 0
        // Switching back without scrolling in between returns to exactly where it was: the rows of
        // the two layouts do not line up, so a tile picked afresh each time would creep.
        if let kept, abs(kept.offset - position.offset) < 1 { (index, below) = (kept.index, kept.below) }
        #if os(macOS)
        let viewport = position.viewport
        #else
        let viewport = position.viewport - collection.adjustedContentInset.bottom
        #endif
        layout.anchor = (index, below, position.inset, viewport)
        layout.previous = metrics
        regrouping = true
        let settle: (Bool) -> Void = { [weak self, weak layout] _ in
            MainActor.assumeIsolated {
                layout?.anchor = nil
                layout?.previous = nil
                guard let self else { return }
                self.regrouping = false
                let wanted = self.metrics.offset(keeping: index, below: below)
                if abs(self.scrollPosition.offset - wanted) > 0.5 { self.restoreOffset(wanted) }
                self.kept = (index, below, self.scrollPosition.offset)
                self.syncLoads(scrolled: false)
            }
        }
        #if os(macOS)
        // AppKit leaves the clip view where it was during an animated update, so it is scrolled to
        // the kept place in the same animation as the tiles; a jump at the end otherwise.
        NSAnimationContext.runAnimationGroup { context in
            context.duration = Motion.reduced ? 0 : 0.3
            context.allowsImplicitAnimation = true
            collection.animator().performBatchUpdates({ self.applyMetrics() }, completionHandler: settle)
            if let scroll {
                let clip = scroll.contentView
                let reach = max(-topInset, metrics.height - clip.bounds.height)
                let y = min(max(metrics.offset(keeping: index, below: below) - topInset, -topInset), reach)
                clip.animator().setBoundsOrigin(NSPoint(x: clip.bounds.origin.x, y: y))
            }
        }
        #else
        let update = { collection.performBatchUpdates({ self.applyMetrics() }, completion: settle) }
        if Motion.reduced { UIView.performWithoutAnimation(update) } else { update() }
        #endif
        lastOffset = scrollPosition.offset
        syncLoads(scrolled: false)
    }

    func update(version: Int, count: Int, zoom: Int, grouped: Bool, selected: Set<String>) {
        defer { publishScrub() }
        let layoutChanged = relayout(zoom: zoom)
        if grouped != self.grouped {
            self.grouped = grouped
            if isLoaded, version == self.version, count == self.count { regroup() }
        }
        if version != self.version || count != self.count {
            if version < 3 { Log.launch("grid update count=\(count) version=\(version) width=\(width)") } // LAUNCHDBG
            let key = list == nil ? model.scrollKey : nil
            let switched = key != nil && shownKey != nil && key != shownKey
            if switched, let shownKey { model.scrollOffsets[shownKey] = max(scrollPosition.offset, 0) }
            if key != nil { shownKey = key }
            let sameList = self.version >= 0 && !switched
            let oldCount = self.count
            self.version = version
            self.count = count
            self.selected = selected
            if list == nil, model.headerTitle.isEmpty, !switched { scrollToTop() }
            let regrouped = applyMetrics()
            if sameList, !regrouped {
                // An import adding a photo off screen must not re-create the tiles on screen.
                let before = Set(visibleItems().map(\.key))
                let still = !scrolling
                collection?.resizeItems(from: oldCount, to: count)
                for tile in visibleItems() where tile.index < count {
                    configure(tile, index: tile.index)
                    if still, !tile.key.isEmpty, !before.contains(tile.key) { tile.tileView.fadeIn() }
                }
            } else {
                collection?.reloadData()
            }
            if switched, let key { restoreOffset(model.scrollOffsets[key] ?? 0) }
            #if os(macOS)
            followCursor(sameList: !switched)
            #endif
            reconcileLoads()
            syncLoads(scrolled: false)
            if list == nil, let app = model.app { updateTitle(app: app, offset: max(scrollPosition.offset, 0)) }
        } else if layoutChanged {
            applyMetrics()
            syncLoads(scrolled: false)
        }
        if selected != self.selected {
            self.selected = selected
            refreshSelection()
        }
    }

    private func visibleItems() -> [TileItem] {
        #if os(macOS)
        (collection?.visibleItems() ?? []).compactMap { $0 as? TileItem }
        #else
        (collection?.visibleCells ?? []).compactMap { $0 as? TileItem }
        #endif
    }


    private func refreshSelection() {
        for tile in visibleItems() where !tile.key.isEmpty {
            tile.tileView.select(selecting: selecting, selected: selected.contains(tile.key))
        }
    }

    @discardableResult
    private func relayout(zoom: Int) -> Bool {
        guard let collection else { return false }
        let width = collection.viewportWidth
        guard width > 0 else { return false }
        let widened = width != self.width
        self.width = width
        let columns = max(1, columnsOverride ?? model.app.map { Int($0.gridColumns(width: Double(width), zoom: Int32(zoom))) } ?? 3)
        let cell = floor((width - tileGap * CGFloat(columns - 1)) / CGFloat(columns))
        guard columns != self.columns || cell != self.cell else { return widened }
        self.columns = columns
        self.cell = cell
        Log.info("grid layout width=\(width) columns=\(columns) cell=\(cell)")
        return true
    }

    private func resized() {
        if model.viewing != nil, columns > 0 { return }
        if relayout(zoom: model.zoom(.timeline)) { applyMetrics() }
        syncLoads(scrolled: false)
        publishScrub()
    }

    // MARK: data source

    #if os(macOS)
    func collectionView(_ collectionView: NSCollectionView, numberOfItemsInSection section: Int) -> Int { count }

    func collectionView(_ collectionView: NSCollectionView, viewForSupplementaryElementOfKind kind: NSCollectionView.SupplementaryElementKind, at indexPath: IndexPath) -> NSView {
        let view = collectionView.makeSupplementaryView(ofKind: kind, withIdentifier: GroupHeaderView.identifier, for: indexPath)
        (view as? GroupHeaderView)?.content.title = indexPath.item < metrics.sections.count ? metrics.sections[indexPath.item].title : ""
        return view
    }

    func collectionView(_ collectionView: NSCollectionView, itemForRepresentedObjectAt indexPath: IndexPath) -> NSCollectionViewItem {
        let item = collectionView.makeItem(withIdentifier: Self.identifier, for: indexPath) as! TileItem
        configure(item, index: indexPath.item, placed: true)
        return item
    }
    #else
    func collectionView(_ collectionView: UICollectionView, numberOfItemsInSection section: Int) -> Int { count }

    func collectionView(_ collectionView: UICollectionView, viewForSupplementaryElementOfKind kind: String, at indexPath: IndexPath) -> UICollectionReusableView {
        let view = collectionView.dequeueReusableSupplementaryView(ofKind: kind, withReuseIdentifier: GroupHeaderView.identifier.rawValue, for: indexPath)
        (view as? GroupHeaderView)?.content.title = indexPath.item < metrics.sections.count ? metrics.sections[indexPath.item].title : ""
        return view
    }

    func collectionView(_ collectionView: UICollectionView, cellForItemAt indexPath: IndexPath) -> UICollectionViewCell {
        let item = collectionView.dequeueReusableCell(withReuseIdentifier: Self.identifier.rawValue, for: indexPath) as! TileItem
        configure(item, index: indexPath.item, placed: true)
        return item
    }
    #endif

    /// Draws only what changed: the badges and marks when they did, and the picture only when the
    /// tile is to show another one. A tile whose photo got a new thumbnail keeps the old picture
    /// until the new one is decoded; one now showing another photo is emptied unless that photo's
    /// picture is already decoded. `placed` is set when the collection view puts the tile down: it
    /// fades in only if it lands in the viewport while the grid is still, not when it is prepared
    /// ahead of the viewport (prefetch, AppKit's overdraw) or scrolls in.
    private func configure(_ item: TileItem, index: Int, placed: Bool = false) {
        tiles.add(item)
        item.index = index
        #if os(macOS)
        item.tileView.focus(ringed && cursor?.index == index)
        item.tileView.onPress = { [weak self, weak item] in if let item, item.index >= 0 { self?.clicked(item.index) } }
        #endif
        if placed { item.scrolledIn = scrolling || !onScreen(index) }
        guard let photo = photo(index) else {
            item.thumbHash = nil
            item.key = ""
            item.rendered = nil
            item.tileView.imageLayer.clear()
            item.tileView.decorate(nil, selecting: false, selected: false)
            return
        }
        var look = Hasher()
        look.combine(photo.key)
        look.combine(photo.thumb)
        look.combine(photo.quarterTurns)
        look.combine(photo.stackSize)
        look.combine(photo.isVideo)
        look.combine(photo.pendingStatus)
        look.combine(photo.name)
        let rendered = look.finalize()
        let picture = item.tileView.imageLayer
        item.tileView.select(selecting: selecting, selected: selected.contains(photo.key))
        if item.rendered == rendered, photo.thumb == nil || picture.pictureID == photo.thumb { return }
        item.rendered = rendered
        let samePhoto = item.key == photo.key
        if !samePhoto, !placed { item.scrolledIn = scrolling }
        item.key = photo.key
        item.thumbHash = photo.thumb
        item.tileView.decorate(photo, selecting: selecting, selected: selected.contains(photo.key))
        guard let hash = photo.thumb else {
            if !samePhoto { picture.clear() }
            return
        }
        if picture.pictureID == hash { return }
        if let image = Self.decoded.image(for: hash) {
            picture.show(image, id: hash, scale: displayScale)
        } else {
            if !samePhoto { picture.clear() }
            askAgain(index, hash: hash)
        }
    }

    // MARK: tile loads

    /// The tile at `index` has no picture though its load was delivered: the decoded pictures were
    /// dropped since (iOS empties the cache in the background and when memory is short).
    private func askAgain(_ index: Int, hash: String) {
        guard let collection, let load = loads[index], load.hash == hash, load.delivered else { return }
        loads[index] = nil
        begin(index, visible: visibleRect(collection))
    }

    /// Hands a decoded picture to every tile showing its photo.
    private func deliver(_ image: CGImage, hash: String, scale: CGFloat) {
        for item in tiles.allObjects where item.index >= 0 && item.thumbHash == hash {
            item.tileView.imageLayer.show(image, id: hash, scale: scale, fadeIn: !item.scrolledIn && !scrolling)
        }
    }

    private func indices(_ from: CGFloat, _ to: CGFloat) -> Range<Int> { metrics.indices(from, to) }

    private func rowSpan(_ index: Int) -> (CGFloat, CGFloat) {
        let frame = metrics.frame(index)
        return (frame.minY, frame.maxY)
    }

    private func within(_ index: Int, _ from: CGFloat, _ to: CGFloat) -> Bool {
        let (top, bottom) = rowSpan(index)
        return bottom > from && top < to
    }

    private func onScreen(_ index: Int) -> Bool {
        guard let collection else { return false }
        let visible = visibleRect(collection)
        return within(index, visible.minY, visible.maxY)
    }

    /// Starts, drops and promotes tile requests for where the grid is now. `scrolled` is set for a
    /// scroll (the only time a request is dropped for being far off screen).
    func syncLoads(scrolled: Bool) {
        guard let collection, model.app != nil else { return }
        let visible = visibleRect(collection)
        let height = visible.height
        guard height > 0, count > 0 else { return }
        focus.set(pixels: Double(visible.minY), viewport: Double(height))
        let built = indices(visible.minY - 2 * height, visible.maxY + 2 * height)
        for (index, load) in loads where !built.contains(index) {
            load.cancel()
            loads[index] = nil
        }
        let margin = loader.isFast ? height : 2 * height
        let lowPower = ProcessInfo.processInfo.isLowPowerModeEnabled
        for index in built {
            guard let load = loads[index] else {
                begin(index, visible: visible)
                continue
            }
            if load.done { continue }
            if scrolled, load.ticket != nil, !within(index, visible.minY - margin, visible.maxY + margin) {
                load.pause()
                load.waitingUntilVisible = true
            }
            if load.waitingUntilVisible, within(index, visible.minY, visible.maxY) || (!loader.isFast && !lowPower && within(index, visible.minY - margin, visible.maxY + margin)) { resolve(load) }
            if !loader.isFast, load.ticket != nil, !load.high, within(index, visible.minY, visible.maxY) { resolve(load) }
        }
    }

    private func begin(_ index: Int, visible: CGRect) {
        guard let app = model.app, let photo = photo(index), let hash = photo.thumb else { return }
        let load = loader.load(app: app, index: index, hash: hash, ask: { [weak self] in self?.ask($0) }, loaded: { [weak self] load, _, path in self?.loaded(load, path: path) })
        loads[index] = load
        if let image = Self.decoded.image(for: hash) {
            load.cancel()
            load.done = true
            load.delivered = true
            deliver(image, hash: hash, scale: displayScale)
            return
        }
        // In Low Power Mode a tile off screen leaves what is not on the device until it is on screen.
        if ProcessInfo.processInfo.isLowPowerModeEnabled, !within(index, visible.minY, visible.maxY),
           list != nil || app.cachedThumbnail(index: UInt64(index)) == nil {
            load.waitingUntilVisible = true
            return
        }
        resolve(load)
    }

    private func resolve(_ load: TileLoad) { loader.resolve(load) }

    private func ask(_ load: TileLoad) -> TileTicket? {
        guard let app = model.app, let collection else { return nil }
        let visible = visibleRect(collection)
        let high = within(load.index, visible.minY, visible.maxY)
        load.high = high
        if list == nil { return app.requestThumbnail(index: UInt64(load.index), high: high, sink: load) }
        guard let photo = photo(load.index) else { return nil }
        let frame = metrics.frame(load.index)
        return app.requestGridThumbnail(key: photo.key, high: high, focus: focus, top: Double(frame.minY), left: Double(frame.minX), height: Double(cell), sink: load)
    }

    func loaded(_ load: TileLoad, path: String) {
        guard loads[load.index] === load else { return }
        load.done = true
        load.ticket = nil
        let scale = displayScale
        let (index, hash) = (load.index, load.hash)
        Self.decoded.decode(hash: hash, path: path, maxPixel: max(Int(ceil(cell * scale)), 64)) { image in
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    load.delivered = true
                    guard let self, let image else { return }
                    self.deliver(image, hash: hash, scale: scale)
                    if index == 0 { Log.launch("first thumbnail shown") } // LAUNCHDBG
                }
            }
        }
    }

    /// After a reload: loads whose index now shows another picture are dropped.
    private func reconcileLoads() {
        for (index, load) in loads where photo(index)?.thumb != load.hash {
            load.cancel()
            loads[index] = nil
        }
    }


    // MARK: scrolling

    private func draggedScrollbar(_ dragging: Bool) {
        let now = dragging && list == nil
        if model.draggingScrollbar != now { model.draggingScrollbar = now }
        if !dragging { scrollStopped() }
    }

    #if os(macOS)
    @objc private func liveScrollEnded() { scrollStopped() }
    #endif

    /// The scroll stopped: the finger or the scroll bar let go, a fling came to rest, or no update
    /// came for `scrollStall`. Deferred tiles are asked for at once.
    private func scrollStopped() {
        idle?.cancel()
        idle = nil
        if list != nil {
            loader.stopped()
            return
        }
        guard let app = model.app else { return }
        model.fast = false
        _ = app.scrollEnded()
        loader.setFast(false)
        syncLoads(scrolled: false)
    }

    private var scrolling: Bool { ContinuousClock.now - lastScroll <= .milliseconds(200) }

    @objc private func scrolled() {
        guard let app = model.app else { return }
        if regrouping {
            lastOffset = scrollPosition.offset
            updateTitle(app: app, offset: lastOffset)
            return
        }
        lastScroll = .now
        let position = scrollPosition
        let offset = position.offset
        if list != nil {
            loader.scroll(offset: offset, viewport: position.viewport, stopped: { [weak self] in
                self?.model.fast = false
                self?.syncLoads(scrolled: false)
            })
            model.fast = loader.isFast
        } else {
            let delta = offset - lastOffset
            lastOffset = offset
            let elapsed = ContinuousClock.now - start
            let micros = Int64(elapsed.components.seconds) * 1_000_000 + Int64(elapsed.components.attoseconds / 1_000_000_000_000)
            let update = app.scroll(pixels: Double(offset), viewport: Double(position.viewport), delta: Double(delta), nowMicros: micros)
            model.fast = update.fast
            loader.setFast(update.fast)
            updateTitle(app: app, offset: offset)
            #if os(iOS)
            #endif
            let side = Int(ceil(cell * displayScale))
            for index in update.preload {
                guard let path = app.cachedThumbnail(index: index), let hash = app.photo(index: index)?.thumb else { continue }
                Self.decoded.warm(hash: hash, path: path, maxPixel: side)
            }
            idle?.cancel()
            let work = DispatchWorkItem { [weak self] in self?.scrollStopped() }
            idle = work
            DispatchQueue.main.asyncAfter(deadline: .now() + scrollStall, execute: work)
        }
        syncLoads(scrolled: true)
    }

    /// The header names the month of the photos at the top of the screen, or the range down to the
    /// bottom of it; grouped, only once that month's own header has gone under the bar.
    private func updateTitle(app: PhotosApp, offset: CGFloat) {
        guard count > 0 else { return }
        let position = scrollPosition
        let from = max(offset, 0)
        let showsDate = metrics.section(at: from).map { metrics.headerFrame($0).midY < from } ?? true
        if showsDate != model.headerShowsDate { model.headerShowsDate = showsDate }
        let shown = metrics.indices(from, max(from + position.viewport - position.inset, from + 1))
        let top = min(shown.lowerBound, count - 1)
        let bottom = min(max(top, shown.upperBound - 1), count - 1)
        let title = app.headerTitle(top: UInt64(top), bottom: UInt64(bottom))
        if title != model.headerTitle { model.headerTitle = title }
    }

    // MARK: clicks

    private func keyOf(_ index: Int) -> String? { photo(index)?.key }

    private func clicked(_ index: Int) {
        guard let key = keyOf(index) else { return }
        #if os(macOS)
        place(index, ring: ringed)
        #endif
        if !chosen.isEmpty { selectTile(index) } else if let list { list.open(index) } else { model.openPhoto(index: index, key: key) }
    }

    private func selectTile(_ index: Int) {
        guard let key = keyOf(index) else { return }
        #if os(macOS)
        place(index, ring: ringed)
        range = nil
        #endif
        select(chosen.symmetricDifference([key]))
    }

    private func sweep(_ index: Int) {
        guard let key = keyOf(index) else { return }
        select(chosen.union([key]))
    }

    private func unsweep(_ index: Int) {
        guard let key = keyOf(index) else { return }
        select(chosen.subtracting([key]))
    }

    private func select(_ keys: Set<String>) {
        if let list {
            guard let selection = list.selection else { return }
            selection.wrappedValue = keys
        } else {
            model.selected = keys
        }
        selected = keys
        refreshSelection()
    }

    #if os(macOS)
    // MARK: keyboard and menu

    private func actions(for keys: Set<String>) -> PhotoActions? {
        if let list { return list.actions?(keys) }
        return PhotoActions(model: model, keys: keys, done: { [model] in model.clearSelection() })
    }

    private func pressed(_ event: NSEvent) -> Bool {
        guard count > 0, model.viewing == nil, event.modifierFlags.intersection([.command, .option, .control]).isEmpty else { return false }
        let extending = event.modifierFlags.contains(.shift)
        switch event.keyCode {
        case 123: go({ $0 - 1 }, extending)
        case 124: go({ $0 + 1 }, extending)
        case 125: go({ self.metrics.neighbour(of: $0, below: true) }, extending)
        case 126: go({ self.metrics.neighbour(of: $0, below: false) }, extending)
        case 49, 36, 76:
            guard ringed, let cursor else { return false }
            clicked(cursor.index)
        case 51, 117:
            return deleteKey()
        default: return false
        }
        return true
    }

    /// Moves the cursor; the first arrow key shows it, on the photo clicked or viewed last while
    /// that is on screen, else on the first one in view.
    private func go(_ step: (Int) -> Int, _ extending: Bool) {
        guard let collection else { return }
        let seen = visibleRect(collection)
        guard let from = cursor?.index, from < count, ringed || onScreen(from) else {
            let first = metrics.indices(seen.minY + topInset, seen.maxY).first { metrics.frame($0).minY >= seen.minY + topInset }
            place(first ?? 0, ring: true)
            return
        }
        let to = step(from)
        if to >= 0, to < count {
            if extending { extend(to: to) } else { range = nil; place(to, ring: true) }
        } else {
            place(from, ring: true)
        }
        if let cursor { show(cursor.index) }
    }

    /// Selects from where the range began (the cursor) to `index`, letting go of what an earlier
    /// step of the same range had selected beyond it.
    private func extend(to index: Int) {
        let started = range ?? (min(cursor?.index ?? index, count - 1), [])
        let wanted = Set(min(started.anchor, index)...max(started.anchor, index))
        var keys = chosen
        for i in started.added.subtracting(wanted) { keyOf(i).map { _ = keys.remove($0) } }
        var added = started.added.intersection(wanted)
        for i in wanted.subtracting(added) {
            guard let key = keyOf(i), keys.insert(key).inserted else { continue }
            added.insert(i)
        }
        select(keys)
        place(index, ring: ringed)
        range = (started.anchor, added)
    }

    private func deleteKey() -> Bool {
        var keys = chosen
        if keys.isEmpty, ringed, let cursor { keys = [cursor.key] }
        guard !model.session.isMirror, !keys.isEmpty, let actions = actions(for: keys) else { return false }
        Task { await actions.run(actions.delete.key, facts: nil) }
        return true
    }

    private func place(_ index: Int, ring: Bool) {
        guard let key = keyOf(index) else { return }
        cursor = (index, key)
        ringed = ring
        drawRing()
    }

    private func drawRing() {
        for tile in tiles.allObjects { tile.tileView.focus(ringed && tile.index >= 0 && cursor?.index == tile.index) }
    }

    /// Scrolls just far enough for the tile to be in full view below the header.
    private func show(_ index: Int) {
        guard let scroll else { return }
        let frame = metrics.frame(index)
        let clip = scroll.contentView
        let (top, bottom) = (clip.bounds.minY + topInset, clip.bounds.maxY)
        let y = frame.minY < top ? frame.minY - topInset : frame.maxY > bottom ? frame.maxY - clip.bounds.height : nil
        guard let y else { return }
        clip.scroll(to: NSPoint(x: clip.bounds.minX, y: max(y, -topInset)))
        scroll.reflectScrolledClipView(clip)
    }

    /// The photos changed: the cursor stays on its photo, or, when that one is gone, on the one
    /// that took its place.
    private func followCursor(sameList: Bool) {
        range = nil
        guard sameList, count > 0, let cursor else {
            self.cursor = nil
            return drawRing()
        }
        let found = list.map { list in list.photos.firstIndex { $0.key == cursor.key } } ?? model.app?.indexOf(key: cursor.key).map(Int.init)
        place(min(found ?? cursor.index, count - 1), ring: ringed)
    }

    /// The viewer opened on or moved to `key`, or closed: the grid takes the keys back, with the
    /// cursor on the photo last looked at.
    func viewing(_ key: String?) {
        defer { viewed = key }
        guard key == nil, let viewed, let collection, collection.window != nil else { return }
        let found = list.map { list in list.photos.firstIndex { $0.key == viewed } } ?? model.app?.indexOf(key: viewed).map(Int.init)
        if let found, found < count {
            place(found, ring: ringed)
            if ringed { show(found) }
        }
        DispatchQueue.main.async { [weak collection] in collection?.window?.makeFirstResponder(collection) }
    }

    /// A right click: the actions of the selection when the photo is in it, else of that photo alone.
    private func openMenu(_ index: Int, _ event: NSEvent) {
        guard let app = model.app, let collection, let key = keyOf(index) else { return }
        let selected = chosen
        let keys = selected.contains(key) ? selected : [key]
        guard var actions = actions(for: keys) else { return selectTile(index) }
        if !selected.contains(key) { actions.done = {} }
        let menu = actions
        Task {
            let facts = await app.selectionFacts(keys: Array(keys))
            let before = (cursor, ringed)
            place(index, ring: true)
            ContextMenu.show(menu.menu(facts), at: event, in: collection, choose: { choice in
                Task { await menu.run(choice, facts: facts) }
            }, closed: { [weak self] in
                guard let self else { return }
                (self.cursor, self.ringed) = before
                self.drawRing()
            })
        }
    }
    #endif
}

#if os(iOS)
/// The photo grids on screen, so a photo that opens can grow out of its tile and shrink back into
/// the tile of the photo the viewer then shows, in the grid it was opened from.
@MainActor
enum TileSources {
    static let grids = NSHashTable<Coordinator>.weakObjects()
    private static weak var source: Coordinator?

    static func opening(_ key: String) -> TileItem? {
        source = nil
        for grid in grids.allObjects {
            if let cell = grid.cell(forKey: key) {
                source = grid
                return cell
            }
        }
        return nil
    }

    static func closing(_ key: String?) -> TileItem? {
        guard let key, let source else { return nil }
        return source.reveal(key: key)
    }
}
#endif

