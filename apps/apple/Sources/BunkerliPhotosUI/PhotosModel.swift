import BunkerliUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif
import Foundation
import Observation
import BunkerliKit
import SwiftUI

/// The parts of a library the sidebar lists under it (`PhotoSection`).
enum PhotoSection: String, CaseIterable, Identifiable {
    case library, favorites, albums, map, trips, people, duplicates, deleted

    var id: String { rawValue }

    var label: String { rawValue.capitalized }

    var symbol: String {
        switch self {
        case .library: "photo"
        case .favorites: "star"
        case .albums: "rectangle.stack"
        case .map: "mappin"
        case .trips: "suitcase"
        case .people: "person.2"
        case .duplicates: "square.on.square"
        case .deleted: "trash"
        }
    }

    var catchUpScreen: CatchUpScreen {
        switch self {
        case .library: .library
        case .favorites: .favorites
        case .albums: .albums
        case .map: .map
        case .trips: .trips
        case .people: .people
        case .duplicates: .duplicates
        case .deleted: .history
        }
    }

    var hint: String {
        switch self {
        case .library: "All photos and videos"
        case .favorites: "Photos and videos you starred"
        case .albums: "Photos and videos grouped by album"
        case .map: "Photos and videos on a map"
        case .trips: "Trips away from home, by date"
        case .people: "Photos grouped by who is in them"
        case .duplicates: "Photos stored more than once"
        case .deleted: "Photos and videos you deleted"
        }
    }

    static let nested: [PhotoSection] = [.favorites, .albums, .map, .trips, .people, .duplicates, .deleted].filter { $0 != .people || BuildFlags.faceRecognition }
    var isTimeline: Bool { self == .library || self == .favorites }
    /// Shown in a window onto a mirror (People and Duplicates come from jobs that do not run there).
    var inMirror: Bool { self != .people && self != .duplicates && self != .deleted }
    var canAdd: Bool { self == .library || self == .favorites || self == .albums }
}

/// The screens outside the library on screen: reached from the sidebar's lower group.
enum AppScreen: String, CaseIterable, Identifiable {
    case imports, sharedLinks, sync, history, settings
    var id: String { rawValue }
    static let shown = allCases.filter { $0 != .sharedLinks || BuildFlags.shareLinks }

    var title: String {
        switch self {
        case .imports: "Imports"
        case .sharedLinks: "Shared links"
        case .sync: "Sync"
        case .history: "History"
        case .settings: "Settings"
        }
    }

    var symbol: String {
        switch self {
        case .imports: "square.and.arrow.down"
        case .sharedLinks: "square.and.arrow.up"
        case .sync: "arrow.triangle.2.circlepath"
        case .history: "clock.arrow.circlepath"
        case .settings: "gearshape"
        }
    }

    var hint: String {
        switch self {
        case .imports: "Photos brought in from other services"
        case .sharedLinks: "Links that open photos without an account"
        case .sync: "Sync settings and second copies of the vault in storage you own"
        case .history: "Every change made to the vault"
        case .settings: "Settings, password and sign out"
        }
    }
}

/// What the Photos window shows: whether anyone is signed in, and the library once they are.
@MainActor
@Observable
final class PhotosModel {
    /// Signing in, the open vault and its status, the same as Keep (`VaultLifecycle`).
    let vault = VaultLifecycle<PhotosApp>(secretsAccount: "immich.secrets", make: { try await PhotosModel.openApp($0, dataDir: $1) })
    /// What Photos shares with the other apps: the core, dialogs, sync status, device settings.
    var session: SessionModel { vault.session }
    var phase: VaultPhase { vault.phase }
    var error: String? {
        get { vault.error }
        set { vault.error = newValue }
    }
    var username: String { session.username }
    var vaultId: String { session.vaultId }
    var serverName: String { session.serverName }

    // The library on screen.
    var count = 0
    /// Bumped when the photos changed, so the grid reloads.
    var version = 0
    let pages = PageStore()
    var libraries: [LibraryInfo] = []
    var currentLibrary: LibraryInfo?
    var section: PhotoSection = .library
    var screen: AppScreen?
    var headerTitle = ""
    /// False while the grouped timeline's own header of the month at the top is on screen, so the
    /// bar does not repeat it.
    var headerShowsDate = true
    var albums: [AlbumInfo] = [] { didSet { if albums != oldValue { sortAlbums() } } }
    var openAlbum: String?
    /// `--view <n>` before the first catch-up has brought photo n: opened once it has.
    @ObservationIgnored var devPendingView: Int?
    var openTrip: TripInfo?
    /// The mirror form open over Sync (macOS; the phone pushes it).
    var openMirrorForm: MirrorFormTarget? {
        get { session.openMirrorForm }
        set { session.openMirrorForm = newValue }
    }
    var openCompare: [String]?
    var openImport: String?
    var openPerson: String?
    /// A page open over Settings (macOS; the phone pushes them).
    var openSettingsPage: SettingsPage?
    #if os(iOS)
    /// The tab on show, and each tab's stack of screens.
    var tab: PhoneTab = .library
    var paths: [PhoneTab: [Route]] = [:]
    #endif
    /// The album the open photo was opened from: it is removed from the album rather than deleted.
    var viewerAlbum: String?
    /// A file shown in Quick Look (iOS; macOS uses the shared panel).
    var previewFile: URL? {
        get { session.previewFile }
        set { session.previewFile = newValue }
    }
    /// The current library's trips, newest first; nil until read (`TripsController.trips`).
    var trips: [TripInfo]?
    var fast = false
    /// The timeline's scrollbar is being dragged (its dates show meanwhile).
    var draggingScrollbar = false
    var scrubGuide = ScrubGuide()
    /// The timeline is in month groups, each under its date (`groupByDate`, per device and vault).
    var groupByDate = false

