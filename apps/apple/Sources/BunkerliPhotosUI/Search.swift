import BunkerliUI
import BunkerliKit
import SwiftUI

/// Photo search as the screens see it (`SemanticSearchService` and the current library's
/// `SemanticSearchController`): its switches and whether the index is still being built, read
/// again off the main thread whenever the core says they changed.
@MainActor
@Observable
final class SearchModel {
    @ObservationIgnored private weak var model: PhotosModel?
    private(set) var info: PhotoSearchInfo?
    @ObservationIgnored private var reading = false
    @ObservationIgnored private var again = false

    init(model: PhotosModel) {
        self.model = model
    }

    var enabled: Bool { BuildFlags.semanticSearch && info?.enabled == true }

    /// Follows search for the library on show; called again when another library is opened.
    func watch(_ app: PhotosApp) {
        app.watchPhotoSearch(listener: LibraryWatcher { [weak self] in Task { @MainActor in self?.reload() } })
        reload()
    }

    func stop() {
        model?.app?.unwatchPhotoSearch()
        info = nil
    }

    func reload() {
        guard let app = model?.app else { return }
        if reading { again = true; return }
        reading = true
        Task {
            let read = await app.photoSearch()
            if info != read { info = read }
            reading = false
            if again {
                again = false
                reload()
            }
        }
    }

    func setEnabled(_ on: Bool) {
        guard let app = model?.app else { return }
        Task {
            do { try await app.setPhotoSearch(enabled: on) } catch { model?.toast("Couldn't save this setting: \(PhotosModel.describe(error))") }
            reload()
        }
    }
}

/// The header's search button (`PhotoSearchButton`), only while search is on; ⌘F on the Mac. The
/// phone has no button: its screens carry the system's search, which expands over the whole
/// navigation bar (`photoSearch`).
struct SearchButton: View {
    let model: PhotosModel

    var body: some View {
        #if os(macOS)
        if model.search.enabled {
            MacIconButton(symbol: "magnifyingglass", label: "Search photos (⌘F)") { model.openSearch() }
                .keyboardShortcut("f", modifiers: .command)
        }
        #endif
    }
}

#if os(macOS)
extension PhotosModel {
    func openSearch() {
        viewing = nil
        selected = []
        searching = true
    }
}
#endif

/// Photo search in Settings (`PhotoSearchSettingsGroup`).
struct PhotoSearchSettingsGroup: View {
    let model: PhotosModel

    var body: some View {
        let search = model.search
        ItemGroup("Photo search") {
            SettingsSwitchRow(title: "Photo search", value: Binding(get: { search.enabled }, set: { search.setEnabled($0) }))
        }
    }
}

/// The matches of `query` in the library on show, as the shared grid with the usual selection
/// (`SearchScreen`'s body). The search runs shortly after typing stops, and a newer query
/// cancels the one running. While most of the index is still being made it says so.
struct SearchResults<Bar: View>: View {
    let model: PhotosModel
    let query: String
    @ViewBuilder var header: () -> Bar
    @State private var photos: [PhotoInfo] = []
    @State private var version = 0
    @State private var error: String?

    var body: some View {
        let info = model.search.info
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        let rebuilding = info?.rebuilding ?? false
        let rebuildLabel = info?.scanTotal.map { "Rebuilding search index · \(info?.scanDone ?? 0) of \($0)" } ?? "Rebuilding search index…"
        let empty = error ?? (rebuilding ? rebuildLabel : trimmed.isEmpty ? "" : "No results")
        PhotoListScreen(model: model, photos: photos, version: empty.isEmpty ? 0 : max(version, 1), empty: empty, header: header)
            .task(id: "\(query)|\(info?.enabled ?? false)|\(info?.scanTotal == nil)") { await search() }
            .refreshes(.search, on: model.session.core)
    }

    private func search() async {
        guard let app = model.app, model.search.enabled else {
            photos = []
            return
        }
        try? await Task.sleep(for: .milliseconds(150))
        guard !Task.isCancelled else { return }
        let text = query
        do {
            let found = try await app.searchPhotos(query: text)
            guard !Task.isCancelled else { return }
            photos = found
            error = nil
            version += 1
        } catch {
            guard !Task.isCancelled else { return }
            Log.warn("search: \(PhotosModel.describe(error))")
            self.error = "Could not search photos"
        }
    }
}

#if os(macOS)
/// Search photos (`SearchScreen`) on the Mac: the system's search field in the toolbar, focused
/// when the screen opens, the matches below. Esc clears the field, and once it is empty closes
/// the screen, as back does.
struct SearchScreen: View {
    let model: PhotosModel
    @State private var query = ""
    @State private var presented = false

    var body: some View {
        SearchResults(model: model, query: query) {
            Header(title: "Search photos", back: close) { EmptyView() }
        }
        .searchable(text: $query, isPresented: $presented, placement: .toolbar, prompt: "Search photos")
        .onAppear { presented = true }
        .escape(model) {
            close()
            return true
        }
    }

    private func close() { model.searching = false }
}
#else
extension View {
    /// Search on a phone screen (`PhotoSearchButton` + `SearchScreen`): the system's search
    /// button in the navigation bar, which expands over the whole bar into a field and empties the
    /// screen to the matches; closing it brings the screen back. Only while search is on.
    func photoSearch(_ model: PhotosModel) -> some View {
        modifier(PhotoSearching(model: model))
    }
}

private struct PhotoSearching: ViewModifier {
    let model: PhotosModel
    @State private var query = ""
    @State private var active = false
    @Environment(\.headerShown) private var shown

    /// One branch whether search is on or not: the screen (and its grid) keeps its identity when
    /// search settings arrive, instead of being built again.
    func body(content: Content) -> some View {
        let enabled = model.search.enabled
        content
            .environment(\.headerShown, shown && !(enabled && active))
            .overlay {
                if enabled && active { SearchResults(model: model, query: query) { EmptyView() }.background(Color(platform: Theme.backgroundNS)) }
            }
            .environment(\.searchField, enabled ? SearchFieldBinding(query: $query, active: $active, prompt: "Search photos") : nil)
            .onChange(of: active) { if !active { query = "" } }
    }
}

/// On iOS 26 the search is a button that grows into a field across the navigation bar.
private struct MinimizedSearch: ViewModifier {
    func body(content: Content) -> some View {
        if #available(iOS 26.0, *) {
            content.searchToolbarBehavior(.minimize)
        } else {
            content
        }
    }
}
#endif
