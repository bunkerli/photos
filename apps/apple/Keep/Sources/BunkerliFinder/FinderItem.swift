import FileProvider
import Foundation
import os
import BunkerliKit
import BunkerliDriveKit
import BunkerliUI
import UniformTypeIdentifiers

/// The Finder/Files integration's log, in the app and the extension alike:
/// `log stream --level debug --predicate 'subsystem == "com.bunkerli.drive" AND category == "finder"'`.
public let finderLog = Logger(subsystem: "com.bunkerli.drive", category: "finder")

/// The locations Keep adds to Finder and the Files app: one per remembered account, over its
/// vault's `Files` folder (`keep.<vaultId>`). A dev run has its own (`keep.dev.<vaultId>`), over
/// its own data folder; the extension tells which data folder and account it serves by it.
public enum FinderDomain {
    private static let prefix = "keep."
    private static let devPrefix = "keep.dev."

    /// Whether this build shows vaults in Finder and the Files app: a release build that is not a
    /// dev run. A Debug build or a dev run (`BUNKERLI_DEV`) adds no location and serves none (the
    /// extension takes `isDev` from its domain), so trying the apps never adds a location or has
    /// Finder's extension ask for the Keychain.
    public static var showsLocations: Bool {
        #if DEBUG
        false
        #else
        !DevArgs.isDev
        #endif
    }

    public static func identifier(vaultId: String, dev: Bool = DevArgs.isDev) -> NSFileProviderDomainIdentifier {
        NSFileProviderDomainIdentifier((dev ? devPrefix : prefix) + vaultId)
    }

    /// Finder shows it as "<extension name> - <username>": the extension is "Bunkerli Drive", or
    /// "Bunkerli Drive Debug" in a Debug build (`make_app.sh`). The Files app shows the name alone.
    public static func domain(vaultId: String, username: String) -> NSFileProviderDomain {
        #if os(macOS)
        let name = username
        #else
        #if DEBUG
        let name = "Bunkerli Drive Debug (\(username))"
        #else
        let name = DevArgs.isDev ? "Bunkerli Drive Debug (\(username))" : "Bunkerli Drive (\(username))"
        #endif
        #endif
        return NSFileProviderDomain(identifier: identifier(vaultId: vaultId), displayName: name)
    }

    /// Whether `domain` is one of this run's (dev or not); earlier builds' single `keep` and
    /// `keep.dev` count too, so they are removed.
    public static func isOwn(_ domain: NSFileProviderDomain) -> Bool {
        let raw = domain.identifier.rawValue
        return (raw == "keep" || raw.hasPrefix(prefix)) && isDev(domain) == DevArgs.isDev
    }

    public static func isDev(_ domain: NSFileProviderDomain) -> Bool {
        let raw = domain.identifier.rawValue
        return raw == "keep.dev" || raw.hasPrefix(devPrefix)
    }

    /// The account `domain` shows; nil for an earlier build's domain, which showed the active one.
    public static func vaultId(_ domain: NSFileProviderDomain) -> String? {
        let raw = domain.identifier.rawValue
        if raw.hasPrefix(devPrefix) { return String(raw.dropFirst(devPrefix.count)) }
        if raw.hasPrefix(prefix), raw != "keep.dev" { return String(raw.dropFirst(prefix.count)) }
        return nil
    }
}

/// Items are named by their vault id (`i:<id>`), which renames and moves keep; an entry written
/// before items had ids is named by its path (`p:<base64url of the JSON path>`).
enum ItemID {
    private static let idPrefix = "i:"
    private static let pathPrefix = "p:"

    enum Reference {
        case root
        case id(String)
        case path([String])
    }

