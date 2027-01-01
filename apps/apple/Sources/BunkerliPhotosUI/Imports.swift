import BunkerliUI
import BunkerliKit
import SwiftUI

/// The screen of the import that `owner` names.
struct ImportRoute: View {
    let model: PhotosModel
    let owner: String

    /// The imports this platform has a form for: Takeout and Apple Photos read files and libraries
    /// only the Mac can pick.
    #if os(macOS)
    static let forms: Set<String> = ["immich", "takeout", "applephotos"]
    #else
    static let forms: Set<String> = ["immich"]
    #endif

    var body: some View {
        switch owner {
        case "dropped": ImportScreen(model: model.session, owner: owner, idleTitle: "Dropped files") { EmptyView() }
        case "immich": ImmichImportScreen(model: model)
        #if os(macOS)
        case "takeout": TakeoutImportScreen(model: model)
        case "applephotos": ApplePhotosImportScreen(model: model)
        #endif
        default: ImportScreen(model: model.session, owner: owner, idleTitle: owner) { EmptyView() }
        }
    }
}
