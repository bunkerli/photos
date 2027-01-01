import FileProvider
import Foundation
import BunkerliKit
import BunkerliDriveKit
import BunkerliUI
import UniformTypeIdentifiers

/// The vault's `Files` folder in Finder and the Files app, read and write. It opens the shared
/// store itself, so it works whether or not Keep is running; when Keep has the vault open, Keep
/// runs the operations and this queues them. Each change is stored before the system is told it
/// worked and shows as uploading until it is on the server. What Finder hands over is held in one
/// batch and committed as one version once the system's pending set is empty and 3 s have passed
/// with no write (the core decides; the extension only says what the pending set holds).
public final class FileProviderExtension: NSObject, NSFileProviderReplicatedExtension {
    private let domain: NSFileProviderDomain
    private let context: FinderContext
    private let queue = DispatchQueue(label: "com.bunkerli.drive.finder", qos: .userInitiated, attributes: .concurrent)
    private let signaller: WorkingSetSignal
    private var pending: NSFileProviderPendingSetEnumerator?

    public required init(domain: NSFileProviderDomain) {
        DevArgs.forced = FinderDomain.isDev(domain)
        self.domain = domain
        let signaller = WorkingSetSignal(domain: domain)
        self.signaller = signaller
        context = FinderContext(vaultId: FinderDomain.vaultId(domain), served: FinderDomain.showsLocations) { vault in vault.watch(listener: signaller) }
        super.init()
        finderLog.info("extension started for \(domain.identifier.rawValue, privacy: .public)")
        pending = NSFileProviderManager(for: domain)?.enumeratorForPendingItems()
        queue.async { [self] in
            _ = try? context.get()
            checkPending()
        }
    }

    public func invalidate() {
        finderLog.info("extension invalidated")
        context.close()
    }

    // The pending set: what the system has seen change and not yet handed over.

    public func pendingItemsDidChange(completionHandler: @escaping () -> Void) {
        checkPending()
        completionHandler()
    }

    private func checkPending() {
        guard let pending else { return }
        let counter = PendingCounter { [weak self] count in
            guard let self, let vault = try? self.context.get() else { return }
            vault.setPendingEmpty(empty: count == 0)
        }
        pending.enumerateItems(for: counter, startingAt: NSFileProviderPage(NSFileProviderPage.initialPageSortedByName as Data))
    }

    // Reading.

    private func resolve(_ identifier: NSFileProviderItemIdentifier, in vault: FinderVault) throws -> FinderItemInfo? {
        switch ItemID.reference(identifier) {
        case .root, nil: return nil
        case .id(let id): return try vault.locate(id: id)
        case .path(let path): return try vault.item(path: path)
        }
    }

    private func folderPath(_ identifier: NSFileProviderItemIdentifier, in vault: FinderVault) throws -> [String] {
        guard let path = try FinderEnumerator.folderPath(of: identifier, in: vault) else { throw NSFileProviderError(.noSuchItem) }
        return path
    }

    private func item(_ info: FinderItemInfo, _ vault: FinderVault) -> BunkerliItem {
        BunkerliItem(info, pinned: vault.pins().paths.contains(info.path))
    }

    private func failure(_ error: Error, _ what: String) -> NSError {
        finderLog.error("\(what, privacy: .private) failed: \(String(describing: error), privacy: .private)")
        return fileProviderError(error)
    }

    public func item(for identifier: NSFileProviderItemIdentifier, request: NSFileProviderRequest, completionHandler: @escaping (NSFileProviderItem?, Error?) -> Void) -> Progress {
        let progress = Progress(totalUnitCount: 1)
        queue.async { [self] in
            defer { progress.completedUnitCount = 1 }
            if identifier == .rootContainer {
                completionHandler(BunkerliItem.root, nil)
                return
            }
            do {
                let vault = try context.get()
                guard let info = try resolve(identifier, in: vault) else { throw NSFileProviderError(.noSuchItem) }
                completionHandler(item(info, vault), nil)
            } catch {
                completionHandler(nil, failure(error, "item \(identifier.rawValue)"))
            }
        }
        return progress
    }

