import BunkerliFinder
import BunkerliKit
import BunkerliDriveKit
import BunkerliUI
import SwiftUI
#if os(macOS)
import AppKit
#else
import QuickLook
#endif

extension AppIdentity {
    static let keep = AppIdentity(name: "Bunkerli Drive", executable: "BunkerliDrive", kind: .files)
}

#if os(macOS)
/// The macOS app: one window with the sidebar, started by the `BunkerliDrive` executable.
public struct BunkerliDriveMacApp: App {
    @NSApplicationDelegateAdaptor(MacAppDelegate.self) private var appDelegate
    @State private var model = KeepModel()

    public init() {
        AppIdentity.current = .keep
        Log.start()
        DevArgs.hideFromAppKit()
        Snapshot.scheduleIfAsked()
    }

    public var body: some Scene {
        Window("Bunkerli Drive", id: "main") {
            KeepRootView(model: model)
                .frame(minWidth: 720, minHeight: 460)
        }
        .windowToolbarStyle(.unified)
        .defaultSize(width: 1100, height: 740)
        .commands { KeepCommands(model: model) }

        WindowGroup("Mirror", id: "mirror", for: String.self) { $slot in
            if let slot {
                KeepMirrorWindow(main: model, slot: slot)
                        .frame(minWidth: 720, minHeight: 460)
            }
        }
        .windowToolbarStyle(.unified)
        .defaultSize(width: 1100, height: 740)
    }
}

/// The menu bar: uploading into the folder on show.
struct KeepCommands: Commands {
    let model: KeepModel

    var body: some Commands {
        CommandGroup(after: .newItem) {
            Button("Upload Files…") {
                Task {
                    let parent = model.currentFolder
                    await uploadPicked(model: model, into: parent, await pickFiles())
                }
            }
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

extension KeepModel: EscapeResponder {
    var dialogOpen: Bool { session.dialog != nil }

    func escape() -> Bool {
        if session.dialog != nil { session.dismissDialog(); return true }
        for handler in session.escapeHandlers.reversed() where handler.run() { return true }
        return false
    }
}
#endif

extension KeepModel {
    /// The folder on show, where dropped and picked files go.
    var currentFolder: [String] {
        #if os(macOS)
        for route in stack.reversed() {
            if case .folder(let path) = route { return path }
            if case .place = route { break }
        }
        return ["Files"]
        #else
        for route in (paths[tab] ?? []).reversed() { if case .folder(let path) = route { return path } }
        return ["Files"]
        #endif
    }
}

struct KeepRootView: View {
    let model: KeepModel
    #if os(macOS)
    @Environment(\.openWindow) private var openWindow
    #else
    @Environment(\.scenePhase) private var scenePhase
    #endif

    /// `--auto <server> <username> <password> [--register]` signs in at launch, for trying the app.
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
                    case .ready, .opening: KeepShell(model: model)
                    default: SignInView(model: model.vault, appName: "Bunkerli Drive").phoneToasts(model.session)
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
        .modifier(ReloadSettingsWhenActive(model: model.session))
        .onAppear {
            #if os(macOS)
            model.session.browseMirror = { slot in openWindow(id: "mirror", value: slot) }
            #else
            model.session.browseMirror = { slot in model.browsingMirror = slot }
            #endif
        }
        #if os(iOS)
        .fullScreenCover(item: Binding(get: { model.browsingMirror.map(MirrorSlot.init) }, set: { model.browsingMirror = $0?.id })) { slot in
            KeepMirrorWindow(main: model, slot: slot.id, close: { model.browsingMirror = nil })
        }
        #endif
        #if os(macOS)
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in Task { await model.finder.recheck() } }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didHideNotification)) { _ in model.lockNotes() }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didResignActiveNotification)) { _ in model.lockNotes() }
        #else
        .task(id: scenePhase) { if scenePhase == .active { await model.finder.recheck() } }
        .onChange(of: scenePhase) { if scenePhase == .background { model.lockNotes() } }
        #endif
        .task { await model.finder.ensure() }
        .task {
            #if os(macOS)
            EscapeKey.install(model)
            #endif
            if autoLogin == nil { await model.vault.restore() }
            if let (server, user, pass) = autoLogin, model.phase == .signedOut {
                await model.vault.signIn(server: server, username: user, password: pass, create: DevArgs.all.contains("--register"))
            }
            let a = DevArgs.all
            if let i = a.firstIndex(of: "--upload"), a.count > i + 1 {
                let dir = URL(fileURLWithPath: a[i + 1])
                let items = (try? FileManager.default.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil)) ?? []
                await dropFiles(model: model, into: ["Files"], items)
            }
            if let i = a.firstIndex(of: "--open"), a.count > i + 1 {
                model.push(.folder(["Files"] + a[i + 1].split(separator: "/").map(String.init)))
            }
            if let i = a.firstIndex(of: "--dialog"), a.count > i + 1, let app = model.app {
                switch a[i + 1] {
                case "password": await model.session.changePassword()
                case "folder": _ = await chooseFolder(model: model, app: app, prompt: "Move 2 items to…", actionLabel: "Move here", start: ["Files"])
                case "newfolder": _ = await model.session.prompt(title: "New folder", confirmLabel: "Create")
                default: break
                }
            }
            if let i = a.firstIndex(of: "--place"), a.count > i + 1, let place = KeepPlace(rawValue: a[i + 1]) { model.push(.place(place)) }
            if let i = a.firstIndex(of: "--goto"), a.count > i + 1 { model.devGoto(a[i + 1]) }
        }
    }
}

