import BunkerliUI
import BunkerliKit
import SwiftUI
import UniformTypeIdentifiers
#if os(macOS)
import AppKit

/// The macOS app: one window with the sidebar, started by the `BunkerliPhotos` executable.
public struct BunkerliPhotosMacApp: App {
    @NSApplicationDelegateAdaptor(MacAppDelegate.self) private var appDelegate
    @State private var model = PhotosModel()

    public init() {
        Log.start()
        Log.launch("app init") // LAUNCHDBG
        DevArgs.hideFromAppKit()
        if DevArgs.all.contains("--selftest") {
            SelfTest.runAndExit()
        }
        Snapshot.scheduleIfAsked()
    }

    public var body: some Scene {
        Window("Bunkerli Photos", id: "main") {
            RootView(model: model)
                .frame(minWidth: 720, minHeight: 460)
        }
        .windowToolbarStyle(.unified)
        .defaultSize(width: 1220, height: 800)
        .commands { PhotosCommands(model: model) }

        WindowGroup("Mirror", id: "mirror", for: String.self) { $slot in
            if let slot {
                PhotosMirrorWindow(main: model, slot: slot)
                        .frame(minWidth: 720, minHeight: 460)
            }
        }
        .windowToolbarStyle(.unified)
        .defaultSize(width: 1220, height: 800)
    }
}

/// The menu bar: adding photos, and what a Mac app offers for the selection.
struct PhotosCommands: Commands {
    let model: PhotosModel

    var body: some Commands {
        CommandGroup(after: .newItem) {
            Button("Add Photos and Videos…") { addFiles(model) }
                .keyboardShortcut("o", modifiers: [.command])
                .disabled(model.phase != .ready || model.session.isMirror)
        }
        CommandGroup(replacing: .appSettings) {
            Button("Settings…") { model.open(.settings) }
                .keyboardShortcut(",", modifiers: [.command])
                .disabled(model.phase != .ready || model.session.isMirror)
        }
    }
}

/// The system file picker: several files at a time, folders too.
@MainActor
func addFiles(_ model: PhotosModel) {
    let panel = NSOpenPanel()
    panel.allowsMultipleSelection = true
    panel.canChooseFiles = true
    panel.canChooseDirectories = true
    panel.prompt = "Add"
    panel.allowedContentTypes = [.image, .movie, .folder]
    guard panel.runModal() == .OK else { return }
    let paths = panel.urls.map(\.path)
    Task { await model.importFiles(paths) }
}
#endif

struct RootView: View {
    let model: PhotosModel
    #if os(macOS)
    @Environment(\.openWindow) private var openWindow
    #endif

    /// `--auto <server> <username> <password>` signs in at launch, for trying the app.
    private var autoLogin: (String, String, String)? {
        let a = DevArgs.all
        guard let i = a.firstIndex(of: "--auto"), a.count > i + 3 else { return nil }
        return (a[i + 1], a[i + 2], a[i + 3])
    }

