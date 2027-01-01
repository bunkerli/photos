import BunkerliUI
#if os(iOS)
import BunkerliKit
import SwiftUI
import UIKit

/// The viewer's ticker (iOS Photos' scrubber): a row of small thumbnails with the photo on show
/// centred and taller than the rest; dragging it scrubs through the photos, a tap jumps to one. A
/// collection view of layer-backed cells, so scrubbing through thousands of photos costs no SwiftUI
/// layout: each cell takes its picture from the decoded cache or asks for it at low priority, and
/// drops the request as it scrolls away.
struct PhotoTicker: UIViewRepresentable {
    let model: PhotosModel
    let count: Int
    let version: Int
    let current: Int
    let onScrub: (Int) -> Void
    let onScrubbing: (Bool) -> Void
    let onSelect: (Int) -> Void

    func makeUIView(context: Context) -> TickerView {
        TickerView()
    }

    func updateUIView(_ view: TickerView, context: Context) {
        view.model = model
        view.onScrub = onScrub
        view.onScrubbing = onScrubbing
        view.onSelect = onSelect
        view.update(count: count, version: version, current: current)
    }
}

final class TickerCell: UICollectionViewCell {
    static let identifier = "ticker"
    static let width: CGFloat = 26
    static let normal: CGFloat = 30
    static let tall: CGFloat = 42

    let picture = PhotoTileLayer()
    private let backing = CALayer()
    var turns = 0 {
        didSet { if turns != oldValue { place() } }
    }
    var index = -1
    var key = ""
    var thumbHash: String?
    var ticket: TileTicket?
    var marked = false {
        didSet { if marked != oldValue { place() } }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        backing.masksToBounds = true
        backing.cornerRadius = 3
        backing.backgroundColor = Theme.sunkenNS.cgColor
        backing.actions = ["bounds": NSNull(), "position": NSNull()]
        backing.addSublayer(picture)
        contentView.layer.addSublayer(backing)
        isAccessibilityElement = true
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        place()
    }

    override func prepareForReuse() {
        super.prepareForReuse()
        cancel()
        index = -1
        key = ""
        thumbHash = nil
    }

    func cancel() {
        ticket?.cancel()
        ticket = nil
    }

    private func place() {
        let height = marked ? Self.tall : Self.normal
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        backing.bounds = CGRect(x: 0, y: 0, width: Self.width, height: height)
        backing.position = CGPoint(x: contentView.bounds.midX, y: contentView.bounds.midY)
        CATransaction.commit()
        picture.place(in: CGRect(x: 0, y: 0, width: Self.width, height: height), turns: turns)
    }
}

final class TickerView: UIView, UICollectionViewDataSource, UICollectionViewDelegate {
    weak var model: PhotosModel?
    var onScrub: (Int) -> Void = { _ in }
    var onScrubbing: (Bool) -> Void = { _ in }
    var onSelect: (Int) -> Void = { _ in }

    private let layout = UICollectionViewFlowLayout()
    private let collection: UICollectionView
    private static let spacing: CGFloat = 2
    private var pitch: CGFloat { TickerCell.width + Self.spacing }
    private var count = 0
    private var version = -1
    private var highlightedIndex = -1
    private var dragging = false
    private var laidOutWidth: CGFloat = 0

    override init(frame: CGRect) {
        layout.scrollDirection = .horizontal
        layout.minimumLineSpacing = Self.spacing
        layout.minimumInteritemSpacing = 0
        layout.itemSize = CGSize(width: TickerCell.width, height: TickerCell.tall)
        collection = UICollectionView(frame: .zero, collectionViewLayout: layout)
        super.init(frame: frame)
        collection.backgroundColor = .clear
        collection.showsHorizontalScrollIndicator = false
        collection.decelerationRate = .normal
        collection.contentInsetAdjustmentBehavior = .never
        collection.register(TickerCell.self, forCellWithReuseIdentifier: TickerCell.identifier)
        collection.dataSource = self
        collection.delegate = self
        addSubview(collection)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        collection.frame = bounds
        if bounds.width != laidOutWidth {
            laidOutWidth = bounds.width
            let inset = max((bounds.width - TickerCell.width) / 2, 0)
            layout.sectionInset = UIEdgeInsets(top: 0, left: inset, bottom: 0, right: inset)
            layout.itemSize = CGSize(width: TickerCell.width, height: bounds.height)
            layout.invalidateLayout()
            centre(on: max(highlightedIndex, 0), animated: false)
        }
    }

