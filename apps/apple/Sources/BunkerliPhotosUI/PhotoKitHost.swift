import BunkerliUI
import Photos
import BunkerliKit
import SwiftUI

/// The device's own photo library (the camera roll) for backing it up (`DevicePhotoLibrary.swift`
/// of the Flutter app): PhotoKit's change notification, and indexed "what's new since" queries, so
/// a photo just taken is queued within moments rather than after a full rescan.
final class DevicePhotoLibraryHost: NSObject, DevicePhotosHost, PHPhotoLibraryChangeObserver, @unchecked Sendable {
    private let changed: @Sendable () -> Void
    private var observing = false

    init(changed: @escaping @Sendable () -> Void) {
        self.changed = changed
        super.init()
    }

    deinit {
        if observing { PHPhotoLibrary.shared().unregisterChangeObserver(self) }
    }

    /// Starts listening for changes once backup is on with access; reading the library before
    /// then would make the system offer its limited-access picker for nothing.
    func observe() {
        guard !observing else { return }
        observing = true
        PHPhotoLibrary.shared().register(self)
        Log.info("device photos: observing the library")
    }

    static var authorization: String { statusString(PHPhotoLibrary.authorizationStatus(for: .readWrite)) }

    func authorization(ask: Bool) -> String {
        if !ask || PHPhotoLibrary.authorizationStatus(for: .readWrite) != .notDetermined { return Self.authorization }
        let answered = DispatchSemaphore(value: 0)
        var status = "denied"
        Task.detached {
            status = await Self.requestAuthorization()
            answered.signal()
        }
        answered.wait()
        return status
    }

    /// The albums the person made.
    func albums() -> [DeviceAlbumInfo] {
        let result = PHAssetCollection.fetchAssetCollections(with: .album, subtype: .albumRegular, options: nil)
        var out: [DeviceAlbumInfo] = []
        result.enumerateObjects { album, _, _ in out.append(DeviceAlbumInfo(id: album.localIdentifier, title: album.localizedTitle ?? "Untitled")) }
        return out
    }

    func deviceName() -> String {
        #if os(iOS)
        UIDevice.current.name
        #else
        Host.current().localizedName ?? ""
        #endif
    }

    func albumAssetIds(id: String) -> [String] {
        guard let album = PHAssetCollection.fetchAssetCollections(withLocalIdentifiers: [id], options: nil).firstObject else { return [] }
        let options = PHFetchOptions()
        options.includeHiddenAssets = true
        var ids: [String] = []
        PHAsset.fetchAssets(in: album, options: options).enumerateObjects { asset, _, _ in ids.append(asset.localIdentifier) }
        return ids
    }

    /// Shows the system prompt if it has not been answered yet; otherwise reports the answer.
    static func requestAuthorization() async -> String {
        statusString(await PHPhotoLibrary.requestAuthorization(for: .readWrite))
    }

    private static func statusString(_ status: PHAuthorizationStatus) -> String {
        switch status {
        case .authorized: "authorized"
        case .limited: "limited"
        case .notDetermined: "notDetermined"
        default: "denied"
        }
    }

    func photoLibraryDidChange(_ changeInstance: PHChange) {
        Log.info("device photos: library changed")
        changed()
    }

    func changesSince(cursorSeconds: Double?) -> [DeviceAssetInfo] {
        let options = PHFetchOptions()
        options.sortDescriptors = [NSSortDescriptor(key: "creationDate", ascending: true)]
        if let cursorSeconds {
            options.predicate = NSPredicate(format: "creationDate >= %@", Date(timeIntervalSince1970: cursorSeconds) as NSDate)
        }
        return Self.describe(PHAsset.fetchAssets(with: options))
    }

    func allAssets(includeHidden: Bool) -> [DeviceAssetInfo] {
        let options = PHFetchOptions()
        options.sortDescriptors = [NSSortDescriptor(key: "creationDate", ascending: true)]
        options.includeHiddenAssets = includeHidden
        return Self.describe(PHAsset.fetchAssets(with: options))
    }