    public func fetchContents(for itemIdentifier: NSFileProviderItemIdentifier, version requestedVersion: NSFileProviderItemVersion?, request: NSFileProviderRequest, completionHandler: @escaping (URL?, NSFileProviderItem?, Error?) -> Void) -> Progress {
        let progress = Progress(totalUnitCount: 100)
        let ticket = WorkTicket()
        progress.cancellationHandler = { ticket.cancel() }
        ticket.watch(listener: ProgressListener(progress))
        queue.async { [self] in
            do {
                let vault = try context.get()
                guard let info = try resolve(itemIdentifier, in: vault), !info.isDir, let hash = info.hash else { throw NSFileProviderError(.noSuchItem) }
                let scratch = (try? NSFileProviderManager(for: domain)?.temporaryDirectoryURL()) ?? FileManager.default.temporaryDirectory
                let target = scratch.appendingPathComponent(UUID().uuidString)
                try vault.fetch(hash: hash, name: info.path.last ?? "", target: target.path, ticket: ticket)
                progress.completedUnitCount = progress.totalUnitCount
                completionHandler(target, item(info, vault), nil)
            } catch {
                completionHandler(nil, nil, failure(error, "fetching \(itemIdentifier.rawValue)"))
            }
        }
        return progress
    }

    public func enumerator(for containerItemIdentifier: NSFileProviderItemIdentifier, request: NSFileProviderRequest) throws -> NSFileProviderEnumerator {
        guard containerItemIdentifier != .trashContainer else { throw NSFileProviderError(.noSuchItem) }
        return FinderEnumerator(container: containerItemIdentifier, context: context)
    }

    // Writing. Each completes once the change is stored in the shared store.

    private func excluded(_ name: String, _ completionHandler: (NSFileProviderItem?, NSFileProviderItemFields, Bool, Error?) -> Void) {
        finderLog.info("keeping \(name, privacy: .private) out of the vault")
        completionHandler(nil, [], false, NSFileProviderError(.excludedFromSync))
    }

    public func createItem(basedOn itemTemplate: NSFileProviderItem, fields: NSFileProviderItemFields, contents url: URL?, options: NSFileProviderCreateItemOptions = [], request: NSFileProviderRequest, completionHandler: @escaping (NSFileProviderItem?, NSFileProviderItemFields, Bool, Error?) -> Void) -> Progress {
        let progress = Progress(totalUnitCount: 1)
        queue.async { [self] in
            defer { progress.completedUnitCount = 1 }
            let name = itemTemplate.filename
            let type = itemTemplate.contentType ?? .data
            let isFolder = type.conforms(to: .folder) && !type.conforms(to: .package)
            if type.conforms(to: .symbolicLink) || type.conforms(to: .aliasFile) || finderIsExcluded(name: name, isDir: isFolder) {
                excluded(name, completionHandler)
                return
            }
            let reimport = options.contains(.mayAlreadyExist)
            do {
                let vault = try context.get()
                let path = try folderPath(itemTemplate.parentItemIdentifier, in: vault) + [name]
                finderLog.info("\(reimport ? "reimporting" : "creating", privacy: .public) /\(path.joined(separator: "/"), privacy: .private)")
                if type.conforms(to: .folder) && url == nil {
                    completionHandler(item(try vault.createFolder(path: path, reimport: reimport), vault), [], false, nil)
                } else if let url {
                    let written = try vault.writeFile(path: path, source: url.path, mode: reimport ? .reimport : .create,
                                                      modified: (itemTemplate.contentModificationDate ?? nil)?.unixMillis, created: (itemTemplate.creationDate ?? nil)?.unixMillis)
                    completionHandler(item(written.item, vault), [], false, nil)
                } else {
                    throw NSFileProviderError(.cannotSynchronize)
                }
            } catch {
                completionHandler(nil, [], false, failure(error, "creating \(name)"))
            }
        }
        return progress
    }

