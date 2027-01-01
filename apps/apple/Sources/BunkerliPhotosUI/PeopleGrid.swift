import BunkerliUI
import BunkerliKit
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

private let maxExtent: CGFloat = 128
private let gap: CGFloat = Theme.Space.md
private let defaultAvatar: CGFloat = 96

/// The people grid's text at a text size: the tiles' name and count, the hidden-people row and
/// its note, with their line heights.
struct PeopleText: Equatable {
    var type: DynamicTypeSize = .large
    /// The face's side: 96 pt at zoom 0, growing and shrinking with the tiles.
    var avatar: CGFloat = defaultAvatar
    /// A name, or the fainter, larger "Unnamed person".
    func nameFont(named: Bool) -> PlatformFont { (named ? Theme.Text.row : Theme.Text.body).platformFont(type) }
    var countFont: PlatformFont { Theme.Text.data.platformFont(type) }
    var labelFont: PlatformFont { Theme.Text.row.platformFont(type) }
    var noteFont: PlatformFont { Theme.Text.body.platformFont(type) }
    var nameLine: CGFloat { Theme.Text.body.scaled(20, type) }
    var countLine: CGFloat { Theme.Text.data.scaled(17, type) }
    var labelLine: CGFloat { Theme.Text.row.scaled(20, type) }
    var noteLine: CGFloat { Theme.Text.body.scaled(22, type) }
    /// A tile: the face, the name and the count, 150 pt at the default size.
    var tile: CGFloat { avatar + Theme.Space.sm + nameLine + countLine + 9 }
}

/// A person's tile (`_peopleGrid`'s item): a 96 pt round face, the name (or "Unnamed person",
/// fainter) and how many photos.
final class PersonTileView: LayerView {
    let ring = CALayer()
    let face = PhotoTileLayer()
    private let placeholder = CALayer()
    private let selectMark = CALayer()
    let name = TileLabel()
    let count = TileLabel()
    var text = PeopleText() {
        didSet {
            guard text != oldValue else { return }
            count.font = text.countFont
            setNeedsRelayout()
        }
    }
    private static let selectOn = circle("checkmark", tint: Theme.backgroundNS, fill: Theme.cipherNS)
    private static let selectOff = circle("", tint: .clear, fill: Theme.scrimNS, stroke: Theme.onScrimNS)

    override init(frame: CGRect) {
        super.init(frame: frame)
        ring.masksToBounds = true
        ring.borderWidth = 1
        root.addSublayer(ring)
        placeholder.contentsGravity = .center
        ring.addSublayer(placeholder)
        ring.addSublayer(face)
        selectMark.isHidden = true
        root.addSublayer(selectMark)
        name.align = .center
        count.align = .center
        count.font = text.countFont
        count.textColor = Theme.tertiaryLabelNS
        addSubview(name)
        addSubview(count)
        recolor()
    }

    required init?(coder: NSCoder) { fatalError() }

    override func applyColors() {
        ring.backgroundColor = cg(Theme.raisedNS)
        ring.borderColor = cg(Theme.hairlineStrongNS)
        placeholder.contents = tintedSymbol("person.2", pointSize: defaultAvatar * 0.3, color: Theme.tertiaryLabelNS, in: self)
    }

