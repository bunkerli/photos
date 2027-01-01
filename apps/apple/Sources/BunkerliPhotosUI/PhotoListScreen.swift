import BunkerliUI
import BunkerliKit
import SwiftUI

/// A screen of photos other than the timeline (an album's, a trip's): the shared grid with the
/// screen's own selection, its header while nothing is selected and the selection header while
/// something is, and a message when there are none (`PhotoGrid` + `PhotoSelectionActions`).
struct PhotoListScreen<Bar: View>: View {
    let model: PhotosModel
    let photos: [PhotoInfo]
    /// Bumped each time `photos` is read; 0 until the first read, so nothing is called empty early.
    let version: Int
    /// The album the photos are in: the selection removes from it instead of deleting.
    var album: String? = nil
    let empty: String
    /// The screen's own selection actions, before Delete; `onExtra` runs one and says whether to
    /// clear the selection (`PhotoSelectionActions.extraActions`).
    var extras: (([String]) -> [SheetAction])? = nil
    var onExtra: ((String, [String]) async -> Bool)? = nil
    /// The large title `header` shows (iOS 26), which the selection header keeps.
    var largeTitle: AnyView? = nil
    @ViewBuilder var header: () -> Bar
    @State private var selected: Set<String> = []

    var body: some View {
        Screen {
            if selected.isEmpty {
                header()
            } else {
                SelectionHeader(model: model, album: album, keys: selected, total: photos.count, clear: { selected = [] }, selectAll: selectAll, extras: extras, onExtra: onExtra, largeTitle: largeTitle)
            }
        } content: {
            GridView(model: model, list: GridList(
                photos: photos, version: version, selection: $selected, open: open,
                actions: { keys in PhotoActions(model: model, keys: keys, album: album, extras: extras, onExtra: onExtra, done: { selected = [] }) }))
                .edgeToEdge()
            if photos.isEmpty && version > 0 { MessageState(symbol: "photo.on.rectangle", text: empty) }
        }
        .escape(model) {
            if selected.isEmpty { return false }
            selected = []
            return true
        }
    }

    private func selectAll() { selected = Set(photos.map(\.key)) }

    private func open(_ index: Int) {
        guard index < photos.count else { return }
        model.openPhoto(index: index, key: photos[index].key, keys: photos.map(\.key), album: album)
    }
}