    public func modifyItem(_ item: NSFileProviderItem, baseVersion version: NSFileProviderItemVersion, changedFields: NSFileProviderItemFields, contents newContents: URL?, options: NSFileProviderModifyItemOptions = [], request: NSFileProviderRequest, completionHandler: @escaping (NSFileProviderItem?, NSFileProviderItemFields, Bool, Error?) -> Void) -> Progress {
        let progress = Progress(totalUnitCount: 1)
        queue.async { [self] in
            defer { progress.completedUnitCount = 1 }
            let modified = (item.contentModificationDate ?? nil)?.unixMillis
            let created = (item.creationDate ?? nil)?.unixMillis
            do {
                let vault = try context.get()
                let parentPath = try folderPath(item.parentItemIdentifier, in: vault)
                var current: FinderItemInfo
                do {
                    guard let found = try resolve(item.itemIdentifier, in: vault) else { throw NSFileProviderError(.noSuchItem) }
                    current = found
                } catch where isNotFound(error) && changedFields.contains(.contents) && newContents != nil {
                    finderLog.info("\(item.filename, privacy: .private) is gone from the vault; keeping this edit as a new file")
                    let written = try vault.writeFile(path: parentPath + [item.filename], source: newContents!.path, mode: .create, modified: modified, created: created)
                    completionHandler(self.item(written.item, vault), [], false, nil)
                    return
                }
                if changedFields.contains(.filename) || changedFields.contains(.parentItemIdentifier) {
                    if finderIsExcluded(name: item.filename, isDir: current.isDir) {
                        excluded(item.filename, completionHandler)
                        return
                    }
                    if current.path != parentPath + [item.filename] {
                        finderLog.info("moving /\(current.path.joined(separator: "/"), privacy: .private) to /\((parentPath + [item.filename]).joined(separator: "/"), privacy: .private)")
                        current = try vault.moveItem(from: current.path, to: parentPath, name: item.filename)
                    }
                }
                if changedFields.contains(.contents), let newContents, !current.isDir {
                    let base = String(decoding: version.contentVersion, as: UTF8.self)
                    let mode: FinderWriteMode = options.contains(.mayAlreadyExist) ? .reimport : .replace(base: base)
                    let written = try vault.writeFile(path: current.path, source: newContents.path, mode: mode, modified: modified, created: created)
                    if let kept = written.kept {
                        finderLog.notice("/\(kept.path.joined(separator: "/"), privacy: .private) changed elsewhere; this edit went to /\(written.item.path.joined(separator: "/"), privacy: .private)")
                        completionHandler(self.item(kept, vault), [], true, nil)
                        signaller.signal()
                        return
                    }
                    current = written.item
                } else if !current.isDir, changedFields.contains(.contentModificationDate) || changedFields.contains(.creationDate) {
                    current = try vault.setDates(path: current.path,
                                                 modified: changedFields.contains(.contentModificationDate) ? modified : nil,
                                                 created: changedFields.contains(.creationDate) ? created : nil)
                }
                completionHandler(self.item(current, vault), [], false, nil)
            } catch {
                completionHandler(nil, [], false, failure(error, "changing \(item.filename)"))
            }
        }
        return progress
    }

    public func deleteItem(identifier: NSFileProviderItemIdentifier, baseVersion version: NSFileProviderItemVersion, options: NSFileProviderDeleteItemOptions = [], request: NSFileProviderRequest, completionHandler: @escaping (Error?) -> Void) -> Progress {
        let progress = Progress(totalUnitCount: 1)
        queue.async { [self] in
            defer { progress.completedUnitCount = 1 }
            do {
                let vault = try context.get()
                let found: FinderItemInfo?
                do { found = try resolve(identifier, in: vault) } catch where isNotFound(error) { found = nil }
                guard let info = found else { completionHandler(nil); return }
                finderLog.info("deleting /\(info.path.joined(separator: "/"), privacy: .private)")
                guard try vault.remove(path: info.path, recursive: options.contains(.recursive)) else {
                    completionHandler(NSFileProviderError(.directoryNotEmpty))
                    return
                }
                completionHandler(nil)
            } catch {
                completionHandler(failure(error, "deleting \(identifier.rawValue)"))
            }
        }
        return progress
    }
}

/// The thumbnails Keep and Photos made (`<folder>/.thumbs/<id>.jpg`), so Finder and Files show
/// pictures without downloading the files. A file without one gets the system's icon.
extension FileProviderExtension: NSFileProviderThumbnailing {
    public func fetchThumbnails(for itemIdentifiers: [NSFileProviderItemIdentifier], requestedSize size: CGSize, perThumbnailCompletionHandler: @escaping (NSFileProviderItemIdentifier, Data?, Error?) -> Void, completionHandler: @escaping (Error?) -> Void) -> Progress {
        let progress = Progress(totalUnitCount: Int64(itemIdentifiers.count))
        let ticket = WorkTicket()
        progress.cancellationHandler = { ticket.cancel() }
        queue.async { [self] in
            do {
                let vault = try context.get()
                var keys: [FinderThumbnailKey] = []
                var asked: [NSFileProviderItemIdentifier] = []
                for identifier in itemIdentifiers {
                    if let info = try? resolve(identifier, in: vault), !info.isDir, let id = info.id {
                        keys.append(FinderThumbnailKey(path: info.path, id: id))
                        asked.append(identifier)
                    } else {
                        perThumbnailCompletionHandler(identifier, nil, nil)
                        progress.completedUnitCount += 1
                    }
                }
                if !keys.isEmpty {
                    let thumbnails = try vault.thumbnails(files: keys, ticket: ticket)
                    for (identifier, data) in zip(asked, thumbnails) {
                        perThumbnailCompletionHandler(identifier, data, nil)
                        progress.completedUnitCount += 1
                    }
                }
                completionHandler(nil)
            } catch {
                completionHandler(failure(error, "thumbnails"))
            }
        }
        return progress
    }
}

