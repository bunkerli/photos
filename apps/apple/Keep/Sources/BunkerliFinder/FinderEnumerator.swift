import FileProvider
import Foundation
import BunkerliKit
import BunkerliDriveKit

/// Lists a folder, or the working set (what is kept offline), and reports what changed since an
/// anchor: other devices' commits, Keep's and Finder's own changes and their upload states, and
/// pins made or removed in Keep.
final class FinderEnumerator: NSObject, NSFileProviderEnumerator {
    private let container: NSFileProviderItemIdentifier
    private let context: FinderContext
    private let queue = DispatchQueue(label: "com.bunkerli.drive.finder.enumerator", qos: .userInitiated)

    init(container: NSFileProviderItemIdentifier, context: FinderContext) {
        self.container = container
        self.context = context
    }

    func invalidate() {}

    func enumerateItems(for observer: NSFileProviderEnumerationObserver, startingAt page: NSFileProviderPage) {
        queue.async { [self] in
            do {
                let vault = try context.get()
                let pins = vault.pins()
                let pinned = Set(pins.paths)
                let items: [FinderItemInfo]
                if container == .workingSet {
                    items = try Self.offlineItems(vault, paths: pins.paths)
                } else {
                    guard let path = try Self.folderPath(of: container, in: vault) else { throw NSFileProviderError(.noSuchItem) }
                    items = try vault.list(path: path)
                }
                observer.didEnumerate(items.map { BunkerliItem($0, pinned: pinned.contains($0.path)) })
                observer.finishEnumerating(upTo: nil)
            } catch {
                finderLog.error("listing \(self.container.rawValue, privacy: .private) failed: \(String(describing: error), privacy: .private)")
                observer.finishEnumeratingWithError(fileProviderError(error))
            }
        }
    }

    func currentSyncAnchor(completionHandler: @escaping (NSFileProviderSyncAnchor?) -> Void) {
        queue.async { [context] in
            guard let vault = try? context.get(), let anchor = try? vault.anchor() else { completionHandler(nil); return }
            completionHandler(Self.anchor(anchor, pins: vault.pins().version))
        }
    }

    func enumerateChanges(for observer: NSFileProviderChangeObserver, from anchor: NSFileProviderSyncAnchor) {
        queue.async { [self] in
            do {
                let vault = try context.get()
                guard let (core, oldPins) = Self.parts(of: anchor), let changes = try vault.changes(anchor: core) else {
                    finderLog.info("changes in \(self.container.rawValue, privacy: .private): anchor expired, listing again")
                    observer.finishEnumeratingWithError(NSFileProviderError(.syncAnchorExpired))
                    return
                }
                let pins = vault.pins()
                let folder = container == .workingSet ? nil : try Self.folderPath(of: container, in: vault)
                let inScope = { (path: [String]) in folder.map { path.count == $0.count + 1 && path.starts(with: $0) } ?? true }
                let pinned = Set(pins.paths)
                var updated = changes.updated.filter { inScope($0.path) }
                if oldPins != pins.version {
                    let already = Set(updated.map(\.path))
                    updated += try Self.offlineItems(vault, paths: pins.paths + pins.removed).filter { inScope($0.path) && !already.contains($0.path) }
                }
                let deleted = changes.deleted.filter { inScope($0.path) }.map { ItemID.identifier(id: $0.id, path: $0.path) }
                if !updated.isEmpty { observer.didUpdate(updated.map { BunkerliItem($0, pinned: pinned.contains($0.path)) }) }
                if !deleted.isEmpty { observer.didDeleteItems(withIdentifiers: deleted) }
                finderLog.debug("changes in \(self.container.rawValue, privacy: .private): \(updated.count) updated, \(deleted.count) deleted")
                observer.finishEnumeratingChanges(upTo: Self.anchor(changes.anchor, pins: pins.version), moreComing: false)
            } catch {
                finderLog.error("changes in \(self.container.rawValue, privacy: .private) failed: \(String(describing: error), privacy: .private)")
                observer.finishEnumeratingWithError(fileProviderError(error))
            }
        }
    }

    /// The path of the folder `identifier` names, or nil if it is not one.
    static func folderPath(of identifier: NSFileProviderItemIdentifier, in vault: FinderVault) throws -> [String]? {
        switch ItemID.reference(identifier) {
        case .root: return []
        case .id(let id):
            let item = try vault.locate(id: id)
            return item.isDir ? item.path : nil
        case .path(let path): return path
        case nil: return nil
        }
    }

    /// The items at `paths`, the folders above them, and everything inside the folders among them.
    static func offlineItems(_ vault: FinderVault, paths: [[String]]) throws -> [FinderItemInfo] {
        var items: [[String]: FinderItemInfo] = [:]
        var expanded = Set<[String]>()
        func add(_ item: FinderItemInfo, recursively: Bool) throws {
            items[item.path] = item
            if recursively, item.isDir, expanded.insert(item.path).inserted {
                for child in try vault.list(path: item.path) { try add(child, recursively: true) }
            }
        }
        for path in paths where !path.isEmpty {
            do {
                for count in 1..<path.count where items[Array(path.prefix(count))] == nil {
                    try add(try vault.item(path: Array(path.prefix(count))), recursively: false)
                }
                try add(try vault.item(path: path), recursively: true)
            } catch where isNotFound(error) {
                continue
            }
        }
        return Array(items.values)
    }

    /// `<core anchor>#<pins version>`: a change to either is something to report.
    static func anchor(_ core: String, pins: UInt64) -> NSFileProviderSyncAnchor {
        NSFileProviderSyncAnchor(Data("\(core)#\(pins)".utf8))
    }

    static func parts(of anchor: NSFileProviderSyncAnchor) -> (String, UInt64)? {
        let text = String(decoding: anchor.rawValue, as: UTF8.self)
        guard let hash = text.lastIndex(of: "#"), text[..<hash].contains("|") else { return nil }
        return (String(text[..<hash]), UInt64(text[text.index(after: hash)...]) ?? 0)
    }
}
