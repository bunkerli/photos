import Foundation
import Observation
import BunkerliKit
import BunkerliDriveKit
import BunkerliUI
import SwiftUI

/// Everything that hangs off the vault as a whole (`MacFilesShell`'s sidebar, the phone's More).
enum KeepPlace: String, CaseIterable, Identifiable, Hashable {
    case notes, offline, lostAndFound, duplicates, imports, sharedLinks, sync, history, settings

    var id: String { rawValue }

    var title: String {
        switch self {
        case .notes: "Notes"
        case .offline: "Available offline"
        case .lostAndFound: "Lost & found"
        case .duplicates: "Duplicates"
        case .imports: "Imports"
        case .sharedLinks: "Shared links"
        case .sync: "Sync"
        case .history: "History"
        case .settings: "Settings"
        }
    }

    var symbol: String {
        switch self {
        case .notes: "note.text"
        case .offline: "arrow.down.circle"
        case .lostAndFound: "archivebox"
        case .duplicates: "square.on.square"
        case .imports: "square.and.arrow.down"
        case .sharedLinks: "square.and.arrow.up"
        case .sync: "arrow.triangle.2.circlepath"
        case .history: "clock.arrow.circlepath"
        case .settings: "gearshape"
        }
    }

    var hint: String {
        switch self {
        case .notes: "Plain-text notes"
        case .offline: "Files kept on this device"
        case .lostAndFound: "Deleted files and folders you can restore"
        case .duplicates: "Files stored more than once"
        case .imports: "Files brought in from other services"
        case .sharedLinks: "Links that open files without an account"
        case .sync: "Sync settings and second copies of the vault in storage you own"
        case .history: "Every change made to the vault"
        case .settings: "Settings, password and sign out"
        }
    }
}

/// A screen opened over another (`Navigator.push` in Flutter Keep).
enum KeepRoute: Hashable {
    case folder([String])
    case place(KeepPlace)
    /// A file's versions (`FileHistoryScreen`).
    case versions([String])
    case importScreen(String)
    case mirrorForm(MirrorFormTarget)
    /// A note open on the phone, by id.
    case note(String)
    case acknowledgements
    case eula
}

#if os(iOS)
/// The phone's tabs (`IosFilesShell`): Files, Available offline, and everything else under More.
enum KeepTab: String, CaseIterable, Hashable {
    case files, notes, offline, more

    var label: String {
        switch self {
        case .files: "Files"
        case .notes: "Notes"
        case .offline: "Offline"
        case .more: "More"
        }
    }

    var symbol: String {
        switch self {
        case .files: "folder"
        case .notes: "note.text"
        case .offline: "arrow.down.circle"
        case .more: "ellipsis"
        }
    }
}
#endif

/// What the Keep window shows: whether anyone is signed in, and once they are, the vault's
/// folders and the screens over it.
@MainActor
@Observable
final class KeepModel {
    /// Signing in, the open vault and its status, the same as Photos (`VaultLifecycle`).
    let vault = VaultLifecycle<KeepApp>(secretsAccount: "nextcloud.secrets", make: { try await KeepModel.openApp($0, dataDir: $1) })
    /// What Keep shares with Photos: the core, dialogs, sync status, device settings.
    var session: SessionModel { vault.session }
    /// The vault in Finder and the Files app.
    let finder = FinderLocation()
    /// The mirror open over the app (the phone; the Mac opens a window), by slot.
    var browsingMirror: String?
    /// Shared files are being looked at (iOS share-in), so a second look waits.
    @ObservationIgnored var checkingShares = false
    var phase: VaultPhase { vault.phase }
    var error: String? {
        get { vault.error }
        set { vault.error = newValue }
    }
    var app: KeepApp? { vault.app }

    #if os(macOS)
    /// What is open over Files, in order (`MacFilesShell`'s navigator).
    var stack: [KeepRoute] = [] { didSet { pruneFolders() } }
    #else
    var tab: KeepTab = .files
    var paths: [KeepTab: [KeepRoute]] = [:] { didSet { pruneFolders() } }
    #endif
    /// The open folders of Files and of every folder route on the stack, so going into a folder
    /// or back to one shows its rows on the first frame.
    @ObservationIgnored private(set) var folders: [[String]: FolderModel] = [:]
    @ObservationIgnored private var openingFolder: [String]?
    /// The folder last touched, opening ahead of the tap that may follow.
    @ObservationIgnored private var preparedFolder: [String]?

