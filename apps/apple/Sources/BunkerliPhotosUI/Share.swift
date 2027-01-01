import BunkerliUI
import BunkerliKit
import SwiftUI
#if os(iOS)
import AVFoundation
import ImageIO
import LinkPresentation
import Photos
import UIKit
import UniformTypeIdentifiers
#else
import AppKit
#endif

struct SharedPhoto: Sendable {
    let path: String
    let liveBundle: URL?
}

extension PhotosModel {
    /// Hands the decrypted photos to the system share sheet (`sharePhotos`): whatever is picked
    /// there receives the original files untouched (HDR kept). Live photos go as live photo bundles
    /// where the system can pair the still and its clip, with the still for targets that take no
    /// live photos.
    func share(_ keys: [String]) async {
        do {
            guard let items = try await originals(keys, verb: "share", liveBundles: true) else { return }
            await ShareSheet.sharePhotos(items)
        } catch {
            toast("Couldn't share: \(PhotosModel.describe(error))")
        }
    }

    #if os(macOS)
    /// Opens the decrypted originals in Preview, each as its own copy so an edit made there never
    /// reaches the cached original.
    func openInPreview(_ keys: [String]) async {
        do {
            guard let items = try await originals(keys, verb: "open", liveBundles: false) else { return }
            let urls = try await Task.detached {
                try items.map { item in
                    let url = URL(fileURLWithPath: item.path)
                    let copy = url.appendingPathExtension("copy")
                    try FileManager.default.copyItem(at: url, to: copy)
                    _ = try FileManager.default.replaceItemAt(url, withItemAt: copy)
                    return url
                }
            }.value
            guard let preview = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.apple.Preview") else { return }
            _ = try await NSWorkspace.shared.open(urls, withApplicationAt: preview, configuration: NSWorkspace.OpenConfiguration())
        } catch {
            toast("Couldn't open in Preview: \(PhotosModel.describe(error))")
        }
    }
    #endif

    /// The decrypted originals of `keys` as files, behind a progress dialog; nil when there is
    /// nothing to hand over or it was cancelled.
    private func originals(_ keys: [String], verb: String, liveBundles: Bool) async throws -> [SharedPhoto]? {
        guard let app else { return nil }
        let photos = keys.compactMap { app.photoByKey(key: $0) }
        guard !photos.isEmpty else { return nil }
        let entries = photos.map { ($0.key, liveBundles && $0.isLive) }
        if session.isMirror {
            let cost = await app.mirrorCostOfOriginals(keys: keys)
            guard await session.approveMirrorCost(cost) else { return nil }
        }
        let title = photos.count == 1 ? "Preparing to \(verb)" : "Preparing \(photos.count) photos to \(verb)"
        let local = await Task.detached { entries.allSatisfy { app.hasOriginalLocally(key: $0.0) } }.value
        let items = try await runWithProgress(title: title, showAfter: local ? .seconds(2) : .milliseconds(250)) { run in
            var result: [SharedPhoto] = []
            for (key, live) in entries {
                if run.isCancelled { break }
                let started = ContinuousClock.now
                let path = try await app.originalToShare(key: key)
                Log.info("\(verb) \(key): original after \(ContinuousClock.now - started)")
                var bundle: URL?
                if live, let clip = try await app.liveClip(key: key) {
                    bundle = await LivePhotoBundle.make(still: URL(fileURLWithPath: path), clip: URL(fileURLWithPath: clip))
                }
                if live { Log.info("\(verb) \(key): live bundle \(bundle == nil ? "missing" : "ready") after \(ContinuousClock.now - started)") }
                result.append(SharedPhoto(path: path, liveBundle: bundle))
            }
            return result
        }
        guard let items, !items.isEmpty else { return nil }
        return items
    }
}

/// The system share sheet, shown from the bottom middle of the window as the Flutter app does.
@MainActor
enum ShareSheet {
    #if os(iOS)
    private static weak var shown: UIActivityViewController?

    /// Answers once the sheet is closed.
    private static func present(_ sheet: UIActivityViewController) async {
        guard let top = topViewController() else { return }
        await withCheckedContinuation { (c: CheckedContinuation<Void, Never>) in
            sheet.completionWithItemsHandler = { _, _, _, _ in c.resume() }
            if let popover = sheet.popoverPresentationController {
                popover.sourceView = top.view
                popover.sourceRect = CGRect(x: top.view.bounds.midX, y: top.view.bounds.maxY - 80, width: 1, height: 1)
            }
            shown = sheet
            top.present(sheet, animated: true)
        }
    }

    /// Shares each photo as its live photo bundle when it has one, then as its original file, so a
    /// target gets the richest form it takes (Copy included), with a thumbnail in the sheet's header.
    static func sharePhotos(_ items: [SharedPhoto]) async {
        let stills = items.map { URL(fileURLWithPath: $0.path) }
        let thumbnails = await Task.detached { stills.map(thumbnail) }.value
        let metadata = zip(items, thumbnails).map(linkMetadata)
        let configuration = UIActivityItemsConfiguration(itemProviders: items.map(provider))
        configuration.metadataProvider = { key in
            key == .linkPresentationMetadata && metadata.count == 1 ? metadata[0] : nil
        }
        configuration.perItemMetadataProvider = { index, key -> Any? in
            switch key {
            case .linkPresentationMetadata: return metadata[index]
            case .title: return metadata[index].title
            default: return nil
            }
        }
        configuration.previewProvider = { index, _, _ in thumbnails[index].map { NSItemProvider(object: $0) } }
        await present(UIActivityViewController(activityItemsConfiguration: configuration))
    }

