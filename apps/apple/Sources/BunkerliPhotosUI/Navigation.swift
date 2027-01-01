import BunkerliUI
import BunkerliKit
import SwiftUI

/// A screen opened from another (`Navigator.push` in the Flutter apps): an album, a trip or a
/// person, or, on the phone, a section or page reached from More.
enum Route: Hashable {
    case album(String)
    case trip(TripInfo)
    case person(String)
    case section(PhotoSection)
    case screen(AppScreen)
    /// Back up this device, from Settings on the phone.
    case deviceBackup
    /// Add a mirror, or change one, from Sync.
    case mirrorForm(MirrorFormTarget)
    /// Look closely at the photos of a duplicates group (their keys).
    case compare([String])
    /// The phone's review of one duplicates group (its key): a pager over its photos.
    case duplicateReview(String)
    /// One import: its form, progress or result (by the owner that names it).
    case importScreen(String)
    /// The third-party notices, from Settings.
    case acknowledgements
    /// The licence agreement, from Settings.
    case eula
}

/// The phone's tabs (`IosPhotosShell`): the library's Library, Albums, Map and People, and
/// everything else under More. Flutter's bar has Trips as a tab too; the system's tab bar holds
/// five, so Trips heads the More list instead.
/// A page that opens over Settings on macOS.
enum SettingsPage { case acknowledgements, eula }

enum PhoneTab: String, CaseIterable, Hashable {
    case library, albums, map, people, more

    var section: PhotoSection? {
        switch self {
        case .library: .library
        case .albums: .albums
        case .map: .map
        case .people: .people
        case .more: nil
        }
    }

    /// The tabs this build shows: no People without face recognition.
    static let shown = allCases.filter { $0 != .people || BuildFlags.faceRecognition }

    var label: String { section?.label ?? "More" }
    var symbol: String { section?.symbol ?? "ellipsis" }
}

extension PhotosModel {
    /// Opens `route` over the screen on show: on the Mac in place of the section's own screen, on
    /// the phone onto the tab's own stack.
    func push(_ route: Route) {
        #if os(macOS)
        switch route {
        case .album(let name): openAlbum = name
        case .trip(let trip): openTrip = trip
        case .person(let id): openPerson = id
        case .section(let section): select(section)
        case .screen(let screen): open(screen)
        case .deviceBackup: break
        case .mirrorForm(let target): openMirrorForm = target
        case .compare(let keys): openCompare = keys
        case .duplicateReview: break
        case .importScreen(let owner): openImport = owner
        case .acknowledgements: openSettingsPage = .acknowledgements
        case .eula: openSettingsPage = .eula
        }
        #else
        paths[tab, default: []].append(route)
        #endif
    }

    /// Goes back from the screen on top.
    func pop() {
        #if os(macOS)
        if openSettingsPage != nil { openSettingsPage = nil } else if openImport != nil { openImport = nil } else if openCompare != nil { openCompare = nil } else if openMirrorForm != nil { openMirrorForm = nil } else if openPerson != nil { openPerson = nil } else if openTrip != nil { openTrip = nil } else if openAlbum != nil { openAlbum = nil }
        #else
        if paths[tab]?.isEmpty == false { paths[tab]?.removeLast() }
        #endif
    }
}

extension PhotosModel {
    /// The sidebar row on show. On iOS the sidebar is another view of the tabs: a tab's row, or
    /// for More the screen at the bottom of its stack.
    var sidebarItem: SidebarItem? {
        #if os(macOS)
        if let screen { return .screen(screen) }
        if section == .library, openAlbum == nil, let id = currentLibrary?.id { return .library(id) }
        return .section(section)
        #else
        switch tab {
        case .library: return currentLibrary.map { .library($0.id) }
        case .more:
            switch paths[.more]?.first {
            case .section(let section)?: return .section(section)
            case .screen(let screen)?: return .screen(screen)
            default: return nil
            }
        default: return tab.section.map { .section($0) }
        }
        #endif
    }

    func choose(_ item: SidebarItem) {
        switch item {
        case .library(let id):
            if let lib = libraries.first(where: { $0.id == id }) { Task { await selectLibrary(lib); choose(.section(.library)) } }
        case .section(let section):
            #if os(macOS)
            select(section)
            #else
            show(PhoneTab.shown.first { $0.section == section } ?? .more, section.moreRoute)
            #endif
        case .screen(let screen):
            #if os(macOS)
            open(screen)
            #else
            show(.more, .screen(screen))
            #endif
        }
    }

    #if os(iOS)
    /// A sidebar row: its tab, emptied to `root` (More's screens sit at the bottom of its stack).
    private func show(_ tab: PhoneTab, _ root: Route?) {
        paths[tab] = tab == .more ? root.map { [$0] } ?? [] : []
        self.tab = tab
        selected = []
    }

    /// Entering the sidebar from the tabs: More's own list has no row, so its first screen stands
    /// in, or Library when nothing was opened from it.
    func enterSidebar() {
        if tab == .more, paths[.more]?.isEmpty ?? true { tab = .library }
    }
    #endif
}

extension PhotosModel {
    /// `--goto <step,step…>`: opens a screen at launch for the screenshot tests
    /// (`tests/ui/snapshots.sh`): `section:<PhotoSection>`, `screen:<AppScreen>`,
    /// `import:<owner>`, `mirror:add`, `tab:more` (the phone's More list).
    func devGoto(_ steps: String) {
        for step in steps.split(separator: ",") {
            let parts = step.split(separator: ":", maxSplits: 1).map(String.init)
            let value = parts.count > 1 ? parts[1] : ""
            switch parts[0] {
            case "section": if let s = PhotoSection(rawValue: value) { choose(.section(s)) }
            case "screen": if let s = AppScreen(rawValue: value) { choose(.screen(s)) }
            case "import": push(.importScreen(value))
            case "mirror": push(.mirrorForm(.add))
            case "tab":
                #if os(iOS)
                if let t = PhoneTab(rawValue: value) { tab = t; paths[t] = [] }
                #endif
            default: Log.info("--goto: unknown step \(step)")
            }
        }
    }
}

private extension PhotoSection {
    var moreRoute: Route? { PhoneTab.shown.contains { $0.section == self } ? nil : .section(self) }
}