    override func layoutLayers() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        placeholder.contentsScale = symbolScale
        let avatar = text.avatar
        ring.cornerRadius = avatar / 2
        ring.frame = CGRect(x: (bounds.width - avatar) / 2, y: 0, width: avatar, height: avatar)
        placeholder.frame = ring.bounds
        face.place(in: ring.bounds, turns: faceTurns)
        selectMark.frame = CGRect(x: ring.frame.maxX - 26, y: ring.frame.maxY - 26, width: 26, height: 26)
        CATransaction.commit()
        name.frame = CGRect(x: 0, y: avatar + Theme.Space.sm, width: bounds.width, height: text.nameLine)
        count.frame = CGRect(x: 0, y: avatar + Theme.Space.sm + text.nameLine, width: bounds.width, height: text.countLine)
    }

    func show(_ person: PersonInfo) {
        name.stringValue = person.named ? person.name ?? "" : "Unnamed person"
        name.font = text.nameFont(named: person.named)
        name.textColor = person.named ? Theme.labelNS : Theme.tertiaryLabelNS
        count.stringValue = "\(person.photos)"
        describe("\(person.named ? person.name ?? "" : "Unnamed"), \(person.photos) appearances")
        #if os(iOS)
        accessibilityTraits = .button
        #else
        setAccessibilityRole(.button)
        #endif
    }

    private var faceTurns = 0

    /// Draws face `id` (the cover photo and its face box) through the tile's `PhotoTileLayer`: the
    /// same face again draws nothing.
    func showFace(_ image: CGImage?, id: String?, turns: Int64, scale: CGFloat, fadeIn: Bool = false) {
        if image != nil, faceTurns != Int(turns & 3) {
            faceTurns = Int(turns & 3)
            face.place(in: ring.bounds, turns: faceTurns)
        }
        face.show(image, id: id, scale: scale, fadeIn: fadeIn)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        placeholder.isHidden = face.pictureID != nil
        CATransaction.commit()
    }

    func select(selecting: Bool, selected: Bool) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        selectMark.isHidden = !selecting
        selectMark.contents = selected ? Self.selectOn : Self.selectOff
        CATransaction.commit()
    }
}

#if os(macOS)
final class PersonTileItem: NSCollectionViewItem {
    var tileView: PersonTileView { view as! PersonTileView }
    override func loadView() { view = PersonTileView() }
    var person = ""
    var wanted: String?
    var ticket: TileLoad?

    func cancel() {
        ticket?.cancel()
        ticket = nil
    }

    override func prepareForReuse() {
        super.prepareForReuse()
        cancel()
    }
}
#else
final class PersonTileItem: UICollectionViewCell {
    let tileView = PersonTileView()
    var person = ""
    var wanted: String?
    var ticket: TileLoad?

    override init(frame: CGRect) {
        super.init(frame: frame)
        tileView.frame = contentView.bounds
        tileView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        contentView.addSubview(tileView)
    }

    required init?(coder: NSCoder) { fatalError() }

    func cancel() {
        ticket?.cancel()
        ticket = nil
    }

    override func prepareForReuse() {
        super.prepareForReuse()
        cancel()
    }
}
#endif

/// The row between the people and the hidden ones: "Hidden People · N", which opens and closes
/// them, or the line that says none are shown.
final class PeopleHeaderContent: LayerView {
    let label = TileLabel()
    private let chevron = CALayer()
    let note = TileLabel()
    private var expanded = false
    var text = PeopleText() {
        didSet {
            guard text != oldValue else { return }
            label.font = text.labelFont
            note.font = text.noteFont
            setNeedsRelayout()
        }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        label.font = text.labelFont
        note.font = text.noteFont
        note.textColor = Theme.tertiaryLabelNS
        chevron.contentsGravity = .center
        root.addSublayer(chevron)
        addSubview(label)
        addSubview(note)
        recolor()
    }

    required init?(coder: NSCoder) { fatalError() }

    override func applyColors() {
        chevron.contents = tintedSymbol(expanded ? "chevron.down" : "chevron.right", pointSize: 12, weight: .medium, color: Theme.secondaryLabelNS, in: self)
    }

    func show(toggle: String?, expanded: Bool, note text: String?) {
        self.expanded = expanded
        label.isHidden = toggle == nil
        chevron.isHidden = toggle == nil
        label.stringValue = toggle ?? ""
        note.isHidden = text == nil
        note.stringValue = text ?? ""
        recolor()
        describe(toggle.map { "\(expanded ? "Collapse" : "Expand") \($0)" })
        setNeedsRelayout()
    }

