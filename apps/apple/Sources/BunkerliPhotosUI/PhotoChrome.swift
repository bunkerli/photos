import BunkerliKit
import BunkerliUI
import SwiftUI

func librarySymbol(_ l: LibraryInfo) -> String {
    if l.name == "Archived" { return "archivebox" }
    if l.isHidden { return "lock" }
    return "photo"
}

/// What the sidebar's list selects.
enum SidebarItem: Hashable {
    case library(String)
    case section(PhotoSection)
    case screen(AppScreen)
}

/// The sidebar of the desktop layout (the Mac, an iPad held sideways): the libraries, with what is under the one on screen, then the
/// rest, and who is signed in at the bottom. A native sidebar list, so the system gives it its
/// material and selection.
struct Sidebar: View {
    let model: PhotosModel

    private var selection: Binding<SidebarItem?> {
        Binding(get: { model.sidebarItem }, set: { if let item = $0 { model.choose(item) } })
    }

    var body: some View {
        List(selection: selection) {
            Section {
                let library = model.currentLibrary ?? model.libraries.first
                HStack {
                    Label(library?.navLabel ?? PhotoSection.library.label, systemImage: library.map(librarySymbol) ?? PhotoSection.library.symbol)
                    Spacer()
                    catchUpRing(.library)
                    if let library, model.libraries.count > 1 { librarySwitcher(current: library) }
                }
                .tag(library.map { SidebarItem.library($0.id) } ?? .section(.library))
                .help(library?.isMain == false ? "" : PhotoSection.library.hint)
                ForEach(model.session.isMirror ? PhotoSection.nested.filter(\.inMirror) : PhotoSection.nested) { section in
                        HStack {
                            Label(section.label, systemImage: section.symbol)
                            Spacer()
                            catchUpRing(section.catchUpScreen)
                        }
                        .padding(.leading, 14)
                        .tag(SidebarItem.section(section))
                        .help(section.hint)
                }
            }
            Section {
                ForEach(model.session.isMirror ? [] : AppScreen.shown) { screen in
                    HStack {
                        Label(screen.title, systemImage: screen.symbol)
                        Spacer()
                        if (screen == .sync && model.syncActive && model.busy == nil) || (screen == .imports && model.busy != nil) { ActivityRing() }
                        if screen == .history { catchUpRing(.history) }
                    }
                    .tag(SidebarItem.screen(screen))
                    .help(screen.hint)
                    .accessibilityIdentifier("nav.\(screen.rawValue)")
                }
            }
        }
        .listStyle(.sidebar)
        .safeAreaInset(edge: .bottom, spacing: 0) { if !model.session.isMirror { userRow } }
        .frame(minWidth: 220, idealWidth: 240, maxWidth: 360)
        .navigationSplitViewColumnWidth(min: 220, ideal: 240, max: 360)
    }

    @ViewBuilder
    private func catchUpRing(_ screen: CatchUpScreen) -> some View {
        if case .catchingUp(let fraction) = model.catchUp(screen) { CatchUpRing(fraction: fraction) }
    }

    private func librarySwitcher(current: LibraryInfo) -> some View {
        Menu {
            ForEach(model.libraries, id: \.id) { library in
                Button {
                    Task { await model.selectLibrary(library); model.select(.library) }
                } label: {
                    Label(library.navLabel, systemImage: library.id == current.id ? "checkmark" : librarySymbol(library))
                }
            }
        } label: {
            Image(systemName: "chevron.up.chevron.down")
                .font(.app(size: 10, weight: .semibold))
                .foregroundStyle(.secondary)
                .frame(width: 18, height: 18)
                .contentShape(Rectangle())
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .fixedSize()
        .help("Switch library")
        .accessibilityLabel("Switch library")
        .accessibilityIdentifier("nav.librarySwitcher")
    }

    private var userRow: some View {
        SidebarUserRow(model: model.session, vault: model.vault)
    }
}


/// The header while anything is selected: Cancel, "N photos selected", Select all or none, and the
/// selection's actions as icon buttons (no bottom bar). On the Mac the main actions stay buttons
/// and the rest go into a ⋯ menu, so the bar fits a narrow window; the phone's header puts them
/// all in its one menu.
struct SelectionHeader: View {
    let model: PhotosModel
    var album: String? = nil
    /// The selection shown: the timeline's unless a screen keeps its own (an album's).
    var keys: Set<String>? = nil
    var total: Int? = nil
    var clear: (() -> Void)? = nil
    var selectAll: (() -> Void)? = nil
    var extras: (([String]) -> [SheetAction])? = nil
    var onExtra: ((String, [String]) async -> Bool)? = nil
    /// The screen's large title (iOS 26), kept while selecting: the bar does not unfold it again
    /// by itself once it has been folded.
    var largeTitle: AnyView? = nil
    /// What the actions need to know about the selected photos, read off the main thread. A
    /// newer selection keeps showing the last facts until its own are read.
    @State private var facts: SelectionFactsState = .loading

    private var actions: PhotoActions {
        PhotoActions(model: model, keys: keys ?? model.selected, album: album, extras: extras, onExtra: onExtra, done: clear ?? { model.clearSelection() })
    }

    var body: some View {
        let actions = actions
        let n = actions.keys.count
        let all = total ?? model.count
        let more = actions.overflow(facts.value)
        Header(largeTitle: largeTitle, selection: HeaderSelection(count: n, allSelected: n >= all, cancel: actions.done,
                                          toggleAll: { if n >= all { actions.done() } else if let selectAll { selectAll() } else { model.selectAll() } }),
               showsMenu: !more.isEmpty) {
            button(actions.share, of: actions)
            if !model.session.isMirror {
                editActions(actions, more: more)
            }
        } menu: {
            #if os(macOS)
            ForEach(more) { button($0, of: actions) }
            #endif
        }
        .task(id: FactsKey(selected: actions.keys, version: model.version)) {
            guard let app = model.app else { return }
            let read = await app.selectionFacts(keys: Array(actions.keys))
            guard !Task.isCancelled else { return }
            facts = .loaded(read)
        }
    }

    private struct FactsKey: Equatable {
        let selected: Set<String>
        let version: Int
    }

    @ViewBuilder
    private func editActions(_ actions: PhotoActions, more: [SheetAction]) -> some View {
        #if os(iOS)
        ForEach(more.filter { $0.key == "link" }) { button($0, of: actions) }
        #endif
        button(actions.favorite(facts.value), of: actions)
        ActionMenuButton(symbol: "rectangle.stack.badge.plus", label: "Add to album", actions: { model.addToAlbumActions }) { choice in
            Task { await actions.run("add:\(choice)", facts: facts.value) }
        }
        #if os(iOS)
        ForEach(more.filter { $0.key != "link" }) { button($0, of: actions) }
        #endif
        button(actions.delete, of: actions)
    }

    private func button(_ action: SheetAction, of actions: PhotoActions) -> some View {
        MacIconButton(symbol: action.symbol, label: action.label, tint: action.color, role: action.destructive ? .destructive : nil) {
            Task { await actions.run(action.key, facts: facts.value) }
        }
    }
}

enum SelectionFactsState: Equatable {
    case loading
    case loaded(SelectionFacts)

    var value: SelectionFacts? {
        if case .loaded(let facts) = self { facts } else { nil }
    }
}