    static func identifier(id: String?, path: [String]) -> NSFileProviderItemIdentifier {
        if path.isEmpty { return .rootContainer }
        if let id { return NSFileProviderItemIdentifier(idPrefix + id) }
        let json = (try? JSONEncoder().encode(path)) ?? Data()
        return NSFileProviderItemIdentifier(pathPrefix + json.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_"))
    }

    static func reference(_ identifier: NSFileProviderItemIdentifier) -> Reference? {
        if identifier == .rootContainer { return .root }
        let raw = identifier.rawValue
        if raw.hasPrefix(idPrefix) { return .id(String(raw.dropFirst(idPrefix.count))) }
        guard raw.hasPrefix(pathPrefix) else { return nil }
        let encoded = raw.dropFirst(pathPrefix.count).replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        let padded = encoded + String(repeating: "=", count: (4 - encoded.count % 4) % 4)
        guard let data = Data(base64Encoded: padded), let path = try? JSONDecoder().decode([String].self, from: data) else { return nil }
        return .path(path)
    }
}

/// The badges an item can carry; their images are declared in the extension's Info.plist.
enum Decoration {
    static let conflicted = NSFileProviderItemDecorationIdentifier("com.bunkerli.drive.finder.conflicted")
    static let offline = NSFileProviderItemDecorationIdentifier("com.bunkerli.drive.finder.offline")
}

/// Finder's context-menu actions; declared, with when they show, in the extension's Info.plist.
enum FinderAction {
    static let keepDownloaded = NSFileProviderExtensionActionIdentifier("com.bunkerli.drive.finder.keepDownloaded")
    static let removeDownload = NSFileProviderExtensionActionIdentifier("com.bunkerli.drive.finder.removeDownload")
}

final class BunkerliItem: NSObject, NSFileProviderItem, NSFileProviderItemDecorating {
    private let info: FinderItemInfo?
    private let pinned: Bool

    init(_ info: FinderItemInfo, pinned: Bool) {
        self.info = info
        self.pinned = pinned
    }

    private override init() {
        info = nil
        pinned = false
    }

    static let root = BunkerliItem()

    var path: [String] { info?.path ?? [] }

    var itemIdentifier: NSFileProviderItemIdentifier { info.map { ItemID.identifier(id: $0.id, path: $0.path) } ?? .rootContainer }

    var parentItemIdentifier: NSFileProviderItemIdentifier {
        guard let info, info.path.count > 1 else { return .rootContainer }
        return ItemID.identifier(id: info.parentId, path: Array(info.path.dropLast()))
    }

    var filename: String { info?.path.last ?? "Bunkerli Drive" }

    /// Folders that are packages (`.app`, `.pages`, `.rtfd`, …) are reported as such, so Finder
    /// shows them as one document.
    var contentType: UTType {
        let ext = (filename as NSString).pathExtension
        guard let info, !info.isDir else {
            if let type = UTType(filenameExtension: ext), type.conforms(to: .package) { return type }
            return .folder
        }
        return UTType(filenameExtension: ext) ?? .data
    }

    var capabilities: NSFileProviderItemCapabilities {
        guard let info else { return [.allowsContentEnumerating, .allowsAddingSubItems] }
        if info.isDir { return [.allowsContentEnumerating, .allowsAddingSubItems, .allowsRenaming, .allowsReparenting, .allowsDeleting, .allowsEvicting] }
        return [.allowsReading, .allowsWriting, .allowsRenaming, .allowsReparenting, .allowsDeleting, .allowsEvicting]
    }

    #if os(macOS)
    var fileSystemFlags: NSFileProviderFileSystemFlags { [.userReadable, .userWritable] }
    #endif

    var documentSize: NSNumber? { info?.size.map { NSNumber(value: $0) } }
    var childItemCount: NSNumber? { info?.count.map { NSNumber(value: $0) } }
    var contentModificationDate: Date? { info?.modified.flatMap { $0 > 0 ? Date(timeIntervalSince1970: Double($0) / 1000) : nil } }
    var creationDate: Date? { info?.created.flatMap { $0 > 0 ? Date(timeIntervalSince1970: Double($0) / 1000) : nil } }

    /// A change not yet on the server shows as uploading; one that failed shows its error.
    var isUploaded: Bool { info?.status == nil }
    var isUploading: Bool { info?.status == "pending" }
    var uploadingError: Error? {
        guard let info, info.status == "failed" else { return nil }
        return NSError(domain: NSCocoaErrorDomain, code: NSFileWriteUnknownError, userInfo: [NSLocalizedDescriptionKey: info.error ?? "The change could not be sent."])
    }