    // Grid and viewer.
    /// Each grid's zoom step, -2 (smallest tiles) to 2; the tiles per row follow the grid's width.
    static let zoomRange = -2...2
    var zooms: [GridKind: Int] = [:]
    var viewing: String?
    var viewerIndex = 0
    /// The photos the viewer steps through when they are not what the grid shows (an album's).
    var viewerKeys: [String]?
    var showDetails = false

    // Selection.
    var selected: Set<String> = []
    var selecting: Bool { !selected.isEmpty }

    // Messages and work.
    var dialog: PresentedDialog? {
        get { session.dialog }
        set { session.dialog = newValue }
    }
    var escapeHandlers: [EscapeHandler] {
        get { session.escapeHandlers }
        set { session.escapeHandlers = newValue }
    }
    /// Where each tab of each library was scrolled to (below the top inset), by `scrollKey`: kept
    /// while the app is open, so going back to a tab returns to the same place.
    @ObservationIgnored var scrollOffsets: [String: CGFloat] = [:]
    var scrollKey: String { "\(currentLibrary?.id ?? "")|\(section == .favorites)" }
    var toast: Toast? { session.toast }
    var busy: String? {
        get { session.busy }
        set { session.busy = newValue }
    }
    var work: WorkProgress?
    /// The screens whose data is still catching up (`PhotosApp.catchingUp`), set by `CatchUpWatch` only.
    var catchingUp: [CatchUpScreen: CatchUp] = [:]

    func catchUp(_ screen: CatchUpScreen) -> CatchUp { catchingUp[screen] ?? .current }
    var pending: Int { session.pending }
    var failed: Int { session.failed }
    /// Whether changes have been on their way for a moment (`idleSyncDelay`), for the sidebar's ring.
    var syncActive: Bool { session.syncActive }

    var deviceSettings: DeviceSettingsInfo { session.deviceSettings }
    /// What `loadAlbumPreviews` read of each album, and the library version and count it was read at.
    @ObservationIgnored private(set) var albumPreviews: [String: AlbumPreviewInfo] = [:]
    @ObservationIgnored private var previewStamps: [String: (version: Int, count: Int64?)] = [:]
    @ObservationIgnored private var previewLoads: [String: Task<Void, Never>] = [:]
    /// Bumped as `loadAlbumPreviews` fills `albumPreviews` in (`albumPreviewsChanged`).
    var albumPreviewsChanged = 0 { didSet { sortAlbums() } }
    var albumSort = AlbumSortInfo(sort: "latestPhoto", ascending: false) { didSet { if albumSort != oldValue { sortAlbums() } } }
    /// The albums as the list shows them, sorted off the main thread whenever the albums, what was
    /// read of them or the sort change; nil until the first sort is done.
    private(set) var albumEntries: [AlbumEntry]?
    @ObservationIgnored private var albumSortRun = 0
    var albumLayout = "tiles"

    var app: PhotosApp? { vault.app }
    private var watcher: LibraryWatcher?
    /// The People section of the library on screen, made when first shown.
    @ObservationIgnored private(set) lazy var people = PeopleModel(model: self)
    var sync: SyncModel { session.sync }
    @ObservationIgnored private(set) lazy var duplicates = DuplicatesModel(model: self)
    var imports: ImportsModel { session.imports }
    /// Photo search's switches and index state.
    @ObservationIgnored private(set) lazy var search = SearchModel(model: self)
    /// The Mac's search screen is on show in place of the section's.
    var searching = false
    /// The mirror open over the app (the phone; the Mac opens a window), by slot.
    var browsingMirror: String?
    /// The photo on show in the viewer is zoomed in: a drag pans it instead of closing the viewer.
    var viewerZoomed = false
    #if os(iOS)
    /// Backing up this device's photo library.
    @ObservationIgnored private(set) lazy var backup = BackupModel(model: self)
    #endif
    private var reloading = false
    private var reloadAgain = false
    @ObservationIgnored private var reloadWaiters: [CheckedContinuation<Void, Never>] = []
    /// Told of every change to the photos (`absorb`), for `waitForUploads`.
    @ObservationIgnored private var changeFeeds: [UUID: AsyncStream<Void>.Continuation] = [:]

