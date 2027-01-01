import Foundation
import os
import BunkerliKit
import Security
#if os(macOS)
import AppKit
#endif

/// What both apps and their extensions share on this device: the App Group's folder holds
/// `session.json` and every vault's data (`vaults/<id>/`), so a vault is stored once however many
/// of them are installed, and one Keychain service holds the keys, so signing in to one signs in
/// the other. A dev run keeps its own folder (`Dev`) and service (`.dev`), so trying accounts never
/// replaces the session in real use.
public enum SharedContainer {
    /// The development team the build is signed for (`BunkerliTeam` in Info.plist, from `team.sh` or
    /// `DEVELOPMENT_TEAM`); the groups below are named after it.
    static let team: String? = (Bundle.main.object(forInfoDictionaryKey: "BunkerliTeam") as? String).flatMap { $0.isEmpty || $0.hasPrefix("$(") ? nil : $0 }
    #if os(macOS)
    public static let group = (team ?? "") + ".com.bunkerli"
    #else
    public static let group = "group.com.bunkerli"
    #endif
    public static let keychainGroup: String? = team.map { $0 + ".com.bunkerli.shared" }
    public static var keychainService: String { "com.bunkerli" + (DevArgs.isUITest ? ".uitest" : DevArgs.isDev ? ".dev" : "") }

    public static let directory: String = {
        let fm = FileManager.default
        #if os(macOS)
        let shared = team == nil ? nil : fm.containerURL(forSecurityApplicationGroupIdentifier: group)
        #else
        let shared = fm.containerURL(forSecurityApplicationGroupIdentifier: group)
        #endif
        let root = shared ?? fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("Bunkerli")
        let dir = DevArgs.isUITest ? root.appendingPathComponent("UITest") : DevArgs.isDev ? root.appendingPathComponent("Dev") : root
        if DevArgs.isUITest && !DevArgs.all.contains("--keep-data") { try? fm.removeItem(at: dir) }
        try? fm.createDirectory(at: dir, withIntermediateDirectories: true)
        if !DevArgs.isUITest { moveAppData(into: dir) }
        return dir.path
    }()

    /// The Keychain items go to the shared access group where the app is entitled to it (the Xcode
    /// builds). The SwiftPM macOS build has no provisioning profile, so its items stay in the login
    /// keychain, with an access list naming both apps and their extensions (`sharedAccess`).
    public static let usesKeychainGroup: Bool = {
        guard let keychainGroup else { return false }
        #if os(macOS)
        guard let task = SecTaskCreateFromSelf(nil), let groups = SecTaskCopyValueForEntitlement(task, "keychain-access-groups" as CFString, nil) as? [String] else { return false }
        return groups.contains(keychainGroup)
        #else
        return true
        #endif
    }()

    public static func keychainItem(_ account: String) -> [String: Any] {
        var item: [String: Any] = [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: keychainService, kSecAttrAccount as String: account]
        if usesKeychainGroup, let keychainGroup {
            item[kSecAttrAccessGroup as String] = keychainGroup
            item[kSecUseDataProtectionKeychain as String] = true
        }
        return item
    }

