import BunkerliUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif
import BunkerliKit
import SwiftUI

/// A photo tile's picture: the one component every photo tile in the app draws with (the grid,
/// album covers, people's faces, the viewer's ticker and `ThumbView`). It knows which picture it
/// shows (`pictureID`, the thumbnail's content hash, which also names its file, or a crop of it),
/// and asked to show that picture again it draws nothing. A picture that arrives into an empty tile
/// fades in; one that replaces another, or was already decoded, shows at once. Empty, it is hidden.
/// Its frame and quarter turns are applied only when they change.
final class PhotoTileLayer: CALayer {
    private(set) var pictureID: String?
    private var placed: (frame: CGRect, turns: Int)?

    override init() {
        super.init()
        contentsGravity = .resizeAspectFill
        masksToBounds = true
        opacity = 0
        actions = ["contents": NSNull(), "opacity": NSNull(), "transform": NSNull(), "bounds": NSNull(), "position": NSNull()]
    }

    override init(layer: Any) {
        super.init(layer: layer)
    }

    required init?(coder: NSCoder) { fatalError() }

    /// The picture and its fade go to the screen in one transaction: committed apart, the picture
    /// would be drawn in full for a frame before the fade starts from nothing (a flash).
    func show(_ image: CGImage?, id: String?, scale: CGFloat, fadeIn: Bool = false) {
        guard let image, let id else { return clear() }
        if id == pictureID { return }
        let fade = fadeIn && pictureID == nil
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        contentsScale = scale
        contents = image
        opacity = 1
        pictureID = id
        if fade {
            let a = CABasicAnimation(keyPath: "opacity")
            a.fromValue = 0
            a.toValue = 1
            a.duration = 0.2
            add(a, forKey: "fade")
        } else {
            removeAnimation(forKey: "fade")
        }
        CATransaction.commit()
    }

    func clear() {
        guard pictureID != nil || contents != nil else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        removeAnimation(forKey: "fade")
        contents = nil
        opacity = 0
        pictureID = nil
        CATransaction.commit()
    }

    /// Lays the picture over `frame` turned by `turns` quarter turns: its bounds take the unturned
    /// shape, so once turned it fills `frame` exactly.
    func place(in frame: CGRect, turns: Int) {
        let turns = turns & 3
        if let placed, placed.frame == frame, placed.turns == turns { return }
        placed = (frame, turns)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        transform = CATransform3DIdentity
        bounds = CGRect(origin: .zero, size: turns % 2 == 0 ? frame.size : CGSize(width: frame.height, height: frame.width))
        position = CGPoint(x: frame.midX, y: frame.midY)
        #if os(macOS)
        transform = CATransform3DMakeRotation(-CGFloat(turns) * .pi / 2, 0, 0, 1)
        #else
        transform = CATransform3DMakeRotation(CGFloat(turns) * .pi / 2, 0, 0, 1)
        #endif
        CATransaction.commit()
    }
}

/// A view holding one `PhotoTileLayer` over the tile's background, for SwiftUI (`ThumbView`).
final class PhotoTileView: PlatformView {
    let picture = PhotoTileLayer()
    var turns = 0 {
        didSet { if turns != oldValue { placePicture() } }
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        #if os(macOS)
        wantsLayer = true
        layer = stillRootLayer()
        #endif
        root.backgroundColor = Theme.sunkenNS.cgColor
        root.masksToBounds = true
        root.addSublayer(picture)
    }

    required init?(coder: NSCoder) { fatalError() }

    private var root: CALayer {
        #if os(macOS)
        layer!
        #else
        layer
        #endif
    }

    #if os(macOS)
    override func layout() {
        super.layout()
        placePicture()
    }
    #else
    override func layoutSubviews() {
        super.layoutSubviews()
        placePicture()
    }
    #endif

    private func placePicture() { picture.place(in: bounds, turns: turns) }
}

private func decodedThumbnail(_ hash: String) -> CGImage? { Coordinator.decoded.image(for: hash) }
private func decodedThumbnail(_ hash: String, maxPixel: Int) -> CGImage? { Coordinator.decoded.image(for: hash, maxPixel: maxPixel) }

/// What one `ThumbView` asked for, and its request: cancelled when the view goes away or asks for
/// another photo.
@MainActor
final class ThumbRequest {
    var key: String?
    var wanted: String?
    var task: Task<Void, Never>?
}

/// A photo's thumbnail in SwiftUI (the map's, trips', the viewer's stack strip): a `PhotoTileView`,
/// so it draws exactly as the grid's tiles do; at once when already decoded, otherwise the
/// background until it arrives, then fading in.
@MainActor
struct ThumbView {
    let model: PhotosModel
    let key: String
    var thumbHash: String? = nil
    var side: CGFloat = 200
    var turns: Int64 = 0

    func makeCoordinator() -> ThumbRequest { ThumbRequest() }

    private func update(_ view: PhotoTileView, _ request: ThumbRequest) {
        view.turns = Int(turns & 3)
        let wanted = key + "/" + (thumbHash ?? "")
        guard request.wanted != wanted else { return }
        request.wanted = wanted
        let samePhoto = request.key == key
        request.key = key
        request.task?.cancel()
        request.task = nil
        if let hash = thumbHash {
            if view.picture.pictureID == hash { return }
            if let image = decodedThumbnail(hash, maxPixel: Int(side * screenScale)) {
                view.picture.show(image, id: hash, scale: screenScale)
                return
            }
        }
        if let hash = thumbHash, let smaller = decodedThumbnail(hash) {
            view.picture.show(smaller, id: hash + "/smaller", scale: screenScale)
        } else if !samePhoto {
            view.picture.clear()
        }
        guard let app = model.app else { return }
        let (key, side) = (key, side)
        request.task = Task { [weak view] in
            guard let loaded = await loadThumbnailImage(app: app, key: key, side: side), !Task.isCancelled, let view else { return }
            view.picture.show(loaded.image, id: loaded.hash, scale: screenScale, fadeIn: true)
        }
    }

    private static func dismantle(_ request: ThumbRequest) {
        request.task?.cancel()
        request.task = nil
        request.wanted = nil
        request.key = nil
    }
}

#if os(macOS)
extension ThumbView: NSViewRepresentable {
    func makeNSView(context: Context) -> PhotoTileView { PhotoTileView() }
    func updateNSView(_ view: PhotoTileView, context: Context) { update(view, context.coordinator) }
    static func dismantleNSView(_ view: PhotoTileView, coordinator: ThumbRequest) { dismantle(coordinator) }
}
#else
extension ThumbView: UIViewRepresentable {
    func makeUIView(context: Context) -> PhotoTileView { PhotoTileView() }
    func updateUIView(_ view: PhotoTileView, context: Context) { update(view, context.coordinator) }
    static func dismantleUIView(_ view: PhotoTileView, coordinator: ThumbRequest) { dismantle(coordinator) }
}
#endif