    var body: some View {
        EulaGate {
            ZStack {
                Group {
                    switch model.phase {
                    #if os(macOS)
                    case .ready, .opening: ShellView(model: model)
                    #else
                    case .ready, .opening: PhoneShell(model: model)
                    #endif
                    default: SignInView(model: model.vault, appName: "Bunkerli Photos").phoneToasts(model.session)
                    }
                }
                DialogHost(model: model.session)
                #if os(macOS)
                ToastHost(model: model.session)
                #endif
            }
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            ReadOnlyFooter(shown: model.session.isMirror, note: mirrorReadingNote(model.vault.mirrorConnection, model.session.mirrorInfo), close: { model.vault.closeMirror() })
        }
        .task {
            Log.launch("root task") // LAUNCHDBG
            Log.watchMainThread() // LAUNCHDBG
            #if os(macOS)
            EscapeKey.install(model)
            #endif
            if autoLogin == nil { await model.vault.restore() }
            if let (server, user, pass) = autoLogin, model.phase == .signedOut {
                await model.vault.signIn(server: server, username: user, password: pass, create: DevArgs.all.contains("--register"))
                let a = DevArgs.all
                if let i = a.firstIndex(of: "--view"), a.count > i + 1, let n = Int(a[i + 1]) {
                    if let key = model.app?.photo(index: UInt64(n))?.key { model.openPhoto(index: n, key: key) } else { model.devPendingView = n }
                }
                if a.contains("--favorites") { model.select(.favorites) }
                if a.contains("--albums") { model.select(.albums) }
                if a.contains("--trips") { model.select(.trips) }
                if a.contains("--people") { model.select(.people) }
                if a.contains("--duplicates") {
                    #if os(iOS)
                    model.push(.section(.duplicates))
                    #else
                    model.select(.duplicates)
                    #endif
                }
                if a.contains("--people-on"), let app = model.app {
                    Task { try? await app.peopleSetEnabled(on: true); await app.peopleRunNow() }
                }
                if let i = a.firstIndex(of: "--album-layout"), a.count > i + 1 { model.setAlbumLayout(a[i + 1]) }
                if a.contains("--settings") { model.open(.settings) }
                if a.contains("--history") { model.open(.history) }
                #if os(macOS)
                if a.contains("--search") { model.openSearch() }
                #endif
                if a.contains("--map") { model.select(.map) }
                if let i = a.firstIndex(of: "--make-albums"), a.count > i + 1, let n = Int(a[i + 1]), let app = model.app {
                    try? await app.addSamplePhotos(count: UInt32(a.count > i + 2 ? Int(a[i + 2]) ?? 30 : 30))
                    _ = try? await app.reload()
                    let keys = (0..<Int(app.count())).compactMap { app.photo(index: UInt64($0))?.key }
                    for i in 0..<n {
                        let name = "Album \(String(format: "%03d", i))"
                        try? await app.createAlbum(name: name)
                        let take = keys.shuffled().prefix(1 + (i * 37) % min(300, max(keys.count, 1)))
                        _ = try? await app.addToAlbum(album: name, keys: Array(take))
                    }
                    model.select(.albums)
                }
                // --album <Name_with_underscores>:<place in the timeline>,…
                if a.contains("--album"), let app = model.app {
                    for _ in 0..<60 where app.count() == 0 { try? await Task.sleep(for: .milliseconds(500)) }
                    let keys = (0..<app.count()).compactMap { app.photo(index: $0)?.key }
                    for i in a.indices where a[i] == "--album" && a.count > i + 1 {
                        let parts = a[i + 1].split(separator: ":").map(String.init)
                        let name = parts[0].replacingOccurrences(of: "_", with: " ")
                        try? await app.createAlbum(name: name)
                        _ = try? await app.addToAlbum(album: name, keys: parts.last?.split(separator: ",").compactMap { Int($0) }.filter(keys.indices.contains).map { keys[$0] } ?? [])
                    }
                }
                if a.contains("--albums-bench") { model.select(.albums) }
                if let i = a.firstIndex(of: "--open-person"), a.count > i + 1 { model.select(.people); model.push(.person(a[i + 1])) }
                if let i = a.firstIndex(of: "--open-album"), a.count > i + 1, let n = Int(a[i + 1]), n < model.albums.count { model.select(.albums); model.openAlbum = model.albums[n].name }
                if let i = a.firstIndex(of: "--goto"), a.count > i + 1 { model.devGoto(a[i + 1]) }
            }
        }
        .modifier(LockWhenLeft(model: model))
        .modifier(ReloadSettingsWhenActive(model: model.session))
        .modifier(CatchUpWatch(model: model))
        .onAppear {
            #if os(macOS)
            model.session.browseMirror = { slot in openWindow(id: "mirror", value: slot) }
            #else
            model.session.browseMirror = { slot in model.browsingMirror = slot }
            #endif
        }
        #if os(iOS)
        .fullScreenCover(item: Binding(get: { model.browsingMirror.map(MirrorSlot.init) }, set: { model.browsingMirror = $0?.id })) { slot in
            PhotosMirrorWindow(main: model, slot: slot.id, close: { model.browsingMirror = nil })
        }
        #endif
    }
}

/// Keeps `model.catchingUp` to what the core says, read off the main thread whenever an activity changes.
private struct CatchUpWatch: ViewModifier {
    let model: PhotosModel

    private struct Key: Hashable {
        let app: ObjectIdentifier?
        let library: String?
    }

    func body(content: Content) -> some View {
        content.task(id: Key(app: model.app.map(ObjectIdentifier.init), library: model.currentLibrary?.id)) {
            guard let app = model.app else {
                model.catchingUp = [:]
                return
            }
            let (changes, feed) = AsyncStream<Void>.makeStream(bufferingPolicy: .bufferingNewest(1))
            app.watchCatchingUp(listener: LibraryWatcher { feed.yield() })
            defer { app.unwatchCatchingUp() }
            feed.yield()
            for await _ in changes {
                let rows = await Task.detached(priority: .utility) { app.catchingUp() }.value
                guard !Task.isCancelled else { return }
                let read = Dictionary(rows.map { ($0.screen, CatchUp.catchingUp(fraction: $0.progress.flatMap { $0.total > 0 ? Double($0.done) / Double($0.total) : nil })) }, uniquingKeysWith: { a, _ in a })
                if read != model.catchingUp { model.catchingUp = read }
            }
        }
    }
}

