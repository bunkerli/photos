#if os(macOS)
import AppKit
#else
import UIKit
#endif
import ImageIO

/// Decoded thumbnails, keyed by their content hash, so a tile that comes back is drawn at once.
public final class DecodedThumbnails: @unchecked Sendable {
    private final class Box {
        let image: CGImage
        let whole: Bool
        init(_ image: CGImage, whole: Bool) { self.image = image; self.whole = whole }
        func fits(_ maxPixel: Int) -> Bool { whole || max(image.width, image.height) >= maxPixel }
    }

    private let cache = NSCache<NSString, Box>()
    /// Pictures decoded for a full-screen page (the viewer's thumbnail): kept apart so one of them
    /// never stands in for a tile's, nor a tile's for a page's, and few are kept.
    private let large = NSCache<NSString, Box>()
    private static let largeFrom = 700
    private let queue: OperationQueue = {
        let q = OperationQueue()
        q.name = "thumbnail decoding"
        q.qualityOfService = .userInitiated
        q.maxConcurrentOperationCount = 4
        return q
    }()

    public init() {
        #if os(macOS)
        cache.totalCostLimit = 256 << 20
        #else
        cache.totalCostLimit = 192 << 20
        #endif
        large.totalCostLimit = 128 << 20
    }

    /// Bytes held while cached: the bitmap, plus the copy Core Animation keeps on it once it has been
    /// a layer's contents.
    private static func cost(_ image: CGImage) -> Int { 2 * image.bytesPerRow * image.height }

    /// The picture of `hash` decoded for a full-screen page, if there is one.
    public func largeImage(for hash: String) -> CGImage? {
        large.object(forKey: hash as NSString)?.image
    }

    public func image(for hash: String) -> CGImage? {
        cache.object(forKey: hash as NSString)?.image
    }

    /// The picture of `hash` already decoded at `maxPixel` or more (or at its full size), if any.
    public func image(for hash: String, maxPixel: Int) -> CGImage? {
        guard let box = (maxPixel >= Self.largeFrom ? large : cache).object(forKey: hash as NSString), box.fits(maxPixel) else { return nil }
        return box.image
    }

    /// Decodes the file at `path` no larger than `maxPixel` on its long edge, off the main thread.
    public func decode(hash: String, path: String, maxPixel: Int, completion: @escaping @Sendable (CGImage?) -> Void) {
        let isLarge = maxPixel >= Self.largeFrom
        if let hit = image(for: hash, maxPixel: maxPixel) {
            completion(hit)
            return
        }
        queue.addOperation { [self] in
            let options: [CFString: Any] = [
                kCGImageSourceCreateThumbnailFromImageAlways: true,
                kCGImageSourceCreateThumbnailWithTransform: true,
                kCGImageSourceThumbnailMaxPixelSize: maxPixel,
                kCGImageSourceShouldCacheImmediately: true,
            ]
            guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil),
                  let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
            else {
                completion(nil)
                return
            }
            let whole = max(image.width, image.height) < maxPixel
            (isLarge ? large : cache).setObject(Box(image, whole: whole), forKey: hash as NSString, cost: Self.cost(image))
            completion(image)
        }
    }

    /// Decodes without telling anyone: for tiles about to scroll into view.
    public func warm(hash: String, path: String, maxPixel: Int) {
        if image(for: hash) != nil { return }
        decode(hash: hash, path: path, maxPixel: maxPixel) { _ in }
    }
}