    private static func describe(_ result: PHFetchResult<PHAsset>) -> [DeviceAssetInfo] {
        var items: [DeviceAssetInfo] = []
        items.reserveCapacity(result.count)
        result.enumerateObjects { asset, _, _ in items.append(describe(asset)) }
        return items
    }

    private static func describe(_ asset: PHAsset) -> DeviceAssetInfo {
        let resources = PHAssetResource.assetResources(for: asset)
        let primary = resources.first { $0.type == .photo || $0.type == .video }
            ?? resources.first { $0.type == .fullSizePhoto || $0.type == .fullSizeVideo }
            ?? resources.first
        let edited = resources.first { $0.type == .fullSizePhoto || $0.type == .fullSizeVideo }
        return DeviceAssetInfo(
            id: asset.localIdentifier,
            fileName: primary?.originalFilename ?? "\(asset.localIdentifier).jpg",
            createdSeconds: (asset.creationDate ?? Date()).timeIntervalSince1970,
            isVideo: asset.mediaType == .video,
            isLivePhoto: asset.mediaSubtypes.contains(.photoLive),
            favorite: asset.isFavorite,
            latitude: asset.location?.coordinate.latitude,
            longitude: asset.location?.coordinate.longitude,
            durationSeconds: asset.mediaType == .video ? asset.duration : nil,
            hidden: asset.isHidden,
            editedFileName: edited?.originalFilename
        )
    }

    /// Writes the asset's original (or its live clip, or the edited version) to `destination`.
    /// An iCloud-only asset downloads here, which can be slow; a photo just taken is on disk.
    func materialize(id: String, destination: String, resource: String) -> Bool {
        guard let asset = PHAsset.fetchAssets(withLocalIdentifiers: [id], options: nil).firstObject else { return false }
        let resources = PHAssetResource.assetResources(for: asset)
        let wanted: PHAssetResource? = switch resource {
        case "liveClip": resources.first { $0.type == .pairedVideo }
        case "edited": resources.first { $0.type == .fullSizePhoto || $0.type == .fullSizeVideo }
        default:
            resources.first { $0.type == .photo || $0.type == .video }
                ?? resources.first { $0.type == .fullSizePhoto || $0.type == .fullSizeVideo }
                ?? resources.first
        }
        guard let wanted else { return false }
        let url = URL(fileURLWithPath: destination)
        try? FileManager.default.removeItem(at: url)
        let options = PHAssetResourceRequestOptions()
        options.isNetworkAccessAllowed = true
        let done = DispatchSemaphore(value: 0)
        var ok = false
        PHAssetResourceManager.default().writeData(for: wanted, toFile: url, options: options) { error in
            if let error { Log.warn("device photo \(id): \(error)") }
            ok = error == nil
            done.signal()
        }
        done.wait()
        return ok
    }

    func thumbnail(id: String, destination: String) -> Bool {
        #if os(iOS)
        guard let asset = PHAsset.fetchAssets(withLocalIdentifiers: [id], options: nil).firstObject else { return false }
        let options = PHImageRequestOptions()
        options.isSynchronous = true
        options.deliveryMode = .highQualityFormat
        options.resizeMode = .fast
        options.isNetworkAccessAllowed = false
        var data: Data?
        PHImageManager.default().requestImage(for: asset, targetSize: CGSize(width: 480, height: 480), contentMode: .aspectFill, options: options) { image, _ in
            data = image?.jpegData(compressionQuality: 0.8)
        }
        guard let data else { return false }
        return (try? data.write(to: URL(fileURLWithPath: destination))) != nil
        #else
        return false
        #endif
    }

    /// Moves the assets to Recently Deleted (the system asks first). Whether they went.
    static func delete(_ ids: [String]) async -> Bool {
        guard !ids.isEmpty else { return true }
        let assets = PHAsset.fetchAssets(withLocalIdentifiers: ids, options: nil)
        guard assets.count > 0 else { return true }
        do {
            try await PHPhotoLibrary.shared().performChanges { PHAssetChangeRequest.deleteAssets(assets) }
            return true
        } catch {
            Log.warn("could not delete device photos: \(error)")
            return false
        }
    }
}