extension KeepModel {
    /// `--goto <step,step…>`: opens a screen at launch for the screenshot tests
    /// (`tests/ui/snapshots.sh`): `place:<KeepPlace>`, `folder:<a/b>`, `versions:<a/b.txt>`,
    /// `import:<owner>`, `mirror:add`, `tab:<KeepTab>` (the phone's tabs).
    func devGoto(_ steps: String) {
        for step in steps.split(separator: ",") {
            let parts = step.split(separator: ":", maxSplits: 1).map(String.init)
            let value = parts.count > 1 ? parts[1] : ""
            let path = ["Files"] + value.split(separator: "/").map(String.init)
            switch parts[0] {
            case "place": if let p = KeepPlace(rawValue: value) { choose(.place(p)) }
            case "folder": push(.folder(path))
            case "versions": push(.versions(path))
            case "import": push(.importScreen(value))
            case "mirror": push(.mirrorForm(.add))
            case "tab":
                #if os(iOS)
                if let t = KeepTab(rawValue: value) { tab = t; paths[t] = [] }
                #endif
            default: Log.info("--goto: unknown step \(step)")
            }
        }
    }
}

/// What a route shows, the same on both platforms.
struct KeepRouteView: View {
    let model: KeepModel
    let route: KeepRoute

    var body: some View {
        switch route {
        case .folder(let path): FirstCatchUp(session: model.session, title: path.count > 1 ? path.last ?? "Files" : "Files") { BrowseScreen(model: model, path: path).id(path) }
        case .place(let place): KeepPlaceView(model: model, place: place)
        case .versions(let path): FileVersionsScreen(model: model, path: path)
        case .importScreen(let owner): KeepImportRoute(model: model, owner: owner)
        case .mirrorForm(let target): MirrorFormScreen(model: model.session, target: target)
        case .acknowledgements: AcknowledgementsScreen(back: { model.pop() })
        case .eula: EulaScreen(back: { model.pop() })
        case .note(let id):
            #if os(iOS)
            NoteEditorScreen(model: model, id: id).id(id)
            #else
            EmptyView()
            #endif
        }
    }
}

struct KeepPlaceView: View {
    let model: KeepModel
    let place: KeepPlace