    private static func provider(_ item: SharedPhoto) -> NSItemProvider {
        let still = URL(fileURLWithPath: item.path)
        let provider = NSItemProvider()
        provider.suggestedName = still.deletingPathExtension().lastPathComponent
        if let bundle = item.liveBundle, let type = LivePhotoBundle.type {
            provider.registerFileRepresentation(forTypeIdentifier: type.identifier, fileOptions: [], visibility: .all) { done in
                done(bundle, false, nil)
                return nil
            }
        }
        let type = UTType(filenameExtension: still.pathExtension) ?? .data
        provider.registerFileRepresentation(forTypeIdentifier: type.identifier, fileOptions: [], visibility: .all) { done in
            done(still, false, nil)
            return nil
        }
        return provider
    }

    /// The sheet's header: the file name, and under it the last component of `originalURL`, which
    /// is where a live photo is called one.
    static func linkMetadata(_ item: SharedPhoto, _ thumbnail: UIImage?) -> LPLinkMetadata {
        let still = URL(fileURLWithPath: item.path)
        let metadata = LPLinkMetadata()
        metadata.title = still.lastPathComponent
        metadata.originalURL = item.liveBundle == nil ? still : URL(fileURLWithPath: "Live Photo")
        if let thumbnail {
            metadata.imageProvider = NSItemProvider(object: thumbnail)
            metadata.iconProvider = NSItemProvider(object: thumbnail)
        }
        return metadata
    }

    private nonisolated static func thumbnail(_ file: URL) -> UIImage? {
        let maxSide = 400
        if UTType(filenameExtension: file.pathExtension)?.conforms(to: .movie) == true {
            let generator = AVAssetImageGenerator(asset: AVURLAsset(url: file))
            generator.appliesPreferredTrackTransform = true
            generator.maximumSize = CGSize(width: maxSide, height: maxSide)
            return (try? generator.copyCGImage(at: .zero, actualTime: nil)).map { UIImage(cgImage: $0) }
        }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: maxSide,
        ]
        guard let source = CGImageSourceCreateWithURL(file as CFURL, nil),
              let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return nil }
        return UIImage(cgImage: image)
    }

    /// Closes the sheet if one is up (it leaves the photo behind it tappable). Whether there was one.
    @discardableResult
    static func dismiss() -> Bool {
        guard let shown, shown.presentingViewController != nil else { return false }
        shown.dismiss(animated: true)
        return true
    }

    private static func topViewController() -> UIViewController? {
        var top = UIApplication.shared.connectedScenes
            .compactMap { ($0 as? UIWindowScene)?.keyWindow }
            .first?.rootViewController
        while let presented = top?.presentedViewController, !presented.isBeingDismissed { top = presented }
        return top
    }
    #else
    static func sharePhotos(_ items: [SharedPhoto]) async {
        guard let view = NSApp.keyWindow?.contentView else { return }
        let picker = NSSharingServicePicker(items: items.map { URL(fileURLWithPath: $0.path) })
        let y = view.isFlipped ? view.bounds.maxY - 80 : 80
        picker.show(relativeTo: NSRect(x: view.bounds.midX, y: y, width: 1, height: 1), of: view, preferredEdge: .minY)
    }

    @discardableResult
    static func dismiss() -> Bool { false }
    #endif
}

/// A live photo as one file for the share sheet: the `.pvt` bundle Photos itself hands out (the
/// still, its clip and a `metadata.plist`), which targets that take live photos read as a
/// `PHLivePhoto`.
enum LivePhotoBundle {
    #if os(iOS)
    static let type = PHLivePhoto.readableTypeIdentifiersForItemProvider.first.flatMap { UTType($0) }

    /// The bundle beside `still`, or none when the system can't pair the two (it would be refused).
    static func make(still: URL, clip: URL) async -> URL? {
        guard type != nil, await pairs(still, clip) else { return nil }
        let name = still.deletingPathExtension().lastPathComponent
        let bundle = still.deletingLastPathComponent().appendingPathComponent(name).appendingPathExtension("pvt")
        let files = FileManager.default
        do {
            try? files.removeItem(at: bundle)
            try files.createDirectory(at: bundle, withIntermediateDirectories: true)
            try link(still, bundle.appendingPathComponent(still.lastPathComponent))
            try link(clip, bundle.appendingPathComponent(name).appendingPathExtension(clip.pathExtension))
            let plist = try PropertyListSerialization.data(fromPropertyList: ["PFVideoComplementMetadataVersionKey": "1"], format: .xml, options: 0)
            try plist.write(to: bundle.appendingPathComponent("metadata.plist"))
            return bundle
        } catch {
            Log.info("live photo bundle for \(still.lastPathComponent) failed: \(error)")
            return nil
        }
    }

    private static func link(_ source: URL, _ target: URL) throws {
        do {
            try FileManager.default.linkItem(at: source, to: target)
        } catch {
            try FileManager.default.copyItem(at: source, to: target)
        }
    }

    private static func pairs(_ still: URL, _ clip: URL) async -> Bool {
        await withCheckedContinuation { (c: CheckedContinuation<Bool, Never>) in
            var answered = false
            PHLivePhoto.request(withResourceFileURLs: [still, clip], placeholderImage: nil, targetSize: .zero, contentMode: .aspectFit) { live, info in
                if (info[PHLivePhotoInfoIsDegradedKey] as? Bool) == true { return }
                guard !answered else { return }
                answered = true
                c.resume(returning: live != nil)
            }
        }
    }
    #else
    static func make(still: URL, clip: URL) async -> URL? { nil }
    #endif
}
