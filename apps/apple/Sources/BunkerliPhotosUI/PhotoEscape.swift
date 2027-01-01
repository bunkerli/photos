import BunkerliUI

extension PhotosModel: EscapeResponder {
    var dialogOpen: Bool { dialog != nil }

    func escape() -> Bool {
        if dialog != nil { dismissDialog(); return true }
        if showDetails { showDetails = false; return true }
        if viewing != nil { viewing = nil; return true }
        if selecting { clearSelection(); return true }
        for handler in escapeHandlers.reversed() where handler.run() { return true }
        if openSettingsPage != nil { openSettingsPage = nil; return true }
        if openImport != nil { openImport = nil; return true }
        if openCompare != nil { openCompare = nil; return true }
        if openMirrorForm != nil { openMirrorForm = nil; return true }
        if openAlbum != nil { openAlbum = nil; return true }
        if openTrip != nil { openTrip = nil; return true }
        if openPerson != nil { openPerson = nil; return true }
        return false
    }
}

