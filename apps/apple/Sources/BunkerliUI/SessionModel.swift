import Foundation
import Observation
import BunkerliKit
import SwiftUI

/// Hears that something in the core changed.
public final class LibraryWatcher: LibraryListener, @unchecked Sendable {
    public let onChange: @Sendable () -> Void
    public init(_ onChange: @escaping @Sendable () -> Void) { self.onChange = onChange }
    public func changed() { onChange() }
}

/// Which app is running: its name and the vault folder it works in. Set once at launch, before
/// anything reads it. Both apps keep their data and Keychain items in the same place
/// (`SharedContainer`).
public struct AppIdentity: Sendable {
    public let name: String
    public let executable: String
    public let kind: AppKind

    public init(name: String, executable: String, kind: AppKind) {
        self.name = name
        self.executable = executable
        self.kind = kind
    }

    public static let photos = AppIdentity(name: "Bunkerli Photos", executable: "BunkerliPhotos", kind: .photos)

    nonisolated(unsafe) public static var current = AppIdentity.photos

    /// The vault folder the app shows, "Photos" or "Files".
    public var folder: String { kind == .files ? "Files" : "Photos" }

    public var dataDirectory: String { SharedContainer.directory }
}

/// A screen both apps open over Sync and the like: on the Mac in place of the screen, on the
/// phone onto the tab's stack. Each app maps it onto its own navigation.
public enum SharedRoute: Hashable {
    case mirrorForm(MirrorFormTarget)
    /// One import: its form, progress or result (by the owner that names it).
    case importScreen(String)
}

/// What every screen shared by the apps reads of the signed-in session (`VaultSession` and the
/// app-wide bits of each app's model): the core, who is signed in, dialogs and toasts, sync status
/// and this device's settings. Each app's model holds one and adds its own domain beside it.
@MainActor
@Observable
public final class SessionModel {
    public private(set) var core: VaultCore?
    public var username = ""
    public var vaultId = ""
    public var serverName = ""

    public var dialog: PresentedDialog?
    @ObservationIgnored public var escapeHandlers: [EscapeHandler] = []
    public var toast: Toast?
    public var busy: String?
    public var pending = 0
    public var failed = 0
    /// The server answered the last time it was asked.
    public var online = true
    /// Uploads may go now (not held for Wi-Fi).
    public var uploadsAllowed = true
    /// The server refused an upload because the account's storage is full; uploads wait.
    public var storageFull = false
    /// Whether changes have been on their way for a moment, for the sidebar's ring.
    public var syncActive = false
    /// This device is fetching the vault for the first time ever (`SyncStatus.firstCatchUp`).
    public var firstCatchUp = false
    public var deviceSettings = DeviceSettingsInfo(pauseSyncOnHotspot: true, showHiddenLibrary: true, disableHdr: false, showStackSuggestions: true, previewCacheLimit: 2 << 30, uploadOnlyOnWifi: false, conserveOnBattery: true, mirrorFromDevice: false, mirrorBackground: false, welcomedPhotos: false, welcomedFiles: false, warnAboutArchives: true, filesLocation: true)
    /// A file shown in Quick Look (iOS; macOS uses the shared panel).
    public var previewFile: URL?
    /// The mirror form open over Sync (macOS; the phone pushes it).
    public var openMirrorForm: MirrorFormTarget?
    /// This is a window onto a mirror: read-only, nothing from the server.
    public private(set) var isMirror = false
    /// Whether anything may be fetched ahead of what is on screen (never in a window onto a mirror).
    public var prefetchAllowed: Bool { !isMirror }
    /// `bucket/folder on host` of the mirror this window shows.
    public private(set) var mirrorLabel = ""
    /// Which version a window onto a mirror shows and which it is reading, as the core last said.
    public var mirrorInfo: MirrorBrowseInfo?