    init() {
        Log.launch("model init") // LAUNCHDBG
        defer { Log.launch("model init end") } // LAUNCHDBG
        session.navigate = { [weak self] route in
            switch route {
            case .mirrorForm(let target): self?.push(.mirrorForm(target))
            case .importScreen(let owner): self?.push(.importScreen(owner))
            }
        }
        session.back = { [weak self] in self?.pop() }
        session.deviceSettingsChanged = { [weak self] next in self?.deviceSettingsChanged(next) }
        session.retryImport = { [weak self] owner, id in
            guard let app = self?.app else { return false }
            return (try? await app.importRetry(owner: owner, recordId: id)) ?? false
        }
        vault.host = self
    }

    nonisolated static func openApp(_ how: VaultOpening, dataDir: String) async throws -> PhotosApp {
        switch how {
        case .signIn(let server, let username, let password): try await PhotosApp.signIn(serverUrl: server, username: username, password: password, dataDir: dataDir)
        case .register(let server, let username, let password, let invite): try await PhotosApp.register(serverUrl: server, username: username, password: password, inviteCode: invite, dataDir: dataDir)
        case .recover(let server, let username, let phrase, let newPassword): try await PhotosApp.recover(serverUrl: server, username: username, phrase: phrase, newPassword: newPassword, dataDir: dataDir)
        case .resume(let credentials): try await PhotosApp.resume(credentials: credentials, dataDir: dataDir)
        case .mirror(let destination, let phrase): try await PhotosApp.openMirrorWithPhrase(destination: destination, phrase: phrase, dataDir: dataDir)
        }
    }

    // MARK: reading

    /// The photos changed (a favourite just made here, or another device's change that has been
    /// applied): read them again, without the network. Changes that arrive while one is being read
    /// are read in one more pass, which a caller arriving during a read waits for, so an edit's
    /// caller sees the edit when this returns.
    func reloadLocal() async {
        guard let app else { return }
        if reloading {
            reloadAgain = true
            await withCheckedContinuation { reloadWaiters.append($0) }
            return
        }
        reloading = true
        defer {
            reloading = false
            let waiters = reloadWaiters
            reloadWaiters = []
            waiters.forEach { $0.resume() }
        }
        repeat {
            reloadAgain = false
            do {
                let changed = try await app.reload()
                readLists(app)
                if changed { absorb(app) }
            } catch {
                self.error = Self.describe(error)
            }
        } while reloadAgain
    }

    /// The libraries and the album order, which another device may have changed.
    private func readLists(_ app: PhotosApp) {
        let (libraries, sort) = (app.libraries(), app.albumSort())
        if libraries != self.libraries { self.libraries = libraries }
        if sort != albumSort { albumSort = sort }
    }

    private func absorb(_ app: PhotosApp) {
        if version < 2 { Log.launch("absorb start") } // LAUNCHDBG
        count = Int(app.count())
        albums = app.albums()
        if version < 2 { Log.launch("absorb read count=\(count) albums=\(albums.count)") } // LAUNCHDBG
        version += 1
        dropMissing(app)
        if let key = viewing, app.photoByKey(key: key) == nil { viewing = nil }
        if let n = devPendingView, n < count, let key = app.photo(index: UInt64(n))?.key {
            devPendingView = nil
            openPhoto(index: n, key: key)
        }
        for feed in changeFeeds.values { feed.yield() }
    }

    /// Lets go of selected photos that are gone.
    private func dropMissing(_ app: PhotosApp) {
        guard !selected.isEmpty else { return }
        let keys = Array(selected)
        Task {
            let missing = await app.missingKeys(keys: keys)
            if !missing.isEmpty { selected.subtract(missing) }
        }
    }

    /// Reads what each album tile shows, four albums at a time, while the albums screen is on screen
    /// (its task is cancelled when it leaves). What was read stays until a newer read replaces it, so
    /// a library change does not blank the tiles.
    private func sortAlbums() {
        albumSortRun += 1
        let (run, albums, previews, sort) = (albumSortRun, albums, albumPreviews, albumSort)
        Task {
            let sorted = await Task.detached(priority: .userInitiated) { sortedEntries(albums, previews, sort) }.value
            if run == albumSortRun, sorted != albumEntries { albumEntries = sorted }
        }
    }

    private func previewIsFresh(_ album: AlbumInfo) -> Bool {
        guard let stamp = previewStamps[album.name], stamp.count != nil else { return false }
        return stamp.version == version && stamp.count == album.count
    }