    override func layoutLayers() {
        let x = Theme.Space.lg
        let width = bounds.width - x * 2
        chevron.contentsScale = symbolScale
        if !note.isHidden && label.isHidden {
            note.frame = CGRect(x: x, y: Theme.Space.lg, width: width, height: text.noteLine)
            return
        }
        let y = Theme.Space.xl + Theme.Space.sm
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        chevron.frame = CGRect(x: x, y: y, width: 16, height: text.labelLine)
        CATransaction.commit()
        label.frame = CGRect(x: x + 16 + Theme.Space.sm, y: y, width: width - 24, height: text.labelLine)
        note.frame = CGRect(x: x, y: y + text.labelLine + Theme.Space.sm + Theme.Space.md, width: width, height: text.noteLine)
    }
}

#if os(macOS)
final class PeopleSectionHeader: NSView, NSCollectionViewElement {
    let content = PeopleHeaderContent()
    override init(frame: NSRect) {
        super.init(frame: frame)
        content.autoresizingMask = [.width, .height]
        content.frame = bounds
        addSubview(content)
    }
    required init?(coder: NSCoder) { fatalError() }
}
#else
final class PeopleSectionHeader: UICollectionReusableView {
    let content = PeopleHeaderContent()
    override init(frame: CGRect) {
        super.init(frame: frame)
        content.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        content.frame = bounds
        addSubview(content)
    }
    required init?(coder: NSCoder) { fatalError() }
}
#endif

/// The people tiles (`_grid` of `PeopleBody`): columns at most 128 pt wide and 150 pt tall, 12 pt
/// apart; the hidden people after a toggle row. The same selectable grid as the photos and albums.
@MainActor
struct PeopleGrid {
    let model: PhotosModel
    let people: [PersonInfo]
    let hidden: [PersonInfo]
    let hiddenExpanded: Bool
    let selected: Set<String>
    let open: (String) -> Void
    let toggle: (String) -> Void
    let insert: (String) -> Void
    var remove: (String) -> Void = { _ in }
    let clear: () -> Void
    let selectAll: () -> Void
    let toggleHidden: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    func makeCoordinator() -> PeopleGridCoordinator { PeopleGridCoordinator(model: model) }

    fileprivate func make(_ coordinator: PeopleGridCoordinator) -> GridHost {
        let layout = GridFlowLayout()
        layout.minimumInteritemSpacing = gap
        layout.minimumLineSpacing = gap
        let made = makeGridHost(coordinator, layout: layout, resized: { [weak coordinator] in coordinator?.resized() }) { collection in
            #if os(macOS)
            collection.register(PersonTileItem.self, forItemWithIdentifier: PeopleGridCoordinator.identifier)
            collection.register(PeopleSectionHeader.self, forSupplementaryViewOfKind: NSCollectionView.elementKindSectionHeader, withIdentifier: PeopleGridCoordinator.headerIdentifier)
            #else
            collection.register(PersonTileItem.self, forCellWithReuseIdentifier: PeopleGridCoordinator.identifier.rawValue)
            collection.register(PeopleSectionHeader.self, forSupplementaryViewOfKind: UICollectionView.elementKindSectionHeader, withReuseIdentifier: PeopleGridCoordinator.headerIdentifier.rawValue)
            #endif
        }
        coordinator.attach(collection: made.collection, layout: layout)
        return made.host
    }

    fileprivate func update(_ c: PeopleGridCoordinator) {
        c.open = open
        c.toggle = toggle
        c.insert = insert
        c.remove = remove
        c.clear = clear
        c.selectAll = selectAll
        c.toggleHidden = toggleHidden
        c.update(people: people, hidden: hidden, expanded: hiddenExpanded, zoom: model.zoom(.people), selected: selected, text: PeopleText(type: typeSize))
    }
}