    var body: some View {
        switch place {
        case .notes: FirstCatchUp(session: model.session, title: place.title) { NotesScreen(model: model) }
        case .offline: FirstCatchUp(session: model.session, title: place.title) { OfflineScreen(model: model) }
        case .lostAndFound: FirstCatchUp(session: model.session, title: place.title) { LostFoundScreen(model: model) }
        case .duplicates: FirstCatchUp(session: model.session, title: place.title) { FileDuplicatesScreen(model: model) }
        case .imports: ImportsScreen(model: model.session)
        case .sharedLinks: SharedLinksScreen(model: model.session)
        case .sync: SyncScreen(model: model.session) { FileConflictsGroup(model: model) }
        case .history: FirstCatchUp(session: model.session, title: place.title) { HistoryScreen(model: model.session) }
        case .settings: KeepSettingsScreen(model: model)
        }
    }
}

/// Keep's Settings: the shared page with "Ask before uploading archives", the file count, and
/// Change password.
struct KeepSettingsScreen: View {
    let model: KeepModel

    private var actions: [SettingsAction] {
        var out = [SettingsAction(label: "Change password", symbol: "lock") { Task { await model.session.changePassword() } }]
        #if os(macOS)
        if FinderDomain.showsLocations, model.session.deviceSettings.filesLocation {
            out.append(SettingsAction(label: "Reset Finder location", symbol: "folder") { Task { await model.resetFinder() } })
        }
        #endif
        out.append(SettingsAction(label: "Licence agreement", symbol: "checkmark.seal") { model.push(.eula) })
        out.append(SettingsAction(label: "Acknowledgements", symbol: "doc.text") { model.push(.acknowledgements) })
        return out
    }

    private var showInTitle: String {
        #if os(macOS)
        "Show in Finder"
        #else
        "Show in Files"
        #endif
    }

    var body: some View {
        let app = model.app
        SettingsScreen(model: model.session, itemCount: { try? app?.fileCountLabel() },
                       actions: actions,
                       showArchiveWarning: true) {
            EmptyView()
        } deviceRows: {
            if FinderDomain.showsLocations {
                SettingsSwitchRow(title: showInTitle, value: Binding(get: { model.session.deviceSettings.filesLocation },
                                                                     set: { on in model.session.updateDeviceSettings { $0.filesLocation = on } }))
            }
        }
    }
}

#if os(macOS)
/// The sidebar beside the window's one navigator (`MacFilesShell`): Files, then everything that
/// hangs off the vault as a whole; folders and what is opened from them fill the area to its
/// right while the sidebar stays.
struct KeepShell: View {
    let model: KeepModel

    var body: some View {
        NavigationSplitView {
            KeepSidebar(model: model)
        } detail: {
            ZStack {
                Theme.void
                if model.app == nil {
                    Color.clear
                } else if let route = model.stack.last {
                    KeepRouteView(model: model, route: route)
                } else {
                    BrowseScreen(model: model, path: ["Files"]).id(["Files"])
                }
            }
            .ignoresSafeArea(edges: .vertical)
            .onDrop(of: [.fileURL], isTargeted: nil) { providers in
                guard model.app != nil, !model.session.isMirror else { return false }
                let target = model.currentFolder
                var urls: [URL] = []
                let group = DispatchGroup()
                for provider in providers {
                    group.enter()
                    _ = provider.loadObject(ofClass: URL.self) { url, _ in
                        if let url { DispatchQueue.main.async { urls.append(url) } }
                        group.leave()
                    }
                }
                group.notify(queue: .main) { Task { @MainActor in await dropFiles(model: model, into: target, urls) } }
                return true
            }
        }
    }
}

#endif

enum KeepSidebarItem: Hashable {
    case files
    case place(KeepPlace)
}

struct KeepSidebar: View {
    let model: KeepModel

    private var selection: Binding<KeepSidebarItem?> {
        Binding(
            get: { model.sidebarItem },
            set: { if let item = $0, model.app != nil { model.choose(item) } }
        )
    }