    /// Reads every album without an up-to-date preview, four at a time, stopping between rounds
    /// once cancelled (the album list went off screen). What was read stays.
    func loadAlbumPreviews() async {
        let pending = albums.filter { !previewIsFresh($0) }
        var lastTick = ContinuousClock.now
        for round in stride(from: 0, to: pending.count, by: 4) {
            if Task.isCancelled { return }
            let loads = pending[round..<min(round + 4, pending.count)].map { loadAlbumPreview($0) }
            for load in loads { await load.value }
            if ContinuousClock.now - lastTick > .milliseconds(250) {
                albumPreviewsChanged += 1
                lastTick = .now
            }
        }
        if !pending.isEmpty { albumPreviewsChanged += 1 }
    }

    private func loadAlbumPreview(_ album: AlbumInfo) -> Task<Void, Never> {
        if let running = previewLoads[album.name] { return running }
        guard let app else { return Task {} }
        let name = album.name
        let stamp: (version: Int, count: Int64?) = (version, album.count)
        let task = Task { @MainActor in
            do {
                let preview = try await app.albumPreview(album: name)
                albumPreviews[name] = preview
                previewStamps[name] = stamp
            } catch {
                Log.info("could not read album \(name): \(error)")
            }
            previewLoads[name] = nil
        }
        previewLoads[name] = task
        return task
    }

    func setAlbumSort(_ sort: String, ascending: Bool) async {
        guard let app else { return }
        albumSort = AlbumSortInfo(sort: sort, ascending: ascending)
        do { try await app.setAlbumSort(sort: sort, ascending: ascending) } catch { toast("Couldn't change the sort: \(Self.describe(error))") }
    }

    func setAlbumLayout(_ layout: String) {
        albumLayout = layout
        app?.setAlbumLayout(layout: layout)
    }

    // MARK: navigation

    /// Moves to a part of the current library.
    func select(_ section: PhotoSection) {
        screen = nil
        searching = false
        openAlbum = nil
        openTrip = nil
        openMirrorForm = nil
        openCompare = nil
        openImport = nil
        openPerson = nil
        openSettingsPage = nil
        viewing = nil
        selected = []
        viewerKeys = nil
        guard let app else { self.section = section; return }
        self.section = section
        guard section.isTimeline else { return }
        _ = app.setFavouritesOnly(only: section == .favorites)
        count = Int(app.count())
        headerTitle = ""
        version += 1
    }

    func open(_ screen: AppScreen) {
        searching = false
        viewing = nil
        selected = []
        openSettingsPage = nil
        self.screen = screen
    }

    /// Opens a library, after the lock for Hidden. Leaves the one on screen if refused.
    func selectLibrary(_ library: LibraryInfo) async {
        guard let app, library.id != currentLibrary?.id || screen != nil || section != .library else { return }
        if library.isHidden {
            guard await HiddenLock.confirm("open Hidden") else { return }
        }
        do {
            let info = try await app.selectLibrary(id: library.id)
            currentLibrary = info
            searching = false
            search.watch(app)
            screen = nil
            section = .library
            openAlbum = nil
            openTrip = nil
            openPerson = nil
            trips = nil
            viewing = nil
            selected = []
            headerTitle = ""
            absorb(app)
        } catch {
            toast(Self.describe(error))
        }
    }

    /// Hidden is locked again whenever the app is hidden: the main library is shown instead.
    func lockHidden() {
        HiddenLock.lock()
        if currentLibrary?.isHidden == true, let main = libraries.first(where: { $0.isMain }) {
            Task { await selectLibrary(main) }
        }
    }

    /// Changes a setting of this device and shows what depends on it (the libraries listed).
    func updateDeviceSettings(_ change: (inout DeviceSettingsInfo) -> Void) {
        session.updateDeviceSettings(change)
    }

    private func deviceSettingsChanged(_ next: DeviceSettingsInfo) {
        guard let app else { return }
        libraries = app.libraries()
        if currentLibrary?.isHidden == true && !next.showHiddenLibrary, let main = libraries.first(where: { $0.isMain }) {
            Task { await selectLibrary(main) }
        }
    }

    func zoom(_ grid: GridKind) -> Int { zooms[grid] ?? 0 }

    func setZoom(_ grid: GridKind, _ zoom: Int) {
        guard zoom != self.zoom(grid) else { return }
        zooms[grid] = zoom
        app?.setGridZoom(grid: grid, zoom: Int32(zoom))
    }

    func setGroupByDate(_ grouped: Bool) {
        guard grouped != groupByDate else { return }
        app?.setGroupByDate(grouped: grouped)
        groupByDate = grouped
    }

    /// The columns of a grid that has `base` at zoom 0, at the person's zoom for it.
    func columns(_ grid: GridKind, base: Int) -> Int {
        Int(app?.zoomColumns(base: UInt32(max(base, 1)), zoom: Int32(zoom(grid))) ?? UInt32(max(base, 1)))
    }