#if os(macOS)
extension PeopleGrid: NSViewRepresentable {
    func makeNSView(context: Context) -> GridHost { make(context.coordinator) }
    func updateNSView(_ host: GridHost, context: Context) { update(context.coordinator) }
}
#else
extension PeopleGrid: UIViewRepresentable {
    func makeUIView(context: Context) -> GridHost { make(context.coordinator) }
    func updateUIView(_ host: GridHost, context: Context) {
        host.follow(refresh: context.environment.refresh)
        update(context.coordinator)
    }
}
#endif

@MainActor
final class PeopleGridCoordinator: NSObject, GridDataSource {
    static let identifier = GridIdentifier("person")
    static let headerIdentifier = GridIdentifier("peopleHeader")

    let model: PhotosModel
    var open: (String) -> Void = { _ in }
    var toggle: (String) -> Void = { _ in }
    var insert: (String) -> Void = { _ in }
    var remove: (String) -> Void = { _ in }
    var clear: () -> Void = {}
    var selectAll: () -> Void = {}
    var toggleHidden: () -> Void = {}
    private weak var collection: SelectableCollectionView?
    private var layout: GridFlowLayout?
    private var people: [PersonInfo] = []
    private var hidden: [PersonInfo] = []
    private var expanded = false
    private var selected: Set<String> = []
    private var width: CGFloat = 0
    private var zoom = 0
    private var text = PeopleText()
    private let loader = TileLoader()

    init(model: PhotosModel) { self.model = model }

    func attach(collection: SelectableCollectionView, layout: GridFlowLayout) {
        self.collection = collection
        loader.follow(collection)
        self.layout = layout
        collection.flatten = { [weak self] path in path.section == 0 ? path.item : (self?.people.count ?? 0) + path.item }
        collection.onClick = { [weak self] i in
            guard let self, let id = self.id(i) else { return }
            if self.selected.isEmpty { self.open(id) } else { self.toggle(id) }
        }
        collection.onSelect = { [weak self] i in
            guard let self, let id = self.id(i) else { return }
            self.toggle(id)
        }
        collection.onSweep = { [weak self] i in
            guard let self, let id = self.id(i) else { return }
            self.insert(id)
        }
        collection.onUnsweep = { [weak self] i in
            guard let self, let id = self.id(i) else { return }
            self.remove(id)
        }
        collection.isSelected = { [weak self] i in
            guard let self, let id = self.id(i) else { return false }
            return self.selected.contains(id)
        }
        collection.onEmpty = { [weak self] in self?.clear() }
        collection.onSelectAll = { [weak self] in self?.selectAll() }
        collection.onBackground = { [weak self] point in
            guard let self, let frame = self.collection?.headerFrame(section: 1), frame.contains(point) else { return false }
            self.toggleHidden()
            return true
        }
    }

    private var shown: [PersonInfo] { people + (expanded ? hidden : []) }

    private func id(_ i: Int) -> String? { i >= 0 && i < shown.count ? shown[i].id : nil }

    func update(people: [PersonInfo], hidden: [PersonInfo], expanded: Bool, zoom: Int, selected: Set<String>, text: PeopleText) {
        let resized = text.type != self.text.type || zoom != self.zoom
        if resized {
            self.text.type = text.type
            self.zoom = zoom
            width = 0
        }
        if relayout(), resized { collection?.invalidateGrid() }
        let changed = resized || people != self.people || hidden != self.hidden || expanded != self.expanded
        let selectionChanged = selected != self.selected
        self.people = people
        self.hidden = hidden
        self.expanded = expanded
        self.selected = selected
        if changed {
            collection?.reloadData()
            return
        }
        guard selectionChanged, let collection else { return }
        for case let item as PersonTileItem in collection.visibleCellItems {
            item.tileView.select(selecting: !selected.isEmpty, selected: selected.contains(item.person))
        }
    }