    /// How every folder is sorted and shown (this device's `fileView`).
    var viewOptions = FileViewOptionsInfo(sort: "name", ascending: true, layout: "list", density: "comfortable", showThumbnails: true)
    /// The notes as the core last listed them, while the notes are on show.
    var notes = NotesList.loading
    /// The locked note confirmed for this visit; cleared when the app is hidden or goes to the
    /// background, which closes it.
    var unlockedNote: String?
    @ObservationIgnored let noteLock = OwnerLock()
    /// Available offline as the core last said.
    var offline = OfflineSnapshotInfo(items: [], refreshing: false, filesDone: 0, filesTotal: 0, bytesOnDevice: 0, totalBytes: 0, lastError: nil)
    /// Where each folder was scrolled to, by path, while the app is open: going back to a folder
    /// returns to the same place.
    @ObservationIgnored var scrollOffsets: [String: CGFloat] = [:]

    var pending: Int { session.pending }
    var failed: Int { session.failed }
    var syncActive: Bool { session.syncActive }
    var deviceSettings: DeviceSettingsInfo { session.deviceSettings }
    var imports: ImportsModel { session.imports }

    @ObservationIgnored private var offlineWatcher: LibraryWatcher?

    init() {
        session.navigate = { [weak self] route in
            switch route {
            case .mirrorForm(let target): self?.push(.mirrorForm(target))
            case .importScreen(let owner): self?.push(.importScreen(owner))
            }
        }
        session.back = { [weak self] in self?.pop() }
        session.deviceSettingsChanged = { [weak self] next in
            guard let self else { return }
            Task { await self.finder.setShown(next.filesLocation, app: self.app) }
        }
        vault.host = self
    }

    nonisolated static func openApp(_ how: VaultOpening, dataDir: String) async throws -> KeepApp {
        switch how {
        case .signIn(let server, let username, let password): try await KeepApp.signIn(serverUrl: server, username: username, password: password, dataDir: dataDir)
        case .register(let server, let username, let password, let invite): try await KeepApp.register(serverUrl: server, username: username, password: password, inviteCode: invite, dataDir: dataDir)
        case .recover(let server, let username, let phrase, let newPassword): try await KeepApp.recover(serverUrl: server, username: username, phrase: phrase, newPassword: newPassword, dataDir: dataDir)
        case .resume(let credentials): try await KeepApp.resume(credentials: credentials, dataDir: dataDir)
        case .mirror(let destination, let phrase): try await KeepApp.openMirrorWithPhrase(destination: destination, phrase: phrase, dataDir: dataDir)
        }
    }

    private func readOffline() {
        guard let app else { return }
        offline = app.offlineSnapshot()
    }

    /// Settings → Reset Finder location (`_resetFinder`).
    func resetFinder() async {
        guard await session.confirm(title: "Reset Finder location?",
                                    message: "Finder forgets everything it has for Bunkerli Drive and shows the vault again exactly as this app does. Files kept downloaded in Finder are downloaded again when opened. Nothing in the vault changes.",
                                    confirmLabel: "Reset") else { return }
        toast("Resetting the Finder location…")
        switch await finder.reset() {
        case "reset": toast("Finder location reset. Finder now shows the vault as it is.")
        case "serviceStuck": toast("macOS's Finder file service has stopped working. Restart the Mac, then try again.")
        default: toast("Couldn't reset the Finder location. Details are in the log.")
        }
    }

    /// The "Finder off" / "Files off" badge (`_explainFinderOff`).
    func explainFinderOff() async {
        #if os(macOS)
        guard await session.confirm(title: "Bunkerli Drive is switched off in Finder",
                                    message: "Your vault can't appear in Finder's sidebar until it's switched back on. In System Settings, open General → Login Items & Extensions → File Providers and turn on Bunkerli Drive.",
                                    confirmLabel: "Open System Settings") else { return }
        #else
        guard await session.confirm(title: "Bunkerli Drive is switched off in Files",
                                    message: "Your vault can't appear in the Files app until it's switched back on. In Files, open Browse, tap ⋯, then Edit, and turn on Bunkerli Drive (\(session.username)).",
                                    confirmLabel: "Open Files") else { return }
        #endif
        finder.openSettings()
    }

    // MARK: view options