    // MARK: selection

    func selectAll() {
        guard let app else { return }
        let shown = (section, screen, currentLibrary?.id)
        Task {
            let keys = await app.shownKeys()
            if shown == (section, screen, currentLibrary?.id) { selected = Set(keys) }
        }
    }

    func clearSelection() { selected = [] }

    func openPhoto(index: Int, key: String, keys: [String]? = nil, album: String? = nil) {
        viewerKeys = keys
        viewerAlbum = album
        viewerIndex = index
        viewing = key
        showDetails = false
    }

    var viewerCount: Int { viewerKeys?.count ?? count }

    func viewerPhoto(_ index: Int) -> PhotoInfo? {
        guard let app else { return nil }
        if let keys = viewerKeys { return index >= 0 && index < keys.count ? app.photoByKey(key: keys[index]) : nil }
        return index >= 0 && index < count ? app.photo(index: UInt64(index)) : nil
    }

    func viewerIndex(of key: String) -> Int? {
        if let keys = viewerKeys { return keys.firstIndex(of: key) }
        return app?.indexOf(key: key).map(Int.init)
    }

    // MARK: messages

    func toast(_ text: String, action: ToastAction? = nil) { session.toast(text, action: action) }
    func confirm(title: String, message: String, confirmLabel: String, destructive: Bool = false, cancelLabel: String? = "Cancel") async -> Bool {
        await session.confirm(title: title, message: message, confirmLabel: confirmLabel, destructive: destructive, cancelLabel: cancelLabel)
    }
    func prompt(title: String, confirmLabel: String, text: String = "") async -> String? { await session.prompt(title: title, confirmLabel: confirmLabel, text: text) }
    func chooseAction(_ actions: [SheetAction]) async -> String? { await session.chooseAction(actions) }
    func present<T, V: View>(dismissible: Bool = true, @ViewBuilder _ build: (@escaping (T?) -> Void) -> V) async -> T? { await session.present(dismissible: dismissible, build) }
    func dismissDialog() { session.dismissDialog() }
    func runWithProgress<T: Sendable>(title: String, summary: (@MainActor (MaterializeProgress?) -> String)? = nil, showAfter: Duration = .milliseconds(250),
                                      _ task: @escaping @Sendable (ProgressRun) async throws -> T) async throws -> T? {
        try await session.runWithProgress(title: title, summary: summary, showAfter: showAfter, task)
    }
    func openVersionFile(_ entry: VersionEntryInfo) async { await session.openVersionFile(entry) }
    func shareLink(_ target: ShareTargetInfo, defaultTitle: String) async {
        guard let app else { return }
        await session.shareLink(target, defaultTitle: defaultTitle) { request, ticket in try app.sharedLinkCreate(request: request, ticket: ticket) }
    }

    // MARK: edits

    /// Runs `work` (calls into the core, which run on its own threads), then reads the photos again. Says what went wrong.
    private func edit<T: Sendable>(_ failure: String, _ work: @escaping @Sendable (PhotosApp) async throws -> T) async -> T? {
        guard let app else { return nil }
        do {
            let out = try await work(app)
            await reloadLocal()
            return out
        } catch {
            toast("\(failure): \(Self.describe(error))")
            return nil
        }
    }

    /// `edit` for callers outside the model (the viewer's own actions).
    func runEdit<T: Sendable>(_ failure: String, _ work: @escaping @Sendable () async throws -> T) async -> T? {
        do {
            let out = try await work()
            await reloadLocal()
            return out
        } catch {
            toast("\(failure): \(Self.describe(error))")
            return nil
        }
    }

    func setFavorite(_ keys: [String], _ on: Bool) async {
        guard let changed = await edit("Couldn't change the favorite", { try await $0.setFavorite(keys: keys, on: on) }) else { return }
        if changed == 0 { toast("Nothing changed: those may still be uploading.") }
    }

    func rotate(_ keys: [String], turns: Int64 = 1) async {
        _ = await edit("Couldn't rotate", { try await $0.rotate(keys: keys, turns: turns) })
    }

    /// A toast for a change that is done, with Undo when `token` can take it back.
    private func toastDone(_ text: String, undo token: String?) {
        toast(text, action: token.map { token in ToastAction(label: "Undo") { [weak self] in Task { await self?.undo(token) } } })
    }

    private func undo(_ token: String) async {
        guard let undone = await edit("Couldn't undo", { try await $0.core().undoChange(token: token) }) else { return }
        if !undone { toast("That can't be undone any more. History still has it.") }
    }