    /// Where Photos kept an item before the apps shared them.
    static func legacyKeychainItem(_ account: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: "com.bunkerli.photos" + (DevArgs.isDev ? ".dev" : ""), kSecAttrAccount as String: account]
    }

    /// Where earlier SwiftPM macOS builds kept each item as a plain file. Only read, to move it
    /// into the Keychain and delete it.
    private static func legacySecretFile(_ account: String) -> URL? {
        guard !usesKeychainGroup else { return nil }
        return URL(fileURLWithPath: directory).appendingPathComponent("secrets", isDirectory: true).appendingPathComponent("\(keychainService).\(account)")
    }

    /// Reads `account`, taking it over from where an earlier build kept it.
    static func readKeychain(_ account: String) -> Data? {
        if let file = legacySecretFile(account), let data = try? Data(contentsOf: file) {
            if writeKeychain(account, data) {
                try? FileManager.default.removeItem(at: file)
                let dir = file.deletingLastPathComponent()
                if (try? FileManager.default.contentsOfDirectory(atPath: dir.path))?.isEmpty == true { try? FileManager.default.removeItem(at: dir) }
            }
            return data
        }
        if let data = copy(keychainItem(account)) { return data }
        guard let data = copy(legacyKeychainItem(account)) else { return nil }
        writeKeychain(account, data)
        SecItemDelete(legacyKeychainItem(account) as CFDictionary)
        return data
    }

    @discardableResult
    static func writeKeychain(_ account: String, _ data: Data?) -> Bool {
        let item = keychainItem(account)
        guard let data else {
            let status = SecItemDelete(item as CFDictionary)
            return status == errSecSuccess || status == errSecItemNotFound
        }
        #if os(macOS)
        if !usesKeychainGroup {
            let deleted = SecItemDelete(item as CFDictionary)
            var add = item
            add[kSecValueData as String] = data
            if let access = sharedAccess() { add[kSecAttrAccess as String] = access }
            let added = SecItemAdd(add as CFDictionary, nil)
            if added == errSecSuccess { return true }
            let updated = SecItemUpdate(item as CFDictionary, [kSecValueData as String: data] as CFDictionary)
            keychainLog.error("writing \(account, privacy: .public): delete \(deleted, privacy: .public), add \(added, privacy: .public), update \(updated, privacy: .public)")
            return updated == errSecSuccess
        }
        #endif
        let attributes: [String: Any] = [kSecValueData as String: data, kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]
        var status = SecItemUpdate(item as CFDictionary, attributes as CFDictionary)
        if status == errSecItemNotFound { status = SecItemAdd(item.merging(attributes) { _, new in new } as CFDictionary, nil) }
        if status != errSecSuccess { keychainLog.error("writing \(account, privacy: .public): \(status, privacy: .public)") }
        return status == errSecSuccess
    }

    /// Keychain failures, by account name and `OSStatus` only (never the data):
    /// `log stream --predicate 'subsystem == "com.bunkerli" AND category == "keychain"'`.
    private static let keychainLog = Logger(subsystem: "com.bunkerli", category: "keychain")

    private static func copy(_ item: [String: Any]) -> Data? {
        var request = item
        request[kSecReturnData as String] = true
        request[kSecMatchLimit as String] = kSecMatchLimitOne
        if Bundle.main.bundleURL.pathExtension == "appex" { request[kSecUseAuthenticationUI as String] = kSecUseAuthenticationUIFail }
        var found: AnyObject?
        let status = SecItemCopyMatching(request as CFDictionary, &found)
        if status != errSecSuccess && status != errSecItemNotFound { keychainLog.error("reading \(item[kSecAttrAccount as String] as? String ?? "", privacy: .public): \(status, privacy: .public)") }
        guard status == errSecSuccess else { return nil }
        return found as? Data
    }

    #if os(macOS)
    private static let bundleIds = ["com.bunkerli.drive", "com.bunkerli.photos"]

    /// Who may read an item without a prompt: this app, the other one where it is installed, and
    /// their extensions (Finder cannot show a prompt). They are matched by code signature, so a
    /// rebuild signed by the same identity still matches.
    private static func sharedAccess() -> SecAccess? {
        var own = Bundle.main.bundleURL
        if own.pathExtension == "appex" { own = own.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent() }
        var apps = [own.standardizedFileURL]
        for id in bundleIds {
            if let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: id)?.standardizedFileURL, !apps.contains(url) { apps.append(url) }
        }
        var paths: [String] = []
        for app in apps {
            paths.append(app.path)
            let plugins = app.appendingPathComponent("Contents/PlugIns", isDirectory: true)
            for name in (try? FileManager.default.contentsOfDirectory(atPath: plugins.path)) ?? [] where name.hasSuffix(".appex") {
                paths.append(plugins.appendingPathComponent(name).path)
            }
        }
        let trusted = paths.compactMap { path -> SecTrustedApplication? in
            var app: SecTrustedApplication?
            return SecTrustedApplicationCreateFromPath(path, &app) == errSecSuccess ? app : nil
        }
        var access: SecAccess?
        guard SecAccessCreate("Bunkerli" as CFString, trusted as CFArray, &access) == errSecSuccess else { return nil }
        return access
    }
    #endif

    /// Photos kept its data in its own folder before the apps shared one: on the first launch
    /// after, it moves over (the same volume, so nothing is copied).
    private static func moveAppData(into dir: URL) {
        let fm = FileManager.default
        guard !fm.fileExists(atPath: dir.appendingPathComponent("session.json").path) else { return }
        let support = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        let old = support.appendingPathComponent(DevArgs.isDev ? "Bunkerli Photos Dev" : "Bunkerli Photos")
        guard let items = try? fm.contentsOfDirectory(atPath: old.path), !items.isEmpty else { return }
        for item in items where !fm.fileExists(atPath: dir.appendingPathComponent(item).path) {
            do { try fm.moveItem(at: old.appendingPathComponent(item), to: dir.appendingPathComponent(item)) } catch { Log.warn("could not move \(item) to the shared folder: \(error)") }
        }
        if (try? fm.contentsOfDirectory(atPath: old.path))?.isEmpty == true { try? fm.removeItem(at: old) }
        Log.info("moved the app's data to \(dir.path)")
    }
}

