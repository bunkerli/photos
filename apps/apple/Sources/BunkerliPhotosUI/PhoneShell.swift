import BunkerliUI
#if os(iOS)
import BunkerliKit
import QuickLook
import SwiftUI

/// The phone app (`IosPhotosShell`): the library's Library, Albums, Map, Trips and People as tabs,
/// everything else (Favorites, Duplicates, the other libraries, Imports, Shared links, Sync,
/// History, Settings) under More. Each tab keeps its own stack while another is on show; tapping
/// the tab on show goes back to its first screen. A photo opens over everything, the tab bar
/// included. The tab bar is the system's, in Liquid Glass, and always shows in full.
struct PhoneShell: View {
    @Bindable var model: PhotosModel
    @Environment(\.scenePhase) private var scenePhase

    var body: some View {
        AdaptiveLayout { mode in
            if mode == .desktop { PadShell(model: model) } else { tabs }
        }
        .modifier(ViewerCover(model: model))
        .quickLookPreview($model.previewFile)
        .onAppear { QuickLook.shared.model = model.session }
        .onChange(of: scenePhase) { if scenePhase == .active { model.backup.foreground() } }
    }

    private var tabs: some View {
        TabView(selection: tabSelection) {
            ForEach(PhoneTab.shown, id: \.self) { tab in
                stack(tab)
                    .tabItem { Label(label(tab), systemImage: symbol(tab)) }
                    .tag(tab)
            }
        }
        .modifier(FullTabBar())
        .overlay { LibraryTabMenu(model: model) }
    }

    private func label(_ tab: PhoneTab) -> String {
        guard tab == .library, let library = model.currentLibrary, !library.isMain else { return tab.label }
        return library.navLabel
    }

    private func symbol(_ tab: PhoneTab) -> String {
        guard tab == .library, let library = model.currentLibrary, !library.isMain else { return tab.symbol }
        return librarySymbol(library)
    }

    /// Choosing the tab on show again goes back to its first screen.
    private var tabSelection: Binding<PhoneTab> {
        Binding(
            get: { model.tab },
            set: { tab in
                if tab == model.tab { model.paths[tab] = [] }
                model.tab = tab
                model.selected = []
            }
        )
    }

    private func path(_ tab: PhoneTab) -> Binding<[Route]> {
        Binding(get: { model.paths[tab] ?? [] }, set: { model.paths[tab] = $0 })
    }

    private func stack(_ tab: PhoneTab) -> some View {
        NavigationStack(path: path(tab)) {
            TabRoot(model: model, tab: tab, phone: true)
                .navigationDestination(for: Route.self) { RouteScreen(model: model, route: $0) }
        }
        .toasts(model.session)
    }
}

/// The desktop layout on iOS (an iPad held sideways): the Mac's sidebar beside
/// one stack. It is another view of the tabs' state, so turning the device keeps the place: a
/// sidebar row is a tab, and the More screens sit at the bottom of More's stack.
private struct PadShell: View {
    @Bindable var model: PhotosModel

    var body: some View {
        NavigationSplitView(columnVisibility: .constant(.all)) {
            Sidebar(model: model)
                .toolbar(removing: .sidebarToggle)
        } detail: {
            NavigationStack(path: path) {
                root
                    .navigationDestination(for: Route.self) { RouteScreen(model: model, route: $0) }
            }
            .id(rootKey)
        }
        .navigationSplitViewStyle(.balanced)
        .toasts(model.session)
        .onAppear { model.enterSidebar() }
    }

    private var moreRoot: Route? { model.tab == .more ? model.paths[.more]?.first : nil }

    private var rootKey: String { moreRoot.map { "more.\($0)" } ?? model.tab.rawValue }

    @ViewBuilder
    private var root: some View {
        if let moreRoot { RouteScreen(model: model, route: moreRoot) } else { TabRoot(model: model, tab: model.tab) }
    }

    private var path: Binding<[Route]> {
        let tab = model.tab
        let kept = moreRoot.map { [$0] } ?? []
        return Binding(get: { Array((model.paths[tab] ?? []).dropFirst(kept.count)) }, set: { model.paths[tab] = kept + $0 })
    }
}