    /// Deletes the photos from the library (or, inside an album, from the album), with Undo. Asks
    /// first only when that could not bring everything back: photos still uploading, and, on the
    /// phone with backup on, the ones backed up from this device, which are deleted from iOS
    /// Photos too (the ones not backed up yet keep their originals there).
    func deletePhotos(_ keys: [String], fromAlbum: String? = nil) async -> Bool {
        guard !keys.isEmpty, let app else { return false }
        var deviceAssets: [String: String] = [:]
        #if os(iOS)
        if fromAlbum == nil {
            let matches = await app.deviceAssetsFor(keys: keys)
            deviceAssets = Dictionary(matches.map { ($0.key, $0.assetId) }, uniquingKeysWith: { first, _ in first })
        }
        #endif
        if let album = fromAlbum {
            guard let token = await edit("Couldn't remove", { try await $0.removeFromAlbum(album: album, keys: keys) }) else { return false }
            toastDone("Removed \(keys.count == 1 ? "1 photo" : "\(keys.count) photos") from \"\(album)\"", undo: token)
            return true
        }
        let pending = await Task.detached(priority: .userInitiated) { Set(keys.filter { app.photoByKey(key: $0)?.isPending == true }) }.value
        if pending.isEmpty, deviceAssets.isEmpty {
            guard let token = await edit("Couldn't delete", { try await $0.deletePhotos(keys: keys) }) else { return false }
            toastDone("Deleted \(keys.count == 1 ? "1 photo" : "\(keys.count) photos")", undo: token)
            return true
        }
        let unbacked = pending.filter { deviceAssets[$0] != nil }.count
        let many = keys.count > 1
        let unbackedNote = unbacked == 0 ? "" : unbacked == 1
            ? "This photo is not backed up yet. Its original stays in iOS Photos. "
            : "\(unbacked) photos are not backed up yet. Their originals stay in iOS Photos. "
        let ok = await confirm(
            title: many ? "Delete \(keys.count) photos?" : "Delete this photo?",
            message: "\(unbackedNote)They're removed from your library and albums, but earlier versions stay in the vault's history.\(deviceAssets.count > unbacked ? " Backed-up photos will also be deleted from iOS Photos." : "")",
            confirmLabel: "Delete",
            destructive: true
        )
        guard ok else { return false }
        guard await edit("Couldn't delete", { try await $0.deletePhotos(keys: keys) }) != nil else { return false }
        #if os(iOS)
        let onDevice = Array(Set(keys.filter { !pending.contains($0) }.compactMap { deviceAssets[$0] }))
        if !(await backup.deleteFromDevice(onDevice)) {
            toast("Deleted from your library. The photos remain in iOS Photos.")
        }
        #endif
        return true
    }

    /// Waits behind an "Uploading photos" dialog until none of `keys` is still on its way into the
    /// vault, so the action after it gets every photo whole (its record and thumbnail). Counts again
    /// from the library view only when the library watch reports a change (`absorb`), never on a
    /// timer. Nil when cancelled; otherwise what is left, which is only
    /// photos that failed to upload.
    func waitForUploads(_ keys: [String]) async -> SelectionFacts? {
        guard let app else { return nil }
        let (changes, feed) = AsyncStream<Void>.makeStream(bufferingPolicy: .bufferingNewest(1))
        let id = UUID()
        changeFeeds[id] = feed
        defer { changeFeeds[id] = nil; feed.finish() }
        let first = await app.selectionFacts(keys: keys)
        guard first.uploading > 0 else { return first }
        let total = Int(first.uploading)
        return (try? await runWithProgress(title: "Uploading photos", summary: { p in
            let waiting = p.map { $0.filesTotal - $0.filesDone } ?? total
            return "\(waiting) photo\(waiting == 1 ? "" : "s") waiting to upload"
        }) { run in
            run.report(MaterializeProgress(filesDone: 0, filesTotal: total))
            for await _ in changes {
                if run.isCancelled { return nil }
                let left = await app.selectionFacts(keys: keys)
                if left.uploading == 0 { return left }
                run.report(MaterializeProgress(filesDone: max(total - Int(left.uploading), 0), filesTotal: total))
            }
            return nil
        }) ?? nil
    }