/// Counts what the pending set holds and says so once it is listed.
#if os(macOS)
/// Finder's "Keep Downloaded" and "Remove Local Copy": the same pins as Keep's Available offline,
/// each selection one change to them.
extension FileProviderExtension: NSFileProviderCustomAction {
    public func performAction(identifier actionIdentifier: NSFileProviderExtensionActionIdentifier, onItemsWithIdentifiers itemIdentifiers: [NSFileProviderItemIdentifier], completionHandler: @escaping (Error?) -> Void) -> Progress {
        let progress = Progress(totalUnitCount: 1)
        queue.async { [self] in
            defer { progress.completedUnitCount = 1 }
            do {
                let vault = try context.get()
                let paths = try itemIdentifiers.compactMap { try resolve($0, in: vault)?.path }
                switch actionIdentifier {
                case FinderAction.keepDownloaded:
                    try vault.pin(paths: paths)
                    completionHandler(nil)
                case FinderAction.removeDownload:
                    try vault.unpin(paths: paths)
                    completionHandler(nil)
                    evict(itemIdentifiers)
                default:
                    completionHandler(NSError(domain: NSCocoaErrorDomain, code: NSFeatureUnsupportedError))
                }
            } catch {
                completionHandler(failure(error, actionIdentifier.rawValue))
            }
        }
        return progress
    }

    /// Drops the local copies once the system has been told of their new download policy.
    private func evict(_ identifiers: [NSFileProviderItemIdentifier]) {
        guard let manager = NSFileProviderManager(for: domain) else { return }
        manager.signalEnumerator(for: .workingSet) { _ in
            for identifier in identifiers {
                manager.evictItem(identifier: identifier) { error in
                    if let error { finderLog.error("evicting \(identifier.rawValue, privacy: .private) failed: \(String(describing: error), privacy: .private)") }
                }
            }
        }
    }
}
#endif

private final class PendingCounter: NSObject, NSFileProviderEnumerationObserver {
    private var count = 0
    private let done: (Int) -> Void

    init(done: @escaping (Int) -> Void) { self.done = done }

    func didEnumerate(_ updatedItems: [NSFileProviderItemProtocol]) { count += updatedItems.count }
    func finishEnumerating(upTo nextPage: NSFileProviderPage?) {
        if nextPage != nil { count += 1 }
        done(count)
    }
    func finishEnumeratingWithError(_ error: Error) {
        finderLog.error("listing the pending set failed: \(String(describing: error), privacy: .private)")
    }
}

/// Tells the system to ask for changes when the vault's may have moved; one signal at a time,
/// and one more after it if something changed meanwhile.
public final class WorkingSetSignal: ChangeListener, @unchecked Sendable {
    private let domain: NSFileProviderDomain
    private let lock = NSLock()
    private var inFlight = false
    private var again = false

    public init(domain: NSFileProviderDomain) { self.domain = domain }

    public func changed() { signal() }

    public func signal() {
        lock.lock()
        if inFlight { again = true; lock.unlock(); return }
        inFlight = true
        lock.unlock()
        guard let manager = NSFileProviderManager(for: domain) else { finish(); return }
        manager.signalEnumerator(for: .workingSet) { [self] error in
            if let error { finderLog.error("signalling the working set failed: \(String(describing: error), privacy: .private)") }
            finish()
        }
    }

    private func finish() {
        lock.lock()
        inFlight = false
        let more = again
        again = false
        lock.unlock()
        if more { signal() }
    }
}

/// A fetch's bytes, as the system's progress for it.
private final class ProgressListener: TicketListener, @unchecked Sendable {
    private let progress: Progress
    init(_ progress: Progress) { self.progress = progress }
    func progress(done: UInt64, total: UInt64) {
        guard total > 0 else { return }
        progress.totalUnitCount = Int64(total)
        progress.completedUnitCount = Int64(min(done, total))
    }
}