/// What staying signed in keeps, for every account on this device: each vault key and session token
/// in its own Keychain item, and where they belong in a plain file. Never the password.
public enum SessionStore {
    private static var metaFile: URL { URL(fileURLWithPath: SharedContainer.directory).appendingPathComponent("session.json") }

    public struct Meta: Codable, Hashable { public var serverUrl: String; public var username: String; public var vaultId: String }
    private struct Index: Codable { var active: String?; var accounts: [Meta] }
    private struct Secrets: Codable { var key: String; var token: String }

    private static func account(_ vaultId: String?) -> String { vaultId.map { "session.\($0)" } ?? "session" }

    private static func index() -> Index {
        guard let data = try? Data(contentsOf: metaFile) else { return Index(active: nil, accounts: []) }
        if let index = try? JSONDecoder().decode(Index.self, from: data) { return index }
        if let meta = try? JSONDecoder().decode(Meta.self, from: data), let legacy = secrets(nil) {
            SharedContainer.writeKeychain(account(meta.vaultId), try? JSONEncoder().encode(legacy))
            SharedContainer.writeKeychain(account(nil), nil)
            let migrated = Index(active: meta.vaultId, accounts: [meta])
            write(migrated)
            return migrated
        }
        return Index(active: nil, accounts: [])
    }

    private static func write(_ index: Index) {
        try? FileManager.default.createDirectory(at: metaFile.deletingLastPathComponent(), withIntermediateDirectories: true)
        if let data = try? JSONEncoder().encode(index) { try? data.write(to: metaFile, options: .atomic) }
    }

    private static func secrets(_ vaultId: String?) -> Secrets? {
        guard let data = SharedContainer.readKeychain(account(vaultId)) else { return nil }
        return try? JSONDecoder().decode(Secrets.self, from: data)
    }

    /// Remembers this account and makes it the one opened at launch.
    public static func save(_ c: Credentials) {
        guard let secretData = try? JSONEncoder().encode(Secrets(key: c.vaultKeyHex, token: c.token)), SharedContainer.writeKeychain(account(c.vaultId), secretData) else {
            Log.warn("could not keep the session in the Keychain; this account is not remembered")
            return
        }
        var index = index()
        let meta = Meta(serverUrl: c.serverUrl, username: c.username, vaultId: c.vaultId)
        index.accounts.removeAll { $0.vaultId == c.vaultId }
        index.accounts.append(meta)
        index.active = c.vaultId
        write(index)
    }

    /// The remembered account `vaultId`, or the active one.
    public static func load(_ vaultId: String? = nil) -> Credentials? {
        let index = index()
        guard let id = vaultId ?? index.active, let meta = index.accounts.first(where: { $0.vaultId == id }), let secrets = secrets(id) else { return nil }
        return Credentials(serverUrl: meta.serverUrl, username: meta.username, vaultId: meta.vaultId, vaultKeyHex: secrets.key, token: secrets.token)
    }

    public static func accounts() -> [Meta] { index().accounts }

    /// Forgets one account; another remembered one becomes the active one.
    public static func remove(_ vaultId: String) {
        SharedContainer.writeKeychain(account(vaultId), nil)
        var index = index()
        index.accounts.removeAll { $0.vaultId == vaultId }
        if index.active == vaultId { index.active = index.accounts.last?.vaultId }
        write(index)
    }
}

/// The one Keychain item an app's importers keep their secrets in (an Immich API key, a login
/// token, a locked-folder PIN): a JSON object the core reads and writes whole, so the Keychain is
/// asked about as seldom as possible. Each app has its own (`immich.secrets` for Photos,
/// `nextcloud.secrets` for Keep), so the two never write over each other's.
public final class KeychainSecrets: SecretVault, @unchecked Sendable {
    private let account: String

    public init(account: String = "immich.secrets") { self.account = account }

    public func read() -> String? {
        SharedContainer.readKeychain(account).flatMap { String(data: $0, encoding: .utf8) }
    }

    public func write(value: String?) {
        SharedContainer.writeKeychain(account, value?.data(using: .utf8))
    }
}