    @discardableResult
    private func relayout() -> Bool {
        guard let collection, let layout else { return false }
        let width = collection.viewportWidth
        guard width > 0, width != self.width else { return false }
        self.width = width
        let inner = width - Theme.Space.lg * 2
        let base = max(1, Int(ceil((inner + gap) / (maxExtent + gap))))
        let columns = model.columns(.people, base: base)
        let side = floor((inner - gap * CGFloat(columns - 1)) / CGFloat(columns))
        let baseSide = floor((inner - gap * CGFloat(base - 1)) / CGFloat(base))
        text.avatar = min(side, (defaultAvatar * side / baseSide).rounded())
        layout.itemSize = CGSize(width: side, height: text.tile)
        return true
    }

    func resized() {
        let avatar = text.avatar
        guard relayout() else { return }
        collection?.invalidateGrid()
        guard text.avatar != avatar, let collection else { return }
        for case let item as PersonTileItem in collection.visibleCellItems { item.tileView.text = text }
    }

    private func headerHeight(_ section: Int, width: CGFloat) -> CGSize {
        if section == 0 { return people.isEmpty ? CGSize(width: width, height: text.noteLine + Theme.Space.lg * 2) : .zero }
        let note = expanded && hidden.isEmpty
        return CGSize(width: width, height: Theme.Space.xl + Theme.Space.sm * 2 + text.labelLine + Theme.Space.md + (note ? text.noteLine + Theme.Space.sm : 0))
    }

    private func inset(_ section: Int) -> PlatformEdgeInsets {
        PlatformEdgeInsets(top: section == 0 ? Theme.Space.lg : Theme.Space.md, left: Theme.Space.lg, bottom: section == 0 ? 0 : Theme.Space.lg, right: Theme.Space.lg)
    }

    private func fill(_ header: PeopleSectionHeader, section: Int) {
        header.content.text = text
        if section == 0 {
            header.content.show(toggle: nil, expanded: false, note: "All people are hidden")
        } else {
            header.content.show(toggle: "Hidden People · \(hidden.count)", expanded: expanded, note: expanded && hidden.isEmpty ? "No hidden people" : nil)
        }
    }

    private func person(_ path: IndexPath) -> PersonInfo { path.section == 0 ? people[path.item] : hidden[path.item] }

    #if os(macOS)
    func numberOfSections(in collectionView: NSCollectionView) -> Int { 2 }

    func collectionView(_ collectionView: NSCollectionView, numberOfItemsInSection section: Int) -> Int {
        section == 0 ? people.count : (expanded ? hidden.count : 0)
    }

    func collectionView(_ collectionView: NSCollectionView, layout collectionViewLayout: NSCollectionViewLayout, insetForSectionAt section: Int) -> NSEdgeInsets { inset(section) }

    func collectionView(_ collectionView: NSCollectionView, layout collectionViewLayout: NSCollectionViewLayout, referenceSizeForHeaderInSection section: Int) -> NSSize {
        headerHeight(section, width: collectionView.bounds.width)
    }

    func collectionView(_ collectionView: NSCollectionView, viewForSupplementaryElementOfKind kind: NSCollectionView.SupplementaryElementKind, at indexPath: IndexPath) -> NSView {
        let header = collectionView.makeSupplementaryView(ofKind: kind, withIdentifier: Self.headerIdentifier, for: indexPath) as! PeopleSectionHeader
        fill(header, section: indexPath.section)
        return header
    }

    func collectionView(_ collectionView: NSCollectionView, itemForRepresentedObjectAt indexPath: IndexPath) -> NSCollectionViewItem {
        let item = collectionView.makeItem(withIdentifier: Self.identifier, for: indexPath) as! PersonTileItem
        configure(item, person(indexPath))
        return item
    }

    func collectionView(_ collectionView: NSCollectionView, didEndDisplaying item: NSCollectionViewItem, forRepresentedObjectAt indexPath: IndexPath) {
        (item as? PersonTileItem)?.cancel()
    }
    #else
    func numberOfSections(in collectionView: UICollectionView) -> Int { 2 }