/// Locks the Hidden library when the app is put away (hidden or left on macOS, sent to the
/// background on iOS).
private struct LockWhenLeft: ViewModifier {
    let model: PhotosModel
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        #if os(macOS)
        content
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didHideNotification)) { _ in model.lockHidden() }
            .onReceive(NotificationCenter.default.publisher(for: NSApplication.didResignActiveNotification)) { _ in model.lockHidden() }
        #else
        content.onChange(of: phase) { if phase != .active { model.lockHidden() } }
        #endif
    }
}

#if os(macOS)
/// Sidebar and the screen it has selected, from the moment a remembered account starts opening.
struct ShellView: View {
    let model: PhotosModel

    var body: some View {
        NavigationSplitView {
            Sidebar(model: model)
        } detail: {
            ZStack {
                Theme.void
                content.environment(\.headerShown, model.viewing == nil)
                if let key = model.viewing {
                    ViewerView(model: model, key: key).background(Theme.void)
                }
            }
            .ignoresSafeArea(edges: .vertical)
        }
    }

    @ViewBuilder
    private var content: some View {
        if model.searching {
            SearchScreen(model: model)
        } else if let screen = model.screen {
            switch screen {
            case .settings:
                switch model.openSettingsPage {
                case .acknowledgements: AcknowledgementsScreen(back: { model.pop() })
                case .eula: EulaScreen(back: { model.pop() })
                case nil: PhotoSettingsScreen(model: model)
                }
            case .history: FirstCatchUp(session: model.session, title: screen.title) { HistoryScreen(model: model.session, revealHidden: { await HiddenLock.confirm("see hidden changes") }) }
                .environment(\.catchUp, model.catchUp(.history))
            case .sync: SyncScreen(model: model.session) { PhotoConflictsGroup(model: model) }
            case .sharedLinks: SharedLinksScreen(model: model.session)
            case .imports:
                if let owner = model.openImport { ImportRoute(model: model, owner: owner) } else { ImportsScreen(model: model.session, hasForm: ImportRoute.forms.contains) }
            default:
                Screen(floating: false) { Header(title: screen.title) { EmptyView() } } content: { NotBuilt(symbol: screen.symbol, title: screen.title) }
            }
        } else {
            FirstCatchUp(session: model.session, title: model.section.label) { section }
        }
    }

    @ViewBuilder
    private var section: some View {
            switch model.section {
            case .library, .favorites: PhotosScreen(model: model)
            case .albums: AlbumsScreen(model: model)
            case .trips: TripsScreen(model: model)
            case .people: PeopleScreen(model: model)
            case .duplicates:
                if let keys = model.openCompare { CompareScreen(model: model, keys: keys) } else { DuplicatesScreen(model: model) }
            case .map:
                Screen(floating: false) { Header(title: model.section.label) { EmptyView() } } content: { PhotoMapScreen(model: model) }
            case .deleted: DeletedPhotosScreen(model: model)
            default:
                Screen(floating: false) { Header(title: model.section.label) { EmptyView() } } content: { NotBuilt(symbol: model.section.symbol, title: model.section.label) }
            }
    }
}

#endif

/// The timeline (or favourites): the grid under a header with the month on screen, and the viewer
/// over it when a photo is open.
struct PhotosScreen: View {
    let model: PhotosModel

    var body: some View {
        Screen {
            if model.selecting {
                SelectionHeader(model: model)
            } else {
                Header(title: model.headerTitle.isEmpty || !model.headerShowsDate ? (model.section == .library ? (model.currentLibrary?.navLabel ?? "Library") : model.section.label) : model.headerTitle, group: AnyView(ZoomButtons(model: model, grid: .timeline))) {
                    #if os(macOS)
                    MacIconButton(symbol: "calendar", label: "Group by date", tint: model.groupByDate ? Theme.cipher : nil) { model.setGroupByDate(!model.groupByDate) }
                        .accessibilityAddTraits(model.groupByDate ? .isSelected : [])
                    #endif
                    if model.section == .library { SearchButton(model: model) }
                    #if os(macOS)
                    if !model.session.isMirror { AddMenu(model: model) }
                    #endif
                } menu: {
                    #if os(iOS)
                    Toggle(isOn: Binding(get: { model.groupByDate }, set: { model.setGroupByDate($0) })) { Label("Group by date", systemImage: "calendar") }
                    #endif
                }
            }
        } content: {
            GridView(model: model)
                .overlay { DateScrubMarks(model: model) }
                .edgeToEdge()
                #if os(macOS)
                .onDrop(of: [.fileURL], isTargeted: nil) { providers in dropFiles(providers, model) }
                #else
                .refreshesFromServer(on: model.session.core) { await model.vault.refresh() }
                #endif
            if model.phase == .ready && model.count == 0 && model.busy == nil {
                MessageState(symbol: model.section == .favorites ? "star" : "photo.on.rectangle", text: model.section == .favorites ? "No favorites yet" : "Nothing here yet")
                    .fixedSize().frame(maxWidth: .infinity, maxHeight: .infinity)
            }
            #if os(iOS)
            if model.section == .library && !model.selecting {
                VStack { Spacer(); CleanUpNotice(model: model) }
            }
            #endif
            if let busy = model.busy {
                VStack { Spacer(); WorkCapsule(text: workLine(busy, model.work)).padding(.bottom, 20) }
            }
        }
    }
}