    var body: some View {
        List(selection: selection) {
            Section {
                Label("Files", systemImage: "folder").tag(KeepSidebarItem.files).help("Show all files")
                ForEach(model.session.isMirror ? [] : [KeepPlace.notes, .offline, .lostAndFound, .duplicates, .imports, .sharedLinks, .sync, .history, .settings], id: \.self) { place in row(place) }
            }
        }
        .listStyle(.sidebar)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if !model.session.isMirror {
                SidebarUserRow(model: model.session, vault: model.vault)
            }
        }
        .frame(minWidth: 220, idealWidth: 240, maxWidth: 360)
        .navigationSplitViewColumnWidth(min: 220, ideal: 240, max: 360)
    }

    private func row(_ place: KeepPlace) -> some View {
        HStack {
            Label(place.title, systemImage: place.symbol)
            Spacer()
            if (place == .sync && model.syncActive) || (place == .imports && model.imports.running) { ActivityRing() }
        }
        .tag(KeepSidebarItem.place(place))
        .help(place.hint)
    }
}

#if os(iOS)
/// The phone app (`IosFilesShell`): Files and Available offline as tabs, everything else under
/// More. Each tab keeps its own stack; tapping the tab on show goes back to its first screen.
struct KeepShell: View {
    @Bindable var model: KeepModel
    @Environment(\.scenePhase) private var scenePhase
    @State private var unsaved: String?

    var body: some View {
        AdaptiveLayout { mode in
            if mode == .desktop { KeepPadShell(model: model) } else { tabs }
        }
        .quickLookPreview(Binding(get: { model.session.previewFile }, set: { model.session.previewFile = $0 }))
        .onAppear { QuickLook.shared.model = model.session }
        .onChange(of: scenePhase) {
            if scenePhase == .active {
                if let unsaved { model.toast(unsaved) }
                unsaved = nil
                Task { await saveSharedFiles(model: model) }
            }
            if scenePhase == .background, let app = model.app { saveNotes(app) }
        }
        .task(id: model.app != nil) { await saveSharedFiles(model: model) }
    }

    /// Saves the open note as the app goes to the background, holding off its suspension; a
    /// failure is shown when the app comes back.
    private func saveNotes(_ app: KeepApp) {
        let hold = UIApplication.shared.beginBackgroundTask()
        Task(priority: .userInitiated) {
            do { try await app.flushNotes() } catch { unsaved = "Couldn't save the note: \(SessionModel.describe(error))" }
            UIApplication.shared.endBackgroundTask(hold)
        }
    }

    private var tabs: some View {
        TabView(selection: tabSelection) {
            ForEach(KeepTab.allCases, id: \.self) { tab in
                stack(tab)
                    .tabItem { Label(tab.label, systemImage: tab.symbol) }
                    .tag(tab)
            }
        }
        .modifier(FullTabBar())
    }

    private var tabSelection: Binding<KeepTab> {
        Binding(
            get: { model.tab },
            set: { tab in
                if tab == model.tab { model.paths[tab] = [] }
                model.tab = tab
            }
        )
    }

    private func path(_ tab: KeepTab) -> Binding<[KeepRoute]> {
        Binding(get: { model.paths[tab] ?? [] }, set: { model.paths[tab] = $0 })
    }

    private func stack(_ tab: KeepTab) -> some View {
        NavigationStack(path: path(tab)) {
            KeepTabRoot(model: model, tab: tab)
                .navigationDestination(for: KeepRoute.self) { KeepRouteView(model: model, route: $0) }
        }
        .toasts(model.session)
    }
}

/// The desktop layout on iOS (an iPad held sideways): the Mac's sidebar beside
/// one stack. It is another view of the tabs' state, so turning the device keeps the place: Files
/// and Offline are their tabs, and the other places sit at the bottom of More's stack.
private struct KeepPadShell: View {
    @Bindable var model: KeepModel

    var body: some View {
        NavigationSplitView(columnVisibility: .constant(.all)) {
            KeepSidebar(model: model)
                .toolbar(removing: .sidebarToggle)
        } detail: {
            NavigationStack(path: path) {
                root
                    .navigationDestination(for: KeepRoute.self) { KeepRouteView(model: model, route: $0) }
            }
            .id(rootKey)
        }
        .navigationSplitViewStyle(.balanced)
        .toasts(model.session)
        .onAppear { model.enterSidebar() }
    }

    private var moreRoot: KeepRoute? { model.tab == .more ? model.paths[.more]?.first : nil }

    private var rootKey: String { moreRoot.map { "more.\($0)" } ?? model.tab.rawValue }

