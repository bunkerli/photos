import BunkerliUI
import BunkerliKit
import SwiftUI

private func sortLabel(_ sort: String, ascending: Bool) -> String {
    switch sort {
    case "name": ascending ? "Name, A to Z" : "Name, Z to A"
    case "count": ascending ? "Fewest photos first" : "Most photos first"
    default: ascending ? "Oldest photo first" : "Newest photo first"
    }
}

/// The Albums header's sort button: every field in both directions, the current one checked.
struct AlbumSortMenu: View {
    let model: PhotosModel

    var body: some View {
        ActionMenuButton(symbol: "arrow.up.arrow.down", label: "Sort albums") {
            ["latestPhoto", "name", "count"].flatMap { sort in
                let first = sort == "name"
                return [first, !first].map { ascending in
                    SheetAction(key: "\(sort):\(ascending)", label: sortLabel(sort, ascending: ascending), symbol: ascending ? "arrow.up" : "arrow.down",
                                selected: model.albumSort.sort == sort && model.albumSort.ascending == ascending)
                }
            }
        } select: { key in
            let parts = key.split(separator: ":")
            Task { await model.setAlbumSort(String(parts[0]), ascending: parts[1] == "true") }
        }
    }
}

struct AlbumDisplayMenu: View {
    let model: PhotosModel

    var body: some View {
        ActionMenuButton(symbol: model.albumLayout == "list" ? "list.bullet" : "square.grid.2x2", label: "Display") {
            [SheetAction(key: "tiles", label: "Show as tiles", symbol: "square.grid.2x2", selected: model.albumLayout == "tiles"),
             SheetAction(key: "list", label: "Show as list", symbol: "list.bullet", selected: model.albumLayout == "list")]
        } select: { model.setAlbumLayout($0) }
    }
}

/// What a tile or row shows of an album: its name, its count and what was read of its photos.
struct AlbumEntry: Equatable, Identifiable {
    let name: String
    let count: Int?
    let preview: AlbumPreviewInfo?
    var id: String { name }
    var shownCount: Int? { preview.map { Int($0.count) } ?? count }
}

/// The albums sorted as asked: albums missing what is sorted on come last in either direction, and
/// ties fall back to the name (`sortAlbums`).
func sortedEntries(_ albums: [AlbumInfo], _ previews: [String: AlbumPreviewInfo], _ sort: AlbumSortInfo) -> [AlbumEntry] {
    let entries = albums.map { AlbumEntry(name: $0.name, count: $0.count.map(Int.init), preview: previews[$0.name]) }
    let lower = Dictionary(entries.map { ($0.name, $0.name.lowercased()) }, uniquingKeysWith: { a, _ in a })
    func byName(_ a: AlbumEntry, _ b: AlbumEntry) -> Bool { lower[a.name]! < lower[b.name]! }
    func value(_ e: AlbumEntry) -> Double? {
        sort.sort == "count" ? e.shownCount.map(Double.init) : e.preview?.newestWallMs.map(Double.init)
    }
    return entries.sorted { a, b in
        if sort.sort == "name" { return sort.ascending ? byName(a, b) : byName(b, a) }
        switch (value(a), value(b)) {
        case (nil, nil): return byName(a, b)
        case (nil, _): return false
        case (_, nil): return true
        case (let x?, let y?): return x == y ? byName(a, b) : (sort.ascending ? x < y : x > y)
        }
    }
}

/// The album list, or the album that is open.
struct AlbumsScreen: View {
    let model: PhotosModel
    @State private var selectedAlbums: Set<String> = []

    var body: some View {
        if let album = model.openAlbum {
            AlbumScreen(model: model, album: album)
        } else {
            let entries = model.albumEntries ?? []
            Screen {
                if selectedAlbums.isEmpty { albumsHeader } else { selectionHeader }
            } content: {
                content(entries)
            }
            .task(id: model.version) { await model.loadAlbumPreviews() }
            .escape(model) {
                if selectedAlbums.isEmpty { return false }
                selectedAlbums = []
                return true
            }
        }
    }

    @ViewBuilder
    private func content(_ entries: [AlbumEntry]) -> some View {
        if model.phase == .ready && model.albums.isEmpty {
            MessageState(symbol: "rectangle.stack", text: "No albums yet")
        } else if entries.isEmpty {
            Color.clear
        } else {
            AlbumGrid(model: model, entries: entries, list: model.albumLayout == "list", selected: selectedAlbums, tap: { model.push(.album($0)) }, toggle: toggle,
                      insert: { selectedAlbums.insert($0) }, remove: { selectedAlbums.remove($0) }, clear: { selectedAlbums = [] }, selectAll: { selectedAlbums = Set(model.albums.map(\.name)) })
                .edgeToEdge()
        }
    }

    private func toggle(_ name: String) {
        if selectedAlbums.contains(name) { selectedAlbums.remove(name) } else { selectedAlbums.insert(name) }
    }