/// A tab's first screen.
private struct TabRoot: View {
    let model: PhotosModel
    let tab: PhoneTab
    var phone = false

    var body: some View {
        content.environment(\.catchUp, tab.section.map { model.catchUp($0.catchUpScreen) } ?? .current)
    }

    @ViewBuilder
    private var content: some View {
        if model.app == nil {
            Theme.void.ignoresSafeArea().overlay { Header(title: tab.label) { EmptyView() } }
        } else {
            switch tab {
            case .library: FirstCatchUp(session: model.session, title: tab.label) { PhotosScreen(model: model).photoSearch(model) }
            case .albums: FirstCatchUp(session: model.session, title: tab.label) { AlbumsScreen(model: model) }
            case .map:
                FirstCatchUp(session: model.session, title: "Map") {
                    Screen { if !phone { Header(title: "Map") { EmptyView() } } } content: { PhotoMapScreen(model: model, fullBleed: phone) }
                }
            case .people: FirstCatchUp(session: model.session, title: tab.label) { PeopleScreen(model: model) }
            case .more: MoreScreen(model: model)
            }
        }
    }
}

/// What a route shows, in the tabs and beside the sidebar alike.
private struct RouteScreen: View {
    let model: PhotosModel
    let route: Route

    var body: some View {
        content.environment(\.catchUp, catchUpScreen.map(model.catchUp) ?? .current)
    }

    private var catchUpScreen: CatchUpScreen? {
        switch route {
        case .album: .albums
        case .trip: .trips
        case .person: .people
        case .section(let section): section.catchUpScreen
        case .screen(.history): .history
        default: nil
        }
    }

    @ViewBuilder
    private var content: some View {
        switch route {
        case .album(let name): AlbumScreen(model: model, album: name)
        case .trip(let trip): TripScreen(model: model, trip: trip)
        case .person(let id): PersonScreen(model: model, personId: id)
        case .section(.favorites): FirstCatchUp(session: model.session, title: PhotoSection.favorites.label) { FavoritesScreen(model: model) }
        case .section(.trips): FirstCatchUp(session: model.session, title: PhotoSection.trips.label) { TripsScreen(model: model) }
        case .section(.duplicates): FirstCatchUp(session: model.session, title: PhotoSection.duplicates.label) { DuplicatesScreen(model: model) }
        case .section(.deleted): DeletedPhotosScreen(model: model)
        case .section(let section):
            Screen { Header(title: section.label) { EmptyView() } } content: { NotBuilt(symbol: section.symbol, title: section.label) }
        case .screen(.settings): PhotoSettingsScreen(model: model)
        case .screen(.history): FirstCatchUp(session: model.session, title: "History") { HistoryScreen(model: model.session, revealHidden: { await HiddenLock.confirm("see hidden changes") }) }
        case .deviceBackup: DeviceBackupScreen(model: model)
        case .mirrorForm(let target): MirrorFormScreen(model: model.session, target: target)
        case .compare(let keys): CompareScreen(model: model, keys: keys)
        case .duplicateReview(let key): DuplicateReviewScreen(model: model, groupKey: key)
        case .screen(.sync): SyncScreen(model: model.session) { PhotoConflictsGroup(model: model) }
        case .screen(.sharedLinks): SharedLinksScreen(model: model.session)
        case .screen(.imports): ImportsScreen(model: model.session, hasForm: ImportRoute.forms.contains)
        case .importScreen(let owner): ImportRoute(model: model, owner: owner)
        case .acknowledgements: AcknowledgementsScreen(back: { model.pop() })
        case .eula: EulaScreen(back: { model.pop() })
        case .screen(let screen):
            Screen { Header(title: screen.title) { EmptyView() } } content: { NotBuilt(symbol: screen.symbol, title: screen.title) }
        }
    }
}

/// Long-pressing the first tab opens a glass menu of the libraries out of that tab: above it when
/// the tab bar runs along the bottom, beside it when the bar stands at a side (an iPhone Duo held
/// sideways).
private struct LibraryTabMenu: View {
    let model: PhotosModel
    /// Where the first tab is while the menu is open.
    @State private var anchor: TabAnchor?
    @Environment(\.layoutDirection) private var direction