    func setViewOptions(_ change: (inout FileViewOptionsInfo) -> Void) {
        guard let app else { return }
        var next = viewOptions
        change(&next)
        viewOptions = next
        let options = next
        Task(priority: .userInitiated) { try? await app.setViewOptions(options: options) }
    }

    // MARK: notes

    /// Whether the note may open: a locked one only after Touch ID / Face ID.
    func mayOpenNote(_ id: String) async -> Bool {
        guard notes.row(id)?.locked == true else { return true }
        guard await noteLock.confirm("open the locked note") else { return false }
        unlockedNote = id
        return true
    }

    /// Locks the notes again (the app hidden or in the background): an open locked note closes.
    /// The Mac's open note is the notes screen's own and follows `unlockedNote`.
    func lockNotes() {
        noteLock.lock()
        unlockedNote = nil
        #if os(iOS)
        for (tab, path) in paths {
            let kept = path.filter { route in
                if case .note(let id) = route { return notes.row(id)?.locked != true }
                return true
            }
            if kept.count != path.count { paths[tab] = kept }
        }
        #endif
    }

    /// Locks or unlocks the open note. It stays open: the person is already in it.
    func setNoteLocked(_ id: String, _ locked: Bool) {
        guard let app else { return }
        if locked { unlockedNote = id }
        session.attempt(locked ? "Couldn't lock the note" : "Couldn't remove the lock") { try await app.setNoteLocked(id: id, locked: locked) }
    }

    // MARK: navigation

    /// Opens `route` over the screen on show: on the Mac onto the window's one stack, on the
    /// phone onto the tab's own.
    func push(_ route: KeepRoute) {
        #if os(macOS)
        if case .place(let place) = route { open(place); return }
        stack.append(route)
        #else
        paths[tab, default: []].append(route)
        #endif
    }

    func pop() {
        #if os(macOS)
        if !stack.isEmpty { stack.removeLast() }
        #else
        if paths[tab]?.isEmpty == false { paths[tab]?.removeLast() }
        #endif
    }

    #if os(macOS)
    /// The sidebar's place on show: the last one opened, or Files.
    var place: KeepPlace? {
        for route in stack.reversed() { if case .place(let p) = route { return p } }
        return nil
    }

    /// A sidebar place: back to it if it is open, otherwise opened over Files.
    func open(_ place: KeepPlace) {
        if let at = stack.firstIndex(of: .place(place)) {
            stack = Array(stack[...at])
        } else {
            stack = [.place(place)]
        }
    }

    func showFiles() { stack = [] }

    /// The breadcrumb: back to the folder `depth` levels below Files, popping to it if it is open,
    /// otherwise opening it where the pops stopped.
    func openAncestor(of path: [String], depth: Int) {
        if depth == 0 { stack = []; return }
        let target = Array(path.prefix(1 + depth))
        while let last = stack.last {
            if case .folder(let p) = last {
                if p == target { return }
                stack.removeLast()
            } else {
                break
            }
        }
        stack.append(.folder(target))
    }
    #else
    func openAncestor(of path: [String], depth: Int) {
        var routes = paths[tab] ?? []
        let target = Array(path.prefix(1 + depth))
        while let last = routes.last, case .folder(let p) = last, p != target { routes.removeLast() }
        if depth == 0 { routes = [] } else if routes.last != .folder(target) { routes.append(.folder(target)) }
        paths[tab] = routes
    }
    #endif

    /// The sidebar row on show. On iOS the sidebar is another view of the tabs: Files and Offline
    /// are their tabs, the other places sit at the bottom of More's stack.
    var sidebarItem: KeepSidebarItem? {
        #if os(macOS)
        place.map { .place($0) } ?? .files
        #else
        switch tab {
        case .files: .files
        case .notes: .place(.notes)
        case .offline: .place(.offline)
        case .more: if case .place(let place)? = paths[.more]?.first { .place(place) } else { nil }
        }
        #endif
    }

    func choose(_ item: KeepSidebarItem) {
        #if os(macOS)
        switch item {
        case .files: showFiles()
        case .place(let place): open(place)
        }
        #else
        switch item {
        case .files: tab = .files; paths[.files] = []
        case .place(.notes): tab = .notes; paths[.notes] = []
        case .place(.offline): tab = .offline; paths[.offline] = []
        case .place(let place): tab = .more; paths[.more] = [.place(place)]
        }
        #endif
    }