    private var albumsHeader: some View {
        Header(title: "Albums", group: !model.albums.isEmpty && model.albumLayout == "tiles" ? AnyView(ZoomButtons(model: model, grid: .albums)) : nil) {
            #if os(macOS)
            if !model.albums.isEmpty {
                AlbumSortMenu(model: model)
                AlbumDisplayMenu(model: model)
            }
            MacIconButton(symbol: "plus", label: "New album") { Task { await newAlbum() } }
            #endif
        } menu: {
            #if os(iOS)
            phoneMenu
            #endif
        }
    }

    #if os(iOS)
    /// Phones fold the view options and adding into the header's ⋯ menu (`_phoneActions`).
    @ViewBuilder
    private var phoneMenu: some View {
        if !model.albums.isEmpty {
            Section("Sort") {
                ForEach(["latestPhoto", "name", "count"], id: \.self) { sort in
                    ForEach([sort == "name", sort != "name"], id: \.self) { ascending in
                        Button { Task { await model.setAlbumSort(sort, ascending: ascending) } } label: {
                            Label(sortLabel(sort, ascending: ascending), systemImage: model.albumSort.sort == sort && model.albumSort.ascending == ascending ? "checkmark" : (ascending ? "arrow.up" : "arrow.down"))
                        }
                    }
                }
            }
            Section("Display") {
                Button { model.setAlbumLayout("tiles") } label: { Label("Tiles", systemImage: model.albumLayout == "tiles" ? "checkmark" : "square.grid.2x2") }
                Button { model.setAlbumLayout("list") } label: { Label("List", systemImage: model.albumLayout == "list" ? "checkmark" : "list.bullet") }
            }
            Button { if let first = model.albumEntries?.first?.name ?? model.albums.first?.name { selectedAlbums = [first] } } label: { Label("Select albums", systemImage: "checkmark.circle") }
            Divider()
        }
        Button { Task { await newAlbum() } } label: { Label("New album", systemImage: "plus") }
    }
    #endif

    private func newAlbum() async {
        guard let name = await model.prompt(title: "New album", confirmLabel: "Create") else { return }
        if name.contains("/") { model.toast("An album name can't contain \"/\"."); return }
        guard let app = model.app else { return }
        _ = await model.runEdit("Couldn't make the album") { try await app.createAlbum(name: name) }
    }

    private var selectionHeader: some View {
        let n = selectedAlbums.count
        return Header(selection: HeaderSelection(count: n, noun: "album", allSelected: n >= model.albums.count, cancel: { selectedAlbums = [] },
                                                 toggleAll: { selectedAlbums = n >= model.albums.count ? [] : Set(model.albums.map(\.name)) })) {
            if n == 1 {
                MacIconButton(symbol: "pencil", label: "Rename") { Task { await rename(selectedAlbums.first!) } }
            }
            if BuildFlags.shareLinks {
                MacIconButton(symbol: "link", label: "Share link") {
                    let names = Array(selectedAlbums)
                    Task { await model.shareLink(.albums(names: names), defaultTitle: names.count == 1 ? names[0] : "\(names.count) albums"); selectedAlbums = [] }
                }
            }
            ForEach(model.moveTargets, id: \.id) { target in
                MacIconButton(symbol: target.name == "Archived" ? "archivebox" : target.isHidden ? "lock" : "photo", label: "Move to \(target.navLabel)") {
                    Task { await moveAlbums(Array(selectedAlbums), target) }
                }
            }
            MacIconButton(symbol: "trash", label: "Delete", tint: Theme.alert, role: .destructive) { Task { await deleteAlbums(Array(selectedAlbums)) } }
        }
    }

    private func rename(_ name: String) async {
        guard let new = await model.prompt(title: "Rename album", confirmLabel: "Rename", text: name), let app = model.app else { return }
        if await model.runEdit("Couldn't rename", { try await app.renameAlbum(name: name, newName: new) }) != nil { selectedAlbums = [] }
    }

    private func moveAlbums(_ names: [String], _ target: LibraryInfo) async {
        guard let app = model.app else { return }
        if await model.runEdit("Couldn't move", { try await app.moveAlbumsToLibrary(names: names, target: target.id) }) != nil {
            model.toast("Moved \(names.count == 1 ? "1 album" : "\(names.count) albums") to \(target.navLabel)")
            selectedAlbums = []
        }
    }

    private func deleteAlbums(_ names: [String]) async {
        let ok = await model.confirm(title: names.count == 1 ? "Delete \"\(names[0])\"?" : "Delete \(names.count) albums?", message: "The photos stay in your library; only the albums are removed.", confirmLabel: "Delete", destructive: true)
        guard ok, let app = model.app else { return }
        for name in names { _ = await model.runEdit("Couldn't delete") { try await app.deleteAlbum(name: name) } }
        selectedAlbums = []
    }
}

private func countLabel(_ n: Int?) -> String { n.map { "\($0) item\($0 == 1 ? "" : "s")" } ?? "" }