    var body: some View {
        GeometryReader { geo in
            let window = geo.frame(in: .global)
            ZStack(alignment: anchor?.alignment ?? .bottomLeading) {
                TabBarLongPress { anchor = $0 }.frame(width: 0, height: 0)
                if let anchor {
                    Color.clear.contentShape(Rectangle()).onTapGesture { self.anchor = nil }
                    menu
                        .environment(\.layoutDirection, direction)
                        .padding(anchor.insets(in: window))
                        .transition(Motion.transition(.scale(scale: 0.85, anchor: anchor.unitPoint).combined(with: .opacity)))
                }
            }
            .frame(width: geo.size.width, height: geo.size.height)
            .environment(\.layoutDirection, .leftToRight)
        }
        .ignoresSafeArea()
        .animation(.spring(duration: 0.3), value: anchor)
    }

    private var menu: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(model.libraries, id: \.id) { library in
                let selected = library.id == model.currentLibrary?.id
                Button { anchor = nil; Task { await choose(library) } } label: {
                    HStack(spacing: Theme.Space.md) {
                        Image(systemName: librarySymbol(library)).frame(width: 22, scaledWith: Theme.Text.row)
                        Text(library.isMain ? "Library" : library.navLabel)
                        Spacer(minLength: Theme.Space.lg)
                        if selected { Image(systemName: "checkmark") }
                    }
                    .font(Theme.Text.row).foregroundStyle(selected ? Theme.cipher : Color.primary)
                    .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.md)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            }
        }
        .frame(width: 220)
        .modifier(GlassCard())
    }

    private func choose(_ library: LibraryInfo) async {
        if library.id != model.currentLibrary?.id {
            await model.selectLibrary(library)
            guard model.currentLibrary?.id == library.id else { return }
        }
        model.paths = [:]
        model.tab = .library
    }
}

/// The first tab's frame in the window and which side of the screen its bar is on.
private struct TabAnchor: Equatable {
    enum Edge { case bottom, leading, trailing }
    let tab: CGRect
    let edge: Edge

    private static let gap: CGFloat = 8

    var alignment: Alignment {
        switch edge {
        case .bottom: .bottomLeading
        case .trailing: .topTrailing
        case .leading: .topLeading
        }
    }

    var unitPoint: UnitPoint {
        switch edge {
        case .bottom: .bottomLeading
        case .trailing: .topTrailing
        case .leading: .topLeading
        }
    }

    /// How far the menu sits from the window's edges so its corner meets the tab.
    func insets(in window: CGRect) -> EdgeInsets {
        let gap = Self.gap
        switch edge {
        case .bottom:
            return EdgeInsets(top: 0, leading: max(tab.minX - window.minX, gap), bottom: max(window.maxY - tab.minY + gap, gap), trailing: 0)
        case .trailing:
            return EdgeInsets(top: max(tab.minY - window.minY, gap), leading: 0, bottom: 0, trailing: max(window.maxX - tab.minX + gap, gap))
        case .leading:
            return EdgeInsets(top: max(tab.minY - window.minY, gap), leading: max(tab.maxX - window.minX + gap, gap), bottom: 0, trailing: 0)
        }
    }
}

private struct GlassCard: ViewModifier {
    func body(content: Content) -> some View {
        if #available(iOS 26.0, *) {
            content.glassEffect(.regular, in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        } else {
            content.background(.regularMaterial, in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        }
    }
}

/// Attaches a long-press recogniser to the window, firing when it lands on the tab bar's first
/// tab, wherever the bar stands and whichever way the language reads.
private struct TabBarLongPress: UIViewRepresentable {
    let action: (TabAnchor) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(action: action) }
    func makeUIView(context: Context) -> UIView { Probe(coordinator: context.coordinator) }
    func updateUIView(_ view: UIView, context: Context) { context.coordinator.action = action }

    final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        var action: (TabAnchor) -> Void
        init(action: @escaping (TabAnchor) -> Void) { self.action = action }

