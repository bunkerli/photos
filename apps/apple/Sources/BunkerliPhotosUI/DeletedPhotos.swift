import BunkerliUI
import BunkerliKit
import SwiftUI

/// The Deleted section: the current library's deleted photos, newest deletion first, read from the
/// deletions index. Selected photos are restored (with their thumbnails, sidecars and records) or
/// deleted for good, each as one change.
struct DeletedPhotosScreen: View {
    enum Load: Equatable { case loading, loaded, failed(String) }

    let model: PhotosModel
    @State private var handle: DeletedPhotosHandle?
    @State private var photos: [PhotoInfo] = []
    @State private var version = 0
    @State private var load: Load = .loading
    @State private var canPurge = false
    @State private var selected: Set<String> = []
    @State private var busy = false

    private var library: String { model.currentLibrary?.id ?? "" }

    var body: some View {
        Screen {
            if selected.isEmpty {
                Header(title: PhotoSection.deleted.label, subtitle: subtitle, back: back) { EmptyView() }
            } else {
                selectionHeader
            }
        } content: {
            GridView(model: model, list: GridList(
                photos: photos, version: version, selection: $selected,
                open: { i in if i < photos.count { selected.formSymmetricDifference([photos[i].key]) } }))
                .edgeToEdge()
            emptyState
        }
        .task(id: library) { await open() }
        .task(id: library) { await catchUp() }
        .refreshes(.deletedFiles, on: model.session.core) { await open() }
        .escape(model) {
            if selected.isEmpty { return false }
            selected = []
            return true
        }
    }

    private var back: (() -> Void)? {
        #if os(iOS)
        { model.pop() }
        #else
        nil
        #endif
    }

    private var subtitle: String? {
        guard load == .loaded, !photos.isEmpty else { return nil }
        return "\(photos.count) photo\(photos.count == 1 ? "" : "s")"
    }

    @ViewBuilder
    private var emptyState: some View {
        switch load {
        case .loading: EmptyView()
        case .failed(let error): MessageState(text: error)
        case .loaded: if photos.isEmpty { MessageState(symbol: "trash", text: "No deleted photos") }
        }
    }

    private var selectionHeader: some View {
        let keys = photos.map(\.key).filter(selected.contains)
        let n = keys.count
        return Header(selection: HeaderSelection(count: n, allSelected: n >= photos.count,
                                                 cancel: { selected = [] },
                                                 toggleAll: { selected = n >= photos.count ? [] : Set(photos.map(\.key)) })) {
            MacIconButton(symbol: "arrow.uturn.backward", label: "Restore", disabledReason: busy ? "Working…" : nil) { Task { await restore(keys) } }
            if canPurge {
                MacIconButton(symbol: "trash", label: "Delete permanently", tint: Theme.alert, disabledReason: busy ? "Working…" : nil, role: .destructive) { Task { await purge(keys) } }
            }
        }
    }

    /// Opens the list for the library on show and reads it to the end, a page at a time, the grid
    /// filling in as it goes.
    private func open() async {
        guard let app = model.app else { return }
        do {
            let handle = try await app.openDeletedPhotos()
            guard !Task.isCancelled else { return }
            self.handle = handle
            await read(handle)
            load = .loaded
            canPurge = await Task.detached(priority: .utility) { handle.canPurge() }.value
            while !Task.isCancelled, !handle.exhausted() {
                try await handle.loadMore()
                guard !Task.isCancelled, self.handle === handle else { return }
                await read(handle)
            }
        } catch {
            if !Task.isCancelled { load = .failed(describe(error)) }
        }
    }

    /// Brings the deletions index up to date while the screen is open, then reads the list again.
    private func catchUp() async {
        guard let app = model.app else { return }
        let moved = await app.deletedPhotosCatchUp()
        if moved, !Task.isCancelled { await open() }
    }

    private func read(_ handle: DeletedPhotosHandle) async {
        let read = await Task.detached(priority: .userInitiated) { handle.photos() }.value
        if read != photos { photos = read }
        version += 1
        selected.formIntersection(photos.map(\.key))
    }

    private func describe(_ error: Error) -> String {
        let text = SessionModel.describe(error)
        return text.lowercased().contains("network") ? "You're offline. Deleted photos are read from the vault's index on the server." : "Couldn't read deleted photos: \(text)"
    }

    private func restore(_ keys: [String]) async {
        guard let handle, !keys.isEmpty, !busy else { return }
        busy = true
        defer { busy = false }
        do {
            let n = try await handle.restore(keys: keys)
            selected = []
            await read(handle)
            model.toast(n == 1 ? "Restored 1 photo" : "Restored \(n) photos")
        } catch {
            model.toast("Couldn't restore: \(SessionModel.describe(error))")
        }
    }

    private func purge(_ keys: [String]) async {
        guard let handle, !keys.isEmpty, !busy else { return }
        let ok = await model.confirm(title: keys.count == 1 ? "Delete 1 photo permanently?" : "Delete \(keys.count) photos permanently?",
                                     message: "Every version is removed from the server. This can't be undone.",
                                     confirmLabel: "Delete permanently", destructive: true)
        guard ok else { return }
        busy = true
        defer { busy = false }
        do {
            try await handle.purge(keys: keys)
            selected = []
            await read(handle)
        } catch {
            model.toast("Couldn't delete: \(SessionModel.describe(error))")
        }
    }
}