    /// What the viewer says is on show; the ticker follows it unless it is the one being dragged.
    func update(count: Int, version: Int, current: Int) {
        if count != self.count || version != self.version {
            let reload = count != self.count
            self.count = count
            self.version = version
            if reload { collection.reloadData() } else { collection.visibleCells.forEach { configure($0 as! TickerCell, at: ($0 as! TickerCell).index) } }
        }
        guard !dragging, !collection.isDecelerating else { return }
        if current != highlightedIndex {
            let first = highlightedIndex < 0
            highlight(current)
            centre(on: current, animated: !first && window != nil)
        }
    }

    private func highlight(_ index: Int) {
        highlightedIndex = index
        for case let cell as TickerCell in collection.visibleCells { cell.marked = cell.index == index }
    }

    private func centre(on index: Int, animated: Bool) {
        guard count > 0 else { return }
        let x = CGFloat(min(max(index, 0), count - 1)) * pitch
        if abs(collection.contentOffset.x - x) > 0.5 { collection.setContentOffset(CGPoint(x: x, y: 0), animated: animated) }
    }

    // MARK: data

    func collectionView(_ collectionView: UICollectionView, numberOfItemsInSection section: Int) -> Int { count }

    func collectionView(_ collectionView: UICollectionView, cellForItemAt indexPath: IndexPath) -> UICollectionViewCell {
        let cell = collectionView.dequeueReusableCell(withReuseIdentifier: TickerCell.identifier, for: indexPath) as! TickerCell
        configure(cell, at: indexPath.item)
        return cell
    }

    private func configure(_ cell: TickerCell, at index: Int) {
        cell.index = index
        cell.accessibilityLabel = "tick \(index)"
        cell.marked = index == highlightedIndex
        guard let model, let photo = model.viewerPhoto(index) else {
            cell.cancel()
            cell.key = ""
            cell.thumbHash = nil
            cell.picture.clear()
            return
        }
        if cell.key == photo.key, cell.thumbHash == photo.thumb { return }
        let samePhoto = cell.key == photo.key
        cell.cancel()
        cell.key = photo.key
        cell.thumbHash = photo.thumb
        cell.turns = Int(photo.quarterTurns & 3)
        guard let hash = photo.thumb else {
            if !samePhoto { cell.picture.clear() }
            return
        }
        if cell.picture.pictureID == hash { return }
        if let image = Coordinator.decoded.image(for: hash) {
            cell.picture.show(image, id: hash, scale: UIScreen.main.scale)
            return
        }
        if !samePhoto { cell.picture.clear() }
        guard let app = model.app else { return }
        let key = photo.key
        let side = Int(ceil(TickerCell.tall * 2 * UIScreen.main.scale))
        let sink = OneThumb { [weak cell] hash, path in
            guard let hash, let path else { return }
            Coordinator.decoded.decode(hash: hash, path: path, maxPixel: side) { image in
                DispatchQueue.main.async {
                    guard let image, let cell, cell.key == key, cell.thumbHash == hash else { return }
                    cell.picture.show(image, id: hash, scale: UIScreen.main.scale)
                }
            }
        }
        DispatchQueue.global(qos: .utility).async { [weak cell] in
            let ticket = app.requestBrowseThumbnail(key: key, high: false, sink: sink)
            DispatchQueue.main.async {
                guard let cell, cell.key == key else { ticket.cancel(); return }
                cell.ticket = ticket
            }
        }
    }

    func collectionView(_ collectionView: UICollectionView, didEndDisplaying cell: UICollectionViewCell, forItemAt indexPath: IndexPath) {
        (cell as? TickerCell)?.cancel()
    }

    func collectionView(_ collectionView: UICollectionView, didSelectItemAt indexPath: IndexPath) {
        highlight(indexPath.item)
        centre(on: indexPath.item, animated: true)
        onSelect(indexPath.item)
    }

    // MARK: scrubbing

    func scrollViewWillBeginDragging(_ scrollView: UIScrollView) {
        dragging = true
        onScrubbing(true)
    }

    func scrollViewDidScroll(_ scrollView: UIScrollView) {
        guard dragging || scrollView.isDecelerating, count > 0 else { return }
        let index = min(max(Int((scrollView.contentOffset.x / pitch).rounded()), 0), count - 1)
        guard index != highlightedIndex else { return }
        highlight(index)
        onScrub(index)
    }

    func scrollViewWillEndDragging(_ scrollView: UIScrollView, withVelocity velocity: CGPoint, targetContentOffset: UnsafeMutablePointer<CGPoint>) {
        targetContentOffset.pointee.x = (targetContentOffset.pointee.x / pitch).rounded() * pitch
    }

    func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate decelerate: Bool) {
        if !decelerate { finishScrub() }
    }

    func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) {
        finishScrub()
    }

    private func finishScrub() {
        dragging = false
        onScrubbing(false)
    }
}
#endif