    func collectionView(_ collectionView: UICollectionView, numberOfItemsInSection section: Int) -> Int {
        section == 0 ? people.count : (expanded ? hidden.count : 0)
    }

    func collectionView(_ collectionView: UICollectionView, layout collectionViewLayout: UICollectionViewLayout, insetForSectionAt section: Int) -> UIEdgeInsets { inset(section) }

    func collectionView(_ collectionView: UICollectionView, layout collectionViewLayout: UICollectionViewLayout, referenceSizeForHeaderInSection section: Int) -> CGSize {
        headerHeight(section, width: collectionView.bounds.width)
    }

    func collectionView(_ collectionView: UICollectionView, viewForSupplementaryElementOfKind kind: String, at indexPath: IndexPath) -> UICollectionReusableView {
        let header = collectionView.dequeueReusableSupplementaryView(ofKind: kind, withReuseIdentifier: Self.headerIdentifier.rawValue, for: indexPath) as! PeopleSectionHeader
        fill(header, section: indexPath.section)
        return header
    }

    func collectionView(_ collectionView: UICollectionView, cellForItemAt indexPath: IndexPath) -> UICollectionViewCell {
        let item = collectionView.dequeueReusableCell(withReuseIdentifier: Self.identifier.rawValue, for: indexPath) as! PersonTileItem
        configure(item, person(indexPath))
        return item
    }

    func collectionView(_ collectionView: UICollectionView, didEndDisplaying cell: UICollectionViewCell, forItemAt indexPath: IndexPath) {
        (cell as? PersonTileItem)?.cancel()
    }
    #endif

    /// Faces already cropped, by cover photo and face box, so a tile that comes back draws at once.
    private static let faces: NSCache<NSString, FaceCrop> = {
        let cache = NSCache<NSString, FaceCrop>()
        cache.countLimit = 500
        return cache
    }()

    private func configure(_ item: PersonTileItem, _ person: PersonInfo) {
        let view = item.tileView
        item.person = person.id
        view.text = text
        view.show(person)
        view.select(selecting: !selected.isEmpty, selected: selected.contains(person.id))
        let wanted = person.coverKey.map { "\($0)/\(person.coverBox ?? [])@\(Int(text.avatar))" }
        if view.face.pictureID != nil, view.face.pictureID == wanted { item.wanted = wanted; return }
        if item.wanted == wanted && item.ticket != nil { return }
        item.cancel()
        item.wanted = wanted
        let scale = collection?.scale ?? 2
        guard let wanted, let app = model.app, let key = person.coverKey, let box = person.coverBox else {
            view.showFace(nil, id: nil, turns: 0, scale: scale)
            return
        }
        let turns = person.coverTurns
        if let crop = Self.faces.object(forKey: wanted as NSString) {
            view.showFace(crop.image, id: wanted, turns: turns, scale: scale)
            return
        }
        view.showFace(nil, id: nil, turns: 0, scale: scale)
        let maxPixel = Int(ceil(text.avatar * scale * 3))
        let sink: @Sendable (String, String) -> Void = { [weak item] hash, path in
            Coordinator.decoded.decode(hash: hash, path: path, maxPixel: maxPixel) { image in
                let crop = image.flatMap { faceCrop($0, box: box) }
                DispatchQueue.main.async {
                    MainActor.assumeIsolated {
                        guard let crop else { return }
                        Self.faces.setObject(FaceCrop(crop), forKey: wanted as NSString)
                        guard let item, item.wanted == wanted else { return }
                        item.tileView.showFace(crop, id: wanted, turns: turns, scale: scale, fadeIn: true)
                    }
                }
            }
        }
        item.ticket = loader.request(app: app, key: key, high: true, loaded: sink)
    }
}

private final class FaceCrop {
    let image: CGImage
    init(_ image: CGImage) { self.image = image }
}