    @ViewBuilder
    private var root: some View {
        if let moreRoot { KeepRouteView(model: model, route: moreRoot) } else { KeepTabRoot(model: model, tab: model.tab) }
    }

    private var path: Binding<[KeepRoute]> {
        let tab = model.tab
        let kept = moreRoot.map { [$0] } ?? []
        return Binding(get: { Array((model.paths[tab] ?? []).dropFirst(kept.count)) }, set: { model.paths[tab] = kept + $0 })
    }
}

/// A tab's first screen.
private struct KeepTabRoot: View {
    let model: KeepModel
    let tab: KeepTab

    var body: some View {
        if model.app == nil {
            Theme.void.ignoresSafeArea().overlay { Header(title: tab == .offline ? "Available offline" : tab.label) { EmptyView() } }
        } else {
            switch tab {
            case .files: BrowseScreen(model: model, path: ["Files"])
            case .notes: NotesScreen(model: model)
            case .offline: OfflineScreen(model: model)
            case .more: KeepMoreScreen(model: model)
            }
        }
    }
}

/// The last tab (`MoreScreen`): everything that has no tab of its own.
struct KeepMoreScreen: View {
    let model: KeepModel

    var body: some View {
        Screen {
            Header(title: "More") { EmptyView() }
        } content: {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if !model.session.isMirror {
                        ItemGroup {
                            ForEach([KeepPlace.lostAndFound, .duplicates, .imports, .sharedLinks, .sync, .history, .settings], id: \.self) { row($0) }
                        }
                        ItemGroup { account }
                    }
                }
                .padding(.horizontal, Theme.Space.lg)
                .padding(.top, Theme.Space.md)
            }
        }
    }

    private func row(_ place: KeepPlace) -> some View {
        InteractiveItem(action: { model.push(.place(place)) }) {
            HStack(spacing: Theme.Space.md) {
                Image(systemName: place.symbol).font(.app(size: 17)).frame(width: 24, scaledWith: .app(size: 17)).foregroundStyle(Theme.inkDim)
                Text(place.title).font(.app(size: 15))
                Spacer()
                Image(systemName: "chevron.right").font(.app(size: 14, weight: .medium)).foregroundStyle(Theme.inkFaint)
            }
            .padding(.vertical, Theme.Space.lg)
            .contentShape(Rectangle())
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(place.title)
        .accessibilityHint(place.hint)
        .accessibilityAddTraits(.isButton)
    }

    private var account: some View {
        AccountMenu(model: model.vault) {
            HStack(spacing: Theme.Space.md) {
                Image(systemName: "person.crop.circle").font(.app(size: 22, weight: .light)).frame(width: 24, scaledWith: .app(size: 17))
                VStack(alignment: .leading, spacing: 1) {
                    Text(model.session.username).font(.app(size: 15)).foregroundStyle(Color.primary)
                    Text(model.session.serverName).font(Theme.Text.caption).foregroundStyle(Theme.inkDim)
                }
                Spacer()
                Image(systemName: "chevron.up.chevron.down").font(.app(size: 12, weight: .semibold)).foregroundStyle(Theme.inkFaint)
            }
            .padding(.vertical, Theme.Space.lg)
            .contentShape(Rectangle())
        }
        .accessibilityLabel("Switch user: \(model.session.username), \(model.session.serverName)")
    }
}

/// The phone app's whole window: sign-in, then the tabs.
/// The phone app's state, made once when the process starts: the window shows it, and a
/// processing window the system gives the app in the background opens the remembered vault in it.
@MainActor
public final class KeepPhone {
    let model: KeepModel

    public init() {
        AppIdentity.current = .keep
        Log.start()
        model = KeepModel()
        let vault = model.vault
        BackgroundWindows.register(current: { vault.accountCore }, open: { await vault.coreForBackground() })
    }
}

public struct KeepPhoneRoot: View {
    private let phone: KeepPhone

    public init(_ phone: KeepPhone) {
        self.phone = phone
        BarTitle.apply()
    }

    public var body: some View {
        KeepRootView(model: phone.model)
    }
}
#endif