    #if os(iOS)
    /// Entering the sidebar from the tabs: More's own list has no row, so its first place stands
    /// in, or Files when nothing was opened from it.
    func enterSidebar() {
        guard tab == .more else { return }
        if case .place? = paths[.more]?.first { return }
        tab = .files
    }
    #endif

    /// Opens the folder before it is pushed, so its screen has its rows on the first frame.
    func openFolder(_ path: [String]) async {
        guard let app, openingFolder == nil else { return }
        openingFolder = path
        defer { openingFolder = nil }
        let folder = folders[path] ?? FolderModel(path: path)
        folders[path] = folder
        await folder.open(app)
        push(.folder(path))
    }

    /// Starts opening a folder as the finger lands on it, so `openFolder` has less to wait for.
    func prepareFolder(_ path: [String]) {
        guard let app else { return }
        if preparedFolder != path {
            preparedFolder = path
            pruneFolders()
        }
        let folder = folders[path] ?? FolderModel(path: path)
        folders[path] = folder
        folder.start(app)
    }

    func keep(_ folder: FolderModel) {
        if folders[folder.path] == nil { folders[folder.path] = folder }
    }

    private func pruneFolders() {
        #if os(macOS)
        let routes = stack
        #else
        let routes = paths.values.flatMap { $0 }
        #endif
        var kept: Set<[String]> = [["Files"]]
        for route in routes { if case .folder(let path) = route { kept.insert(path) } }
        if let openingFolder { kept.insert(openingFolder) }
        if let preparedFolder { kept.insert(preparedFolder) }
        for (path, folder) in folders where !kept.contains(path) {
            folder.close()
            folders[path] = nil
        }
    }

    /// The folder `path` names: on the phone pushed on the Files tab.
    func showFolder(_ path: [String]) {
        #if os(iOS)
        if tab == .offline || tab == .more {
            paths[tab, default: []].append(.folder(path))
            return
        }
        #endif
        push(.folder(path))
    }

    // MARK: messages

    func toast(_ text: String, action: ToastAction? = nil) { session.toast(text, action: action) }
    /// A toast for a change that is done, with Undo when `token` can take it back.
    func toastDone(_ text: String, undo token: String?) {
        toast(text, action: token.map { token in ToastAction(label: "Undo") { [weak self] in self?.undo(token) } })
    }

    private func undo(_ token: String) {
        guard let app else { return }
        Task {
            do {
                if !(try await app.core().undoChange(token: token)) { toast("That can't be undone any more. History still has it.") }
            } catch {
                toast("Couldn't undo: \(SessionModel.describe(error))")
            }
        }
    }

    func confirm(title: String, message: String, confirmLabel: String, destructive: Bool = false) async -> Bool {
        await session.confirm(title: title, message: message, confirmLabel: confirmLabel, destructive: destructive)
    }
}

extension KeepModel: VaultHost {
    func vaultOpened(_ app: KeepApp) async {
        viewOptions = app.viewOptions()
        offline = app.offlineSnapshot()
        let watcher = LibraryWatcher { [weak self] in Task { @MainActor in self?.readOffline() } }
        offlineWatcher = watcher
        app.watchOffline(listener: watcher)
        if session.isMirror { return }
        app.core().startJobs()
        Task { await finder.attach(app: app) }
    }

    func vaultClosing() {
        app?.unwatchOffline()
        offlineWatcher = nil
        #if os(macOS)
        stack = []
        #else
        paths = [:]
        tab = .files
        #endif
        scrollOffsets = [:]
        for folder in folders.values { folder.close() }
        folders = [:]
    }

    func vaultRefreshed(_ app: KeepApp, _ result: Result<Bool, Error>) async {
        if case .failure(let error) = result { Log.info("sync: \(SessionModel.describe(error))") }
    }

    /// The welcome after a first sign-in on this device (`showWelcomeDialog`), once.
    func vaultSignedIn() async {
        guard app != nil, !deviceSettings.welcomedFiles, !DevArgs.all.contains("--no-welcome") else { return }
        session.updateDeviceSettings { $0.welcomedFiles = true }
        let _: Bool? = await session.present { done in WelcomeDialog(noun: "file", done: done) }
    }

    func vaultSigningOut(_ app: KeepApp?) {
        Task { await finder.disable(app: app) }
    }
}

extension KeepApp: VaultApp {
    public func refreshFromServer() async throws -> Bool {
        try await refresh()
        return true
    }
}
