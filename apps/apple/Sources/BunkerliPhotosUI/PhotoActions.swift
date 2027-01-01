import BunkerliKit
import BunkerliUI
import SwiftUI

/// What can be done with some photos: the selection header draws these, and a right click in the
/// Mac's grid opens the same ones as a menu.
@MainActor
struct PhotoActions {
    let model: PhotosModel
    let keys: Set<String>
    /// The album the photos are shown in: they are removed from it instead of deleted.
    var album: String? = nil
    /// The screen's own actions; `onExtra` runs one and says whether it is done with the photos.
    var extras: (([String]) -> [SheetAction])? = nil
    var onExtra: ((String, [String]) async -> Bool)? = nil
    /// Called when an action is done with the photos, to let go of the selection they were in.
    var done: () -> Void = {}

    /// The actions after the main ones, in their order: Share link first, then Stack, Move,
    /// Rotate and the screen's own.
    func overflow(_ facts: SelectionFacts?) -> [SheetAction] {
        if model.session.isMirror { return [] }
        var out: [SheetAction] = []
        let known = facts.map { $0.count > 0 } ?? false
        if BuildFlags.shareLinks, known, facts?.pending == 0 {
            out.append(SheetAction(key: "link", label: "Share link", symbol: "link"))
        }
        if keys.count > 1 {
            out.append(SheetAction(key: "stack", label: "Stack", symbol: "square.on.square"))
        }
        for target in model.moveTargets {
            out.append(SheetAction(key: "move:\(target.id)", label: "Move to \(target.navLabel)", symbol: target.name == "Archived" ? "archivebox" : target.isHidden ? "lock" : "photo"))
        }
        if known, facts?.anyVideo == false {
            out.append(SheetAction(key: "rotate", label: "Rotate", symbol: "rotate.right"))
            #if os(macOS)
            out.append(SheetAction(key: "preview", label: "Open in Preview", symbol: "arrow.up.forward.app"))
            #endif
        }
        if BuildFlags.faceRecognition {
            out.append(SheetAction(key: "person", label: "Attribute to person…", symbol: "person.crop.circle.badge.plus"))
        }
        if let extras, onExtra != nil {
            out += extras(Array(keys)).map { SheetAction(key: "extra:\($0.key)", label: $0.label, symbol: $0.symbol, destructive: $0.destructive) }
        }
        return out
    }

    var share: SheetAction { SheetAction(key: "share", label: "Share", symbol: "square.and.arrow.up") }

    func favorite(_ facts: SelectionFacts?) -> SheetAction {
        facts?.allFavorite == true
            ? SheetAction(key: "unfavorite", label: "Unfavorite", symbol: "star.fill")
            : SheetAction(key: "favorite", label: "Favorite", symbol: "star")
    }

    var delete: SheetAction {
        album == nil
            ? SheetAction(key: "delete", label: "Delete", symbol: "trash", destructive: true, separatorBefore: true)
            : SheetAction(key: "delete", label: "Remove from album", symbol: "xmark", destructive: true, separatorBefore: true)
    }

    #if os(macOS)
    /// Everything, for the menu of a right click.
    func menu(_ facts: SelectionFacts?) -> [SheetAction] {
        if model.session.isMirror { return [share] }
        var add = SheetAction(key: "add", label: "Add to album", symbol: "rectangle.stack.badge.plus")
        add.children = model.addToAlbumActions.map { SheetAction(key: "add:\($0.key)", label: $0.label, symbol: $0.symbol) }
        return [share, favorite(facts), add] + overflow(facts) + [delete]
    }
    #endif

    func run(_ key: String, facts: SelectionFacts?) async {
        let photos = Array(keys)
        switch key {
        case "share":
            await model.share(photos)
        case "favorite", "unfavorite":
            await model.setFavorite(photos, key == "favorite")
            done()
        case "delete":
            if await model.deletePhotos(photos, fromAlbum: album) { done() }
        case "link":
            var title = "\(photos.count) photos"
            if facts?.count == 1, let app = model.app, let key = photos.first {
                title = ((try? await app.details(key: key))?.name) ?? facts?.firstName ?? "1 photo"
            }
            await model.shareLink(.photos(keys: photos), defaultTitle: title)
            done()
        case "stack":
            if await model.stack(photos) { done() }
        case "rotate":
            await model.rotate(photos)
        #if os(macOS)
        case "preview":
            await model.openInPreview(photos)
        #endif
        case "person":
            if await model.people.attribute(photos) { done() }
        default:
            if key.hasPrefix("move:"), let target = model.moveTargets.first(where: { "move:\($0.id)" == key }) {
                if await model.move(photos, to: target) > 0 { done() }
            } else if key.hasPrefix("add:") {
                if await model.addToAlbum(photos, choice: String(key.dropFirst("add:".count))) { done() }
            } else if key.hasPrefix("extra:"), let onExtra {
                if await onExtra(String(key.dropFirst("extra:".count)), photos) { done() }
            }
        }
    }
}