/// One album: its photos in the order it asks for, under a header with its name and count.
struct AlbumScreen: View {
    let model: PhotosModel
    let album: String
    @State private var photos: [PhotoInfo] = []
    @State private var order = AlbumOrderInfo(by: "taken", ascending: false)
    @State private var loaded = 0

    var body: some View {
        PhotoListScreen(model: model, photos: photos, version: loaded, album: album, empty: "This album is empty", largeTitle: largeTitle) { header }
            .task(id: model.version) { await load() }
    }

    private func load() async {
        guard let app = model.app else { return }
        let a = album
        do {
            photos = try await app.albumPhotos(album: a)
            loaded += 1
            if loaded == 1, let i = DevArgs.all.firstIndex(of: "--open-album"), DevArgs.all.count > i + 2, let n = Int(DevArgs.all[i + 2]), n < photos.count {
                model.openPhoto(index: n, key: photos[n].key, keys: photos.map(\.key))
            }
        } catch {
            Log.error("album \(a): \(PhotosModel.describe(error))")
        }
        order = app.albumPhotoOrder(album: album)
    }

    private var count: String { "\(photos.count) photo\(photos.count == 1 ? "" : "s")" }

    @ViewBuilder
    private var header: some View {
        #if os(iOS)
        if #available(iOS 26.0, *) {
            Header(title: album, back: { model.pop() }, largeTitle: largeTitle) { EmptyView() } menu: { phoneMenu }
        } else {
            classicHeader
        }
        #else
        classicHeader
        #endif
    }

    private var largeTitle: AnyView? {
        #if os(iOS)
        if #available(iOS 26.0, *) { return AnyView(summary) }
        #endif
        return nil
    }

    private var summary: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(album).font(.largeTitle.bold()).lineLimit(2)
            Text(count).font(.app(size: 13)).foregroundStyle(Theme.inkFaint)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var classicHeader: some View {
        Header(title: album, subtitle: count, back: { model.pop() }) {
            #if os(macOS)
            if photos.count >= 2 { sortMenu }
            MacIconButton(symbol: "trash", label: "Delete album", tint: Theme.alert, role: .destructive) { Task { await deleteAlbum() } }
            #endif
        } menu: {
            #if os(iOS)
            phoneMenu
            #endif
        }
    }

    private static let sortChoices: [(by: String, ascending: Bool, label: String)] = [
        ("taken", false, "Newest first"), ("taken", true, "Oldest first"), ("name", true, "Name, A to Z"), ("name", false, "Name, Z to A"),
    ]

    #if os(iOS)
    @ViewBuilder
    private var phoneMenu: some View {
        if photos.count >= 2 {
            Section("Sort") {
                ForEach(Self.sortChoices, id: \.label) { c in
                    Button { Task { await setOrder(c.by, c.ascending) } } label: {
                        Label(c.label, systemImage: order.by == c.by && order.ascending == c.ascending ? "checkmark" : (c.ascending ? "arrow.up" : "arrow.down"))
                    }
                }
            }
            Divider()
        }
        Button(role: .destructive) { Task { await deleteAlbum() } } label: { Label("Delete album", systemImage: "trash") }
    }
    #else
    private var sortMenu: some View {
        ActionMenuButton(symbol: "arrow.up.arrow.down", label: "Sort photos") {
            Self.sortChoices.map { c in
                SheetAction(key: "\(c.by):\(c.ascending)", label: c.label, symbol: c.ascending ? "arrow.up" : "arrow.down", selected: order.by == c.by && order.ascending == c.ascending)
            }
        } select: { key in
            let parts = key.split(separator: ":")
            Task { await setOrder(String(parts[0]), parts[1] == "true") }
        }
    }
    #endif

    private func setOrder(_ by: String, _ ascending: Bool) async {
        guard let app = model.app else { return }
        order = AlbumOrderInfo(by: by, ascending: ascending)
        let a = album
        _ = await model.runEdit("Couldn't sort") { try await app.setAlbumPhotoOrder(album: a, by: by, ascending: ascending) }
        await load()
    }

    private func deleteAlbum() async {
        let ok = await model.confirm(title: "Delete \"\(album)\"?", message: "The photos stay in your library; only the album is removed.", confirmLabel: "Delete", destructive: true)
        guard ok, let app = model.app else { return }
        let a = album
        _ = await model.runEdit("Couldn't delete") { try await app.deleteAlbum(name: a) }
        model.pop()
    }
}

extension View {
    /// Registers what Esc does on this screen while it is on screen (see `EscapeKey`).
    func escape(_ model: PhotosModel, _ run: @escaping () -> Bool) -> some View {
        modifier(EscapeRegistration(model: model, run: run))
    }
}

private struct EscapeRegistration: ViewModifier {
    let model: PhotosModel
    let run: () -> Bool
    @State private var handler: EscapeHandler?

    func body(content: Content) -> some View {
        content
            .onAppear {
                let h = EscapeHandler(run)
                handler = h
                model.escapeHandlers.append(h)
            }
            .onDisappear {
                if let handler { model.escapeHandlers.removeAll { $0 === handler } }
            }
    }
}