    /// The app's own handling of what the shared screens ask for.
    @ObservationIgnored public var navigate: (SharedRoute) -> Void = { _ in }
    @ObservationIgnored public var back: () -> Void = {}
    @ObservationIgnored public var signOutAction: () -> Void = {}
    @ObservationIgnored public var deviceSettingsChanged: (DeviceSettingsInfo) -> Void = { _ in }
    /// Continues a past import's failed files (each app knows its importers); false when it cannot.
    @ObservationIgnored public var retryImport: (String, String) async -> Bool = { _, _ in false }
    /// Opens a window onto the mirror in this slot; nil where the app has none.
    @ObservationIgnored public var browseMirror: ((String) -> Void)?

    @ObservationIgnored public private(set) lazy var sync = SyncModel(model: self)
    @ObservationIgnored public private(set) lazy var imports = ImportsModel(model: self)
    @ObservationIgnored private var toastTask: Task<Void, Never>?

    public init() {}

    /// The app opened a vault: remembers who is signed in and reads this device's settings.
    public func adopt(_ core: VaultCore) {
        let credentials = core.credentials()
        self.core = core
        isMirror = core.isMirror()
        mirrorLabel = core.mirrorBrowseInfo()?.label ?? ""
        username = credentials.username
        vaultId = credentials.vaultId
        serverName = URL(string: credentials.serverUrl)?.host.map { h in URL(string: credentials.serverUrl)?.port.map { "\(h):\($0)" } ?? h } ?? credentials.serverUrl
        deviceSettings = core.deviceSettings()
    }

    /// The vault closed (signed out, or switching user).
    public func close() {
        core?.closeMirror()
        core = nil
        isMirror = false
        mirrorInfo = nil
        vaultId = ""
        pending = 0
        failed = 0
        storageFull = false
        syncActive = false
        firstCatchUp = false
        openMirrorForm = nil
    }

    public func push(_ route: SharedRoute) { navigate(route) }
    public func pop() { back() }
    public func signOut() { signOutAction() }

    public func toast(_ text: String, action: ToastAction? = nil) {
        Log.warn("toast: \(text)")
        let t = Toast(text: text, action: action)
        toast = t
        Motion.announce(action.map { "\(text) \($0.label) available." } ?? text)
        toastTask?.cancel()
        toastTask = Task { [weak self] in
            try? await Task.sleep(for: .seconds(action == nil ? 4 : 8))
            if !Task.isCancelled, self?.toast == t { self?.toast = nil }
        }
    }

    /// Runs a change nothing waits for, and says so when it fails.
    public func attempt(_ failure: String, _ work: @escaping @Sendable () async throws -> Void) {
        Task(priority: .userInitiated) { [weak self] in
            do {
                try await work()
            } catch ApiError.Cancelled {
            } catch {
                self?.toast("\(failure): \(Self.describe(error))")
            }
        }
    }

    /// Changes a setting of this device; the app then shows what depends on it.
    public func updateDeviceSettings(_ change: (inout DeviceSettingsInfo) -> Void) {
        guard let core else { return }
        var next = deviceSettings
        change(&next)
        deviceSettings = next
        core.setDeviceSettings(info: next)
        deviceSettingsChanged(next)
    }

    /// Reads this device's settings again, which the other app may have changed, and shows what
    /// changed.
    public func reloadDeviceSettings() async {
        guard let core else { return }
        let changed = await core.reloadDeviceSettings()
        guard changed, self.core === core else { return }
        let next = core.deviceSettings()
        deviceSettings = next
        deviceSettingsChanged(next)
    }

    /// What the sign-in screen says of a failed sign-in or registration (`_describeError` in
    /// `connect_screen.dart`).
    public nonisolated static func describeSignIn(_ error: Error) -> String {
        let text = describe(error)
        let lower = text.lowercased()
        if lower.contains("wrong username or recovery phrase") { return "Wrong username or recovery phrase." }
        if lower.contains("invalid_credentials") || lower.contains("wrong username or password") { return "Wrong username or password." }
        if lower.contains("login_locked") || lower.contains("too many") { return "Too many failed attempts. Try again in a few minutes." }
        if lower.contains("username_taken") || lower.contains("already taken") { return "That username is already taken." }
        if lower.contains("invalid_username") { return "Usernames are 3-64 characters: letters, digits and . _ @ + -" }
        if lower.contains("invalid_invite_code") || lower.contains("invite code") { return "That invite code isn't valid." }
        if lower.contains("registration_closed") { return "This server is not accepting new accounts." }
        return "Could not connect: \(text)"
    }