    /// Moves the photos to another library, once they have finished uploading (`waitForUploads`).
    /// On the phone, moving into Archive or Hidden then deletes the ones backed up from this
    /// device from iOS Photos, which asks the person itself.
    func move(_ keys: [String], to target: LibraryInfo) async -> Int {
        guard let left = await waitForUploads(keys) else { return 0 }
        let many = keys.count > 1
        var deviceAssets: [String: String] = [:]
        #if os(iOS)
        if !target.isMain, let app {
            let matches = await app.deviceAssetsFor(keys: keys)
            deviceAssets = Dictionary(matches.map { ($0.key, $0.assetId) }, uniquingKeysWith: { first, _ in first })
        }
        #endif
        guard let result = await edit("Couldn't move", { try await $0.moveToLibrary(keys: keys, target: target.id) }) else { return 0 }
        let moved = result.keys.count
        let onDevice = Array(Set(result.keys.compactMap { deviceAssets[$0] }))
        let skipped = keys.count - moved
        let why = left.failed > 0 ? "\(left.failed) failed to upload" : "\(skipped) couldn't be moved"
        // What is about to be deleted from iOS Photos has no way back there, so it gets no Undo.
        toastDone(moved == 0
            ? "Couldn't move \(many ? "those photos" : "this photo")\(left.failed > 0 ? ": \(many ? "they" : "it") failed to upload" : "")."
            : "Moved \(moved == 1 ? "1 photo" : "\(moved) photos") to \(target.navLabel)\(skipped > 0 ? " (\(why))" : "")", undo: onDevice.isEmpty ? result.undo : nil)
        #if os(iOS)
        if !(await backup.deleteFromDevice(onDevice)) {
            toast("The \(onDevice.count > 1 ? "photos remain" : "photo remains") in iOS Photos.")
        }
        #endif
        return moved
    }

    /// The libraries photos in the current one can be moved to.
    var moveTargets: [LibraryInfo] {
        let wantsHidden = deviceSettings.showHiddenLibrary
        return libraries.filter { $0.id != currentLibrary?.id && ($0.isMain || $0.name == "Archived" || ($0.isHidden && wantsHidden)) }
    }

    /// Lets the person pick an album (or make one) and puts the photos in it.
    /// The choices of "Add to album": a new album, then every album.
    var addToAlbumActions: [SheetAction] {
        [SheetAction(key: "new", label: "New album", symbol: "folder.badge.plus")]
            + albums.map { SheetAction(key: "album:\($0.name)", label: $0.name, symbol: "rectangle.stack") }
    }

    /// Puts the photos in the album `choice` names (from `addToAlbumActions`, chosen in a menu out of
    /// the button pressed, or in an action dialog when there is none).
    func addToAlbum(_ keys: [String], choice: String? = nil) async -> Bool {
        var picked = choice
        if picked == nil { picked = await chooseAction(addToAlbumActions) }
        guard let choice = picked else { return false }
        var name: String
        if choice == "new" {
            guard let typed = await prompt(title: "New album", confirmLabel: "Create") else { return false }
            if typed.contains("/") { toast("An album name can't contain \"/\"."); return false }
            name = typed
            if let app, !app.albumExists(name: name) {
                if await edit("Couldn't make the album", { try await $0.createAlbum(name: typed) }) == nil { return false }
            }
        } else {
            name = String(choice.dropFirst("album:".count))
        }
        let target = name
        guard let left = await waitForUploads(keys) else { return false }
        guard let added = await edit("Couldn't add", { try await $0.addToAlbum(album: target, keys: keys) }) else { return false }
        let skipped = keys.count - Int(added)
        let why = left.failed > 0 ? "failed to upload" : "not added"
        toast(added == 0 ? "Nothing was added\(left.failed > 0 ? ": those photos failed to upload" : "")." : "Added \(added) to \"\(name)\"\(skipped > 0 ? " (\(skipped) \(why))" : "")")
        return true
    }

    /// Stacks the photos after asking which one the stack shows.
    func stack(_ keys: [String]) async -> Bool {
        guard let app else { return false }
        var members: [String: PhotoInfo] = [:]
        for key in keys {
            for p in app.stackMembers(key: key) where p.recordKey != nil && !p.isPending { members[p.key] = p }
        }
        let sorted = members.values.sorted { ($0.capturedMs ?? 0) > ($1.capturedMs ?? 0) }
        guard sorted.count >= 2 else { toast("Choose at least two photos that have finished uploading."); return false }
        guard let cover = await pickCover(sorted) else { return false }
        let all = sorted.map(\.key)
        guard let n = await edit("Couldn't stack those photos", { try await $0.stackPhotos(keys: all, cover: cover) }) else { return false }
        if n == 0 { toast("Couldn't stack those photos.") }
        return n > 0
    }

    private func pickCover(_ photos: [PhotoInfo]) async -> String? {
        await present { done in CoverDialog(model: self, photos: photos, done: done) }
    }

    /// Adds files (and folders, searched all the way down) to the current library.
    func importFiles(_ paths: [String], dropped: Bool = false) async {
        guard let app, !paths.isEmpty, busy == nil, await session.hasRoom(for: paths, noun: "photo") else { return }
        busy = "Adding photos…"
        defer { busy = nil; work = nil }
        do {
            let outcome = try await app.importPaths(paths: paths)
            if outcome.importStarted {
                if dropped { return }
                open(.imports)
                push(.importScreen("dropped"))
                return
            }
            await reloadLocal()
            await report(outcome, quiet: dropped)
        } catch {
            toast("Couldn't add: \(Self.describe(error))")
        }
    }