        @objc func pressed(_ g: UILongPressGestureRecognizer) {
            guard g.state == .began, let window = g.view, let bar = Self.tabBar(in: window), !bar.isHidden, bar.window != nil else { return }
            let point = g.location(in: window)
            guard let first = Self.firstTab(in: bar, window: window), first.frame.contains(point) else { return }
            // Something over the bar (the photo viewer) has the touch, not the tab.
            guard let hit = window.hitTest(point, with: nil), first.views.contains(where: { hit.isDescendant(of: $0) || $0.isDescendant(of: hit) }), hit !== window else { return }
            let barFrame = bar.convert(bar.bounds, to: window)
            let edge: TabAnchor.Edge = barFrame.width >= barFrame.height ? .bottom : barFrame.midX > window.bounds.midX ? .trailing : .leading
            UIImpactFeedbackGenerator(style: .medium).impactOccurred()
            action(TabAnchor(tab: first.frame, edge: edge))
        }

        func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }

        private static func tabBar(in view: UIView) -> UITabBar? {
            if let bar = view as? UITabBar { return bar }
            for sub in view.subviews { if let bar = tabBar(in: sub) { return bar } }
            return nil
        }

        /// The frame, in the window, of the bar's first tab. On iOS 26 and later the bar draws its
        /// buttons in a platter elsewhere in the window, not inside the `UITabBar`, so the tab is
        /// the button labelled with the first item's title over the bar's area (both of its
        /// copies, the selected look and the plain one). The first item stays first whichever way
        /// the language reads.
        static func firstTab(in bar: UITabBar, window: UIView) -> (frame: CGRect, views: [UIView])? {
            guard let title = bar.items?.first?.title else { return nil }
            let barFrame = bar.convert(bar.bounds, to: window)
            var frame: CGRect?
            var views: [UIView] = []
            func walk(_ view: UIView) {
                guard !view.isHidden, view.alpha > 0 else { return }
                if view.isAccessibilityElement, view.accessibilityTraits.contains(.button), view.accessibilityLabel == title {
                    let own = view.convert(view.bounds, to: window)
                    if own.intersects(barFrame) {
                        frame = frame.map { $0.union(own) } ?? own
                        views.append(view)
                    }
                    return
                }
                view.subviews.forEach(walk)
            }
            walk(window)
            return frame.map { ($0, views) }
        }
    }

    final class Probe: UIView {
        let coordinator: Coordinator
        init(coordinator: Coordinator) { self.coordinator = coordinator; super.init(frame: .zero) }
        required init?(coder: NSCoder) { nil }

        private weak var installed: UILongPressGestureRecognizer?

        /// One recogniser per window, aimed at this probe's coordinator (a recogniser does not
        /// keep its target, so one left from an earlier probe would aim at nothing).
        override func didMoveToWindow() {
            super.didMoveToWindow()
            if let installed { installed.view?.removeGestureRecognizer(installed) }
            guard let window else { return }
            let press = UILongPressGestureRecognizer(target: coordinator, action: #selector(Coordinator.pressed))
            press.name = "libraryMenu"
            press.delegate = coordinator
            press.cancelsTouchesInView = false
            window.addGestureRecognizer(press)
            installed = press
        }
    }
}

/// The last tab (`MoreScreen`): everything that has no tab of its own, in rows grouped like
/// Settings; each opens on this tab's stack, so the tab bar stays.
struct MoreScreen: View {
    let model: PhotosModel