    /// Whether a change that asks for the current password was refused because it is not that.
    public nonisolated static func isWrongPassword(_ error: Error) -> Bool {
        describe(error).lowercased().contains("password is wrong")
    }

    /// What a mirror's store answered, in words.
    public nonisolated static func describeStore(_ error: Error) -> String {
        let text = describe(error)
        if text.contains("403") || text.contains("SignatureDoesNotMatch") { return "The store refused the keys." }
        if text.contains("404") || text.contains("NoSuchBucket") { return "No such bucket." }
        if text.hasPrefix("network error") { return "Couldn't reach the store." }
        if text.contains("too_many_mirrors") { return "That is as many mirrors as an account can have." }
        return text.count > 160 ? String(text.prefix(160)) + "…" : text
    }

    public nonisolated static func describe(_ error: Error) -> String {
        if let e = error as? ApiError {
            switch e {
            case .Failed(let message): return message
            case .Cancelled: return "Cancelled"
            }
        }
        return error.localizedDescription
    }
}

/// Options for trying the app, given on the command line or as `BUNKERLI_DEV="--auto <server> <user> <password> --history"` in
/// the environment: bare words on the real command line would be taken by macOS as files to open.
public enum DevArgs {
    /// True when started with dev options: such a run keeps its own data folder and Keychain item, so
    /// trying other accounts never replaces the session of the real one.
    public static var isDev: Bool { forced ?? (ProcessInfo.processInfo.environment["BUNKERLI_DEV"] != nil) }

    /// Set by a process that has no command line of its own (the File Provider extension, told by
    /// its domain) before anything reads the shared folder.
    public static var forced: Bool?

    /// `--ui-test`: a dev run for the UI tests (`tests/ui`), with its own data folder, emptied at
    /// launch, and its own Keychain items, so every run starts signed out. `--keep-data` keeps that
    /// folder, so a run can start again on the vault the last one left (the cold-start tests).
    public static var isUITest: Bool { isDev && all.contains("--ui-test") }

    public static let all: [String] = {
        guard let text = ProcessInfo.processInfo.environment["BUNKERLI_DEV"] else { return CommandLine.arguments }
        return [AppIdentity.current.executable] + text.split(separator: " ").map(String.init)
    }()

    /// Bare words on the command line (`--auto http://…`) make AppKit take the launch for "open these
    /// files" and SwiftUI then opens no window, so the app starts itself again with them moved into
    /// `BUNKERLI_DEV`.
    #if os(macOS)
    public static func hideFromAppKit() {
        let args = CommandLine.arguments.dropFirst()
        guard !args.isEmpty, ProcessInfo.processInfo.environment["BUNKERLI_DEV"] == nil, args.contains(where: { !$0.hasPrefix("-") }) else { return }
        setenv("BUNKERLI_DEV", args.joined(separator: " "), 1)
        let path = CommandLine.arguments[0]
        var argv: [UnsafeMutablePointer<CChar>?] = [strdup(path), nil]
        execv(path, &argv)
    }
    #endif
}

/// Reloads this device's settings whenever the app comes to the front, so a change made in the
/// other app (they share the file) shows here.
public struct ReloadSettingsWhenActive: ViewModifier {
    let model: SessionModel
    @Environment(\.scenePhase) private var phase

    public init(model: SessionModel) { self.model = model }

    public func body(content: Content) -> some View {
        #if os(macOS)
        content.onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            Task { await model.reloadDeviceSettings() }
        }
        #else
        content.onChange(of: phase) { if phase == .active { Task { await model.reloadDeviceSettings() } } }
        #endif
    }
}
