import BunkerliUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif
import BunkerliKit
import SwiftUI

/// Gets one thumbnail through the library's tile loader, for views outside the grid (an album's
/// tile, the stack strip, the cover chooser).
final class OneThumb: TileSink, @unchecked Sendable {
    private let done: @Sendable (String?, String?) -> Void
    init(_ done: @escaping @Sendable (String?, String?) -> Void) { self.done = done }
    func loaded(hash: String, path: String) { done(hash, path) }
    func deferred() { done(nil, nil) }
    func failed(hash: String, message: String) { done(nil, nil) }
}

/// Resumes a continuation once, whichever of the loader and the cancellation gets there first, and
/// cancels the request if the cancellation came before it was made.
private final class Resume: @unchecked Sendable {
    private let lock = NSLock()
    private var continuation: CheckedContinuation<[String]?, Never>?
    private var ticket: TileTicket?
    private var finished = false

    func set(_ continuation: CheckedContinuation<[String]?, Never>) {
        lock.lock()
        if finished { lock.unlock(); continuation.resume(returning: nil); return }
        self.continuation = continuation
        lock.unlock()
    }

    func set(ticket: TileTicket) {
        lock.lock()
        let cancelled = finished
        self.ticket = ticket
        lock.unlock()
        if cancelled { ticket.cancel() }
    }

    func finish(_ value: [String]?) {
        lock.lock()
        finished = true
        let pending = continuation
        continuation = nil
        lock.unlock()
        pending?.resume(returning: value)
    }

    func cancel() {
        lock.lock()
        let ticket = self.ticket
        lock.unlock()
        ticket?.cancel()
        finish(nil)
    }
}

/// A photo's thumbnail already decoded in memory, for a view that is built again: painted on its
/// first frame, with nothing to wait for.
func residentThumbnail(hash: String?) -> PlatformImage? {
    guard let hash, let cg = Coordinator.decoded.image(for: hash) else { return nil }
    return PlatformImage(cgImage: cg, size: .zero)
}

/// Gets one thumbnail by the photo's key through the library's tile loader. Nothing here runs on the
/// main thread but the hand-off: the request is made on a background queue and the picture is
/// decoded on the decoding queue.
func loadThumbnail(app: PhotosApp, key: String, side: CGFloat = 200) async -> PlatformImage? {
    await loadThumbnailImage(app: app, key: key, side: side).map { PlatformImage(cgImage: $0.image, size: .zero) }
}

/// `loadThumbnail`'s decoded picture with its content hash, for a `PhotoTileLayer`.
func loadThumbnailImage(app: PhotosApp, key: String, side: CGFloat = 200) async -> (hash: String, image: CGImage)? {
    let scale = await MainActor.run { screenScale }
    let once = Resume()
    let loaded: [String]? = await withTaskCancellationHandler {
        await withCheckedContinuation { (continuation: CheckedContinuation<[String]?, Never>) in
            once.set(continuation)
            let sink = OneThumb { hash, path in
                if let hash, let path { once.finish([hash, path]) } else { once.finish(nil) }
            }
            DispatchQueue.global(qos: .userInitiated).async { once.set(ticket: app.requestBrowseThumbnail(key: key, high: true, sink: sink)) }
        }
    } onCancel: { once.cancel() }
    guard let loaded, loaded.count == 2 else { return nil }
    let (hash, path) = (loaded[0], loaded[1])
    return await withCheckedContinuation { continuation in
        Coordinator.decoded.decode(hash: hash, path: path, maxPixel: Int(side * scale)) { image in
            continuation.resume(returning: image.map { (hash, $0) })
        }
    }
}