    var body: some View {
        Screen {
            Header(title: "More") { EmptyView() }
        } content: {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ItemGroup {
                        row(PhotoSection.trips.symbol, PhotoSection.trips.label, hint: PhotoSection.trips.hint) { model.push(.section(.trips)) }
                        row(PhotoSection.favorites.symbol, PhotoSection.favorites.label, hint: PhotoSection.favorites.hint) { model.push(.section(.favorites)) }
                        if !model.session.isMirror {
                            row(PhotoSection.duplicates.symbol, PhotoSection.duplicates.label, hint: PhotoSection.duplicates.hint) { model.push(.section(.duplicates)) }
                            row(PhotoSection.deleted.symbol, PhotoSection.deleted.label, hint: PhotoSection.deleted.hint) { model.push(.section(.deleted)) }
                        }
                    }
                    ItemGroup("Libraries") {
                        ForEach(model.libraries, id: \.id) { library in
                            let selected = library.id == model.currentLibrary?.id
                            row(librarySymbol(library), library.navLabel, selected: selected) { Task { await openLibrary(library) } }
                        }
                    }
                    if !model.session.isMirror {
                        ItemGroup {
                            ForEach(AppScreen.shown, id: \.self) { screen in
                                row(screen.symbol, screen.title, hint: screen.hint, id: "nav.\(screen.rawValue)") { open(screen) }
                            }
                        }
                        ItemGroup {
                            account
                        }
                    }
                }
                .padding(.horizontal, Theme.Space.lg)
                .padding(.top, Theme.Space.md)
            }
        }
    }

    private func row(_ symbol: String, _ label: String, hint: String? = nil, selected: Bool = false, id: String? = nil, action: @escaping () -> Void) -> some View {
        InteractiveItem(action: action) {
            HStack(spacing: Theme.Space.md) {
                Image(systemName: symbol).font(.app(size: 17)).frame(width: 24, scaledWith: .app(size: 17))
                    .foregroundStyle(selected ? Theme.cipher : Theme.inkDim)
                Text(label).font(.app(size: 15)).foregroundStyle(selected ? Theme.cipher : Color.primary)
                Spacer()
                Image(systemName: "chevron.right").font(.app(size: 14, weight: .medium)).foregroundStyle(Theme.inkFaint)
            }
            .padding(.vertical, Theme.Space.lg)
            .contentShape(Rectangle())
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityHint(hint ?? "")
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
        .accessibilityIdentifier(id ?? "")
    }

    private var account: some View {
        AccountMenu(model: model.vault) {
            HStack(spacing: Theme.Space.md) {
                Image(systemName: "person.crop.circle").font(.app(size: 22, weight: .light)).frame(width: 24, scaledWith: .app(size: 17))
                VStack(alignment: .leading, spacing: 1) {
                    Text(model.username).font(.app(size: 15)).foregroundStyle(Color.primary)
                    Text(model.serverName).font(Theme.Text.caption).foregroundStyle(Theme.inkDim)
                }
                Spacer()
                Image(systemName: "chevron.up.chevron.down").font(.app(size: 12, weight: .semibold)).foregroundStyle(Theme.inkFaint)
            }
            .padding(.vertical, Theme.Space.lg)
            .contentShape(Rectangle())
        }
        .accessibilityLabel("Switch user: \(model.username), \(model.serverName)")
    }

    /// Choosing a library replaces what every tab shows and lands on Library.
    private func openLibrary(_ library: LibraryInfo) async {
        if library.id != model.currentLibrary?.id {
            await model.selectLibrary(library)
            guard model.currentLibrary?.id == library.id else { return }
        }
        model.paths = [:]
        model.tab = .library
    }

    private func open(_ screen: AppScreen) {
        model.push(.screen(screen))
    }
}

/// Favorites on the phone, opened from More (`PhotosScreen(initialSection: favorites)`): the
/// starred photos in the shared grid, newest first.
struct FavoritesScreen: View {
    let model: PhotosModel
    @State private var photos: [PhotoInfo] = []
    @State private var version = 0

    var body: some View {
        PhotoListScreen(model: model, photos: photos, version: version, empty: "No favorites yet") {
            Header(title: "Favorites", group: AnyView(ZoomButtons(model: model, grid: .timeline))) { EmptyView() }
        }
        .task(id: model.version) {
            guard let app = model.app else { return }
            photos = await app.favoritePhotos()
            version += 1
        }
    }
}
#endif

#if os(iOS)
/// The phone app's state, made once when the process starts: the window shows it, and a
/// processing window the system gives the app in the background opens the remembered vault in it.
@MainActor
public final class PhotosPhone {
    let model = PhotosModel()

    public init() {
        Log.start()
        let vault = model.vault
        BackgroundWindows.register(current: { vault.accountCore }, open: { await vault.coreForBackground() })
    }
}

/// The phone app's whole window: sign-in, then the tabs.
public struct PhoneRoot: View {
    private let phone: PhotosPhone

    public init(_ phone: PhotosPhone) {
        Log.launch("root init") // LAUNCHDBG
        self.phone = phone
        BarTitle.apply()
        Log.launch("root init end") // LAUNCHDBG
    }

    public var body: some View {
        RootView(model: phone.model)
    }
}

#endif