    var decorations: [NSFileProviderItemDecorationIdentifier]? {
        var out: [NSFileProviderItemDecorationIdentifier] = []
        if info?.status == "conflicted" || filename.contains("conflicted copy") { out.append(Decoration.conflicted) }
        if pinned { out.append(Decoration.offline) }
        return out
    }

    /// Read by the actions' activation rules: "Keep Downloaded" on items not pinned, "Remove
    /// Local Copy" on pinned ones (Finder's own "Remove Download" covers the rest).
    var userInfo: [AnyHashable: Any]? { ["pinned": pinned] }

    var itemVersion: NSFileProviderItemVersion {
        let content = info?.contentVersion ?? "root"
        return NSFileProviderItemVersion(
            contentVersion: Data(content.utf8),
            metadataVersion: Data("4|\(content)|\(pinned)|\(info?.status ?? "")|\(filename)|\(parentItemIdentifier.rawValue)".utf8)
        )
    }

    #if os(macOS)
    /// Items kept "available offline" in Keep stay downloaded; everything else follows its parent.
    var contentPolicy: NSFileProviderContentPolicy { pinned ? .downloadEagerlyAndKeepDownloaded : .inherited }
    #endif
}

/// The vault of the domain's account as the extension sees it, opened again when the account's
/// session changes (checked at most every 2 s). Every call blocks.
final class FinderContext: @unchecked Sendable {
    private let lock = NSLock()
    private let vaultId: String?
    /// False for a location this build does not serve (`FinderDomain.showsLocations`): every call
    /// fails at once, without reading the Keychain.
    private let served: Bool
    private var vault: FinderVault?
    private var credentials: Credentials?
    private var checkedAt = Date.distantPast
    private let opened: (FinderVault) -> Void

    init(vaultId: String?, served: Bool = true, opened: @escaping (FinderVault) -> Void) {
        self.vaultId = vaultId
        self.served = served
        self.opened = opened
    }

    func get() throws -> FinderVault {
        guard served else { throw NSFileProviderError(.notAuthenticated) }
        lock.lock()
        defer { lock.unlock() }
        if let vault, Date().timeIntervalSince(checkedAt) < 2 { return vault }
        checkedAt = Date()
        guard let saved = SessionStore.load(vaultId) else {
            vault?.close()
            vault = nil
            credentials = nil
            throw NSFileProviderError(.notAuthenticated)
        }
        if let vault, saved == credentials { return vault }
        vault?.close()
        vault = nil
        do {
            let open = try FinderVault.open(credentials: saved, dataDir: SharedContainer.directory)
            vault = open
            credentials = saved
            finderLog.info("opened the vault")
            opened(open)
            return open
        } catch {
            finderLog.error("could not open the vault: \(String(describing: error), privacy: .private)")
            throw error
        }
    }

    func close() {
        lock.lock()
        defer { lock.unlock() }
        vault?.close()
        vault = nil
    }
}

/// What the system is told of a failure: sign in again, the server is out of reach, it is full.
func fileProviderError(_ error: Error) -> NSError {
    switch error {
    case let e as NSError where e.domain == NSFileProviderErrorDomain:
        return e
    case FinderError.Cancelled:
        return NSError(domain: NSCocoaErrorDomain, code: NSUserCancelledError)
    case let FinderError.Failed(kind, status, _):
        switch kind {
        case "not_found": return NSFileProviderError(.noSuchItem) as NSError
        case "auth", "tampered": return NSFileProviderError(.notAuthenticated) as NSError
        case "http" where status == 507 || status == 413: return NSFileProviderError(.insufficientQuota) as NSError
        case "http" where status == 401 || status == 403: return NSFileProviderError(.notAuthenticated) as NSError
        case "format": return NSFileProviderError(.cannotSynchronize) as NSError
        default: return NSFileProviderError(.serverUnreachable) as NSError
        }
    default:
        return error as NSError
    }
}

func isNotFound(_ error: Error) -> Bool {
    if case let FinderError.Failed(kind, _, _) = error, kind == "not_found" { return true }
    return (error as NSError).domain == NSFileProviderErrorDomain && (error as NSError).code == NSFileProviderError.noSuchItem.rawValue
}

extension Date {
    var unixMillis: Int64? { timeIntervalSince1970 > 0 ? Int64(timeIntervalSince1970 * 1000) : nil }
}