private func workLine(_ busy: String, _ work: WorkProgress?) -> String {
    guard let work, work.total > 0 else { return busy }
    return "\(work.label) \(work.done)/\(work.total)"
}

#if os(macOS)
/// Files dropped on the window go into the library, folders searched all the way down (ignored
/// while a photo is open).
@MainActor
func dropFiles(_ providers: [NSItemProvider], _ model: PhotosModel) -> Bool {
    guard model.viewing == nil, model.phase == .ready, !model.session.isMirror else { return false }
    var paths: [String] = []
    let group = DispatchGroup()
    for provider in providers {
        group.enter()
        _ = provider.loadObject(ofClass: URL.self) { url, _ in
            if let url { paths.append(url.path) }
            group.leave()
        }
    }
    group.notify(queue: .main) { Task { @MainActor in await model.importFiles(paths, dropped: true) } }
    return true
}

#endif

/// A grid's zoom in its header: − for smaller tiles (more per row), + for larger, grouped (on the
/// phone, the header's ⋯ menu's first row).
struct ZoomButtons: View {
    let model: PhotosModel
    let grid: GridKind

    #if os(macOS)
    var body: some View {
        HStack(spacing: 0) { buttons }
            .buttonStyle(.borderless)
            .labelStyle(.iconOnly)
            .foregroundStyle(.primary)
            .padding(.horizontal, Theme.Space.xs)
    }

    private let side: CGFloat = 28
    #else
    var body: some View { buttons }
    #endif

    @ViewBuilder
    private var buttons: some View {
        let zoom = model.zoom(grid)
        let range = PhotosModel.zoomRange
        Button { model.setZoom(grid, zoom - 1) } label: { label("Zoom out", "minus") }
            .disabled(zoom <= range.lowerBound)
            .accessibilityLabel("Zoom out")
            .help("Zoom out")
        Button { model.setZoom(grid, zoom + 1) } label: { label("Zoom in", "plus") }
            .disabled(zoom >= range.upperBound)
            .accessibilityLabel("Zoom in")
            .help("Zoom in")
    }

    private func label(_ title: String, _ symbol: String) -> some View {
        #if os(macOS)
        Label(title, systemImage: symbol).frame(width: side, height: side).contentShape(Rectangle())
        #else
        Label(title, systemImage: symbol)
        #endif
    }
}

#if os(macOS)
struct AddMenu: View {
    let model: PhotosModel

    var body: some View {
        ActionMenuButton(symbol: "plus", label: "Add") {
            [SheetAction(key: "files", label: "Add photos and videos", symbol: "square.and.arrow.up")]
        } select: { _ in addFiles(model) }
    }
}

#endif

/// "Choose the cover": which photo a new stack shows in the grid; clicking one chooses it.
struct CoverDialog: View {
    let model: PhotosModel
    let photos: [PhotoInfo]
    let done: (String?) -> Void

    private static let columns = 5
    private static let maxWidth: CGFloat = 460
    /// The grid's width as laid out: 460 pt, or less where the window is narrower (a phone).
    @State private var width = CoverDialog.maxWidth

    var body: some View {
        let rows = (photos.count + Self.columns - 1) / Self.columns
        let side = (width - tileGap * CGFloat(Self.columns - 1)) / CGFloat(Self.columns)
        AlertCard(title: "Choose the cover", message: "The stack shows this photo in the grid; the others are in the strip when you open it.", width: Self.maxWidth + Theme.Space.xxl * 2) {
            GridView(model: model, list: GridList(photos: photos, version: 0, open: { done(photos[$0].key) }),
                     columns: Self.columns, topInset: 0)
                .frame(maxWidth: Self.maxWidth)
                .frame(height: min(CGFloat(rows) * (side + tileGap), 320))
                .background { GeometryReader { g in Color.clear.onChange(of: g.size.width, initial: true) { width = g.size.width } } }
                .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.s))
        } actions: {
            AlertButton(label: "Cancel", color: Theme.inkDim) { done(nil) }
        }
    }
}