    private func report(_ o: ImportOutcomeInfo, quiet: Bool = false) async {
        var parts: [String] = []
        if o.added > 0 { parts.append("Added \(o.added) photo\(o.added == 1 ? "" : "s")") }
        if o.alreadyThere > 0 { parts.append("\(o.alreadyThere) already there") }
        if !o.conflicts.isEmpty { parts.append("\(o.conflicts.count) not added") }
        if o.notPhotos > 0 { parts.append("\(o.notPhotos) weren't photos") }
        if parts.isEmpty && o.failed.isEmpty && o.conflicts.isEmpty { parts.append("Nothing to add") }
        if !parts.isEmpty && !quiet { toast(parts.joined(separator: " · ")) }
        if !o.conflicts.isEmpty {
            let shown = o.conflicts.prefix(5).joined(separator: "\n")
            let more = o.conflicts.count > 5 ? "\nand \(o.conflicts.count - 5) more" : ""
            _ = await confirm(title: "\(o.conflicts.count) photo\(o.conflicts.count == 1 ? " was" : "s were") not added", message: shown + more, confirmLabel: "OK", cancelLabel: nil)
        }
        if !o.failed.isEmpty {
            let shown = o.failed.prefix(5).joined(separator: "\n")
            let more = o.failed.count > 5 ? "\nand \(o.failed.count - 5) more" : ""
            _ = await confirm(title: "\(o.failed.count) file\(o.failed.count == 1 ? " couldn't" : "s couldn't") be read", message: shown + more, confirmLabel: "OK", cancelLabel: nil)
        }
    }

    // MARK: describing errors

    nonisolated static func describeSignIn(_ error: Error) -> String { SessionModel.describeSignIn(error) }
    nonisolated static func describe(_ error: Error) -> String { SessionModel.describe(error) }
}

extension PhotosModel: VaultHost {
    func vaultOpened(_ app: PhotosApp) async {
        section = .library
        screen = nil
        zooms = Dictionary(uniqueKeysWithValues: [GridKind.timeline, .trips, .people, .albums].map { ($0, Int(app.gridZoom(grid: $0))) })
        libraries = app.libraries()
        currentLibrary = app.currentLibrary()
        albumSort = app.albumSort()
        albumLayout = app.albumLayout()
        groupByDate = app.groupByDate()
        let watcher = LibraryWatcher { [weak self] in Task { @MainActor in await self?.reloadLocal() } }
        self.watcher = watcher
        app.watch(listener: watcher)
        app.watchWork(listener: LibraryWatcher { [weak self] in Task { @MainActor in self?.vault.updateStatus() } })
        Log.launch("settings read, watching; reload start") // LAUNCHDBG
        _ = try? await app.reload()
        Log.launch("reload done") // LAUNCHDBG
        absorb(app)
        Log.launch("absorbed count=\(count)") // LAUNCHDBG
        if session.isMirror { return }
        #if os(iOS)
        backup.start(app)
        #endif
        if BuildFlags.semanticSearch {
            if OnnxSemanticEncoder.available { app.setSearchEncoder(encoder: OnnxSemanticEncoder()) }
            search.watch(app)
            if DevArgs.all.contains("--photo-search") { search.setEnabled(true) }
        }
        Log.launch("search set up") // LAUNCHDBG
        #if os(macOS)
        app.setDevicePhotos(host: DevicePhotoLibraryHost(changed: {}))
        Log.launch("device photos set") // LAUNCHDBG
        app.enableMacImports()
        Log.launch("mac imports enabled") // LAUNCHDBG
        #endif
        let analyzer: FaceAnalyzerHost
        if !BuildFlags.faceRecognition { analyzer = NoFaceAnalyzer() } else if DevArgs.all.contains("--fake-faces") { analyzer = DevFaceAnalyzer() } else { analyzer = VisionFaceAnalyzer() }
        app.startJobs(analyzer: analyzer)
        Log.launch("vaultOpened end") // LAUNCHDBG
    }

    func vaultClosing() {
        watcher = nil
        #if os(iOS)
        backup.stop()
        #endif
        search.stop()
        searching = false
        count = 0
        viewing = nil
        selected = []
        libraries = []
        currentLibrary = nil
    }

    func vaultRefreshed(_ app: PhotosApp, _ result: Result<Bool, Error>) async {
        var changed = false
        switch result {
        case .success(let applied): changed = applied
        case .failure(let error):
            self.error = Self.describe(error)
            changed = (try? await app.reload()) ?? false
        }
        readLists(app)
        if changed || version == 0 { absorb(app) }
    }

    func vaultSignedIn() async {
        Task { await showWelcomeIfNew() }
    }

    func readWork(_ app: PhotosApp) -> Bool {
        work = app.workProgress()
        return work != nil
    }
}

extension PhotosApp: VaultApp {
    public func refreshFromServer() async throws -> Bool { try await refresh() }
}
