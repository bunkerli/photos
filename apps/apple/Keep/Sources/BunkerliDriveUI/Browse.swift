import BunkerliKit
import BunkerliDriveKit
import BunkerliUI
import SwiftUI
#if os(macOS)
import AppKit
#endif

/// A folder's state while it is on the navigation stack (owned by `KeepModel.folders`): the core's
/// live folder view, its row count, and a version bumped whenever it changes.
@MainActor
@Observable
final class FolderModel {
    enum Load: Equatable { case loading, loaded, failed(String) }

    let path: [String]
    private(set) var handle: FolderHandle?
    private(set) var count = 0
    private(set) var version = 0
    private(set) var load: Load = .loading
    @ObservationIgnored private var watcher: LibraryWatcher?
    @ObservationIgnored private var opening: Task<Void, Never>?
    @ObservationIgnored private var closed = false

    init(path: [String]) { self.path = path }

    /// Opens the folder off the main thread, once; the core reads its listing before answering,
    /// so the first frame already has its rows.
    func open(_ app: KeepApp) async {
        start(app)
        await opening?.value
    }

    /// Starts opening the folder without waiting for it.
    func start(_ app: KeepApp) {
        if opening == nil {
            let watcher = LibraryWatcher { [weak self] in Task { @MainActor in self?.changed() } }
            self.watcher = watcher
            let path = path
            opening = Task {
                do {
                    let handle = try await app.openFolder(path: path, listener: watcher)
                    if closed { handle.close(); return }
                    self.handle = handle
                    changed()
                } catch {
                    load = .failed(SessionModel.describe(error))
                }
            }
        }
    }

    func close() {
        closed = true
        handle?.close()
        handle = nil
        watcher = nil
    }

    private func changed() {
        guard let handle else { return }
        count = Int(handle.count())
        if let error = handle.error(), count == 0 { load = .failed(error) } else { load = .loaded }
        version += 1
    }

    func setFilter(_ text: String) { handle?.setFilter(text: text) }

    /// The rows named, off the main thread.
    func rows(_ names: Set<String>) async -> [FileRowInfo] {
        guard let handle else { return [] }
        let total = UInt64(count)
        return await Task.detached(priority: .userInitiated) { handle.window(start: 0, len: total).filter { names.contains($0.key) } }.value
    }

    func allNames() async -> [String] {
        guard let handle else { return [] }
        let total = UInt64(count)
        return await Task.detached(priority: .userInitiated) { handle.names(start: 0, len: total) }.value
    }
}

private let sorts: [(key: String, label: String, ascendingByDefault: Bool)] = [("name", "Name", true), ("kind", "Kind", true), ("size", "Size", false), ("modified", "Date modified", false)]

private func directionLabel(_ sort: String, ascending: Bool) -> String {
    switch sort {
    case "kind": ascending ? "Kind, A–Z" : "Kind, Z–A"
    case "size": ascending ? "Size, smallest first" : "Size, largest first"
    case "modified": ascending ? "Date modified, oldest first" : "Date modified, newest first"
    default: ascending ? "Name, A–Z" : "Name, Z–A"
    }
}

private func orderLabel(_ sort: String, ascending: Bool) -> String {
    switch sort {
    case "size": ascending ? "Smallest" : "Largest"
    case "modified": ascending ? "Oldest" : "Newest"
    default: ascending ? "A–Z" : "Z–A"
    }
}

/// The file browser of one folder (`BrowseScreen`): its rows in a list or icons, a breadcrumb on
/// the Mac, sorting and view options, search, the selection's actions, adding files, and drops.
struct BrowseScreen: View {
    let model: KeepModel
    let path: [String]
    @State private var folder: FolderModel
    @State private var selection: Set<String> = []
    @State private var selected: [FileRowInfo] = []
    @State private var filter = ""
    @State private var searchActive = false
    @State private var escape: EscapeHandler?
    #if os(macOS)
    #endif

    init(model: KeepModel, path: [String]) {
        self.model = model
        self.path = path
        _folder = State(initialValue: model.folders[path] ?? FolderModel(path: path))
    }

    private var atRoot: Bool { path.count <= 1 }
    private var title: String { atRoot ? "Files" : path.last ?? "Files" }
    private var style: FileListStyle { FileListStyle(model.viewOptions) }
    private var key: String { path.joined(separator: "/") }

    var body: some View {
        Screen {
            header
        } content: {
            content
        }
        .underHeaderNotice { StorageFullBanner(session: model.session) }
        #if os(iOS)
        .environment(\.searchField, selection.isEmpty ? SearchFieldBinding(query: $filter, active: $searchActive, prompt: "Search this folder") : nil)
        #else
        .searchable(text: $filter, isPresented: $searchActive, placement: .toolbar, prompt: "Search this folder")
        .background {
            Button("") { searchActive = true }.keyboardShortcut("f", modifiers: .command).hidden()
            Button("") { searchActive = true }.keyboardShortcut("k", modifiers: .command).hidden()
        }
        #endif
        .task(id: key) {
            guard let app = model.app else { return }
            model.keep(folder)
            await folder.open(app)
            folder.setFilter(filter)
            if DevArgs.all.contains("--select-all") { selection = Set(await folder.allNames()) }
        }
        .task(id: selection) {
            selected = selection.isEmpty ? [] : await folder.rows(selection)
        }
        .onChange(of: filter) { folder.setFilter(filter) }
        .onChange(of: folder.version) { prune() }
        .onAppear {
            let handler = EscapeHandler { [selection = $selection] in
                guard !selection.wrappedValue.isEmpty else { return false }
                selection.wrappedValue = []
                return true
            }
            escape = handler
            model.session.escapeHandlers.append(handler)
        }
        .onDisappear {
            if let escape { model.session.escapeHandlers.removeAll { $0 === escape } }
        }
    }

    /// Drops the selected names that are no longer in the folder.
    private func prune() {
        guard !selection.isEmpty, let handle = folder.handle else { return }
        let names = selection
        Task {
            let kept = await Task.detached(priority: .userInitiated) { names.filter { handle.positionOf(name: $0) != nil } }.value
            if kept.count != selection.count { selection = Set(kept) }
        }
    }

    // MARK: header

    @ViewBuilder
    private var header: some View {
        if !selection.isEmpty {
            Header(title: title, selection: HeaderSelection(count: selection.count, noun: "item", allSelected: selection.count >= folder.count, cancel: { selection = [] }, toggleAll: toggleAll)) {
                selectionActions
            }
        } else {
            #if os(macOS)
            Header(title: title, back: model.place == nil ? nil : { model.pop() }, crumbs: ["Files"] + path.dropFirst(), onCrumb: { model.openAncestor(of: path, depth: $0) }) {
                viewMenus
                StatusBadges(model: model)
                NextcloudBadge(model: model)
                if !model.session.isMirror {
                    ActionMenuButton(symbol: "plus", label: "Add") { addActions } select: { choice in Task { await add(choice) } }
                }
            }
            #else
            Header(title: title) {
                StatusBadges(model: model)
                NextcloudBadge(model: model)
                phoneMenu
            }
            #endif
        }
    }

    private func toggleAll() {
        if selection.count >= folder.count {
            selection = []
        } else {
            Task { selection = Set(await folder.allNames()) }
        }
    }

    private var addActions: [SheetAction] {
        model.session.isMirror ? [] : [SheetAction(key: "folder", label: "New folder", symbol: "folder.badge.plus"), SheetAction(key: "upload", label: "Upload files", symbol: "square.and.arrow.up")]
    }

    #if os(macOS)
    /// Sort, view style and view options (`_sortAndViewGroup`).
    @ViewBuilder
    private var viewMenus: some View {
        let options = model.viewOptions
        ActionMenuButton(symbol: "arrow.up.arrow.down", label: "Sort") {
            sorts.flatMap { sort in
                [sort.ascendingByDefault, !sort.ascendingByDefault].map { ascending in
                    SheetAction(key: "\(sort.key):\(ascending)", label: directionLabel(sort.key, ascending: ascending), symbol: ascending ? "arrow.up" : "arrow.down",
                                selected: options.sort == sort.key && options.ascending == ascending)
                }
            }
        } select: { choice in
            let parts = choice.split(separator: ":")
            model.setViewOptions { $0.sort = String(parts[0]); $0.ascending = parts[1] == "true" }
        }
        ActionMenuButton(symbol: options.layout == "icons" ? "square.grid.2x2" : "list.bullet", label: "View") {
            [SheetAction(key: "list", label: "List", symbol: "list.bullet", selected: options.layout == "list"),
             SheetAction(key: "icons", label: "Icons", symbol: "square.grid.2x2", selected: options.layout == "icons"),
             SheetAction(key: "comfortable", label: "Comfortable", symbol: "rectangle.grid.1x2", selected: options.density == "comfortable", separatorBefore: true),
             SheetAction(key: "compact", label: "Compact", symbol: "rectangle.compress.vertical", selected: options.density == "compact")]
        } select: { choice in
            model.setViewOptions { if choice == "list" || choice == "icons" { $0.layout = choice } else { $0.density = choice } }
        }
    }
    #else
    /// The ⋯ menu on the phone: the view options, changed in place, then adding (`_panelChildren`).
    private var phoneMenu: some View {
        let options = model.viewOptions
        return Menu {
            Picker("Sort by", selection: Binding(get: { options.sort }, set: { sort in
                model.setViewOptions { $0.sort = sort; $0.ascending = sorts.first { $0.key == sort }?.ascendingByDefault ?? true }
            })) {
                ForEach(sorts, id: \.key) { Text($0.key == "modified" ? "Date" : $0.label).tag($0.key) }
            }
            .pickerStyle(.menu)
            Picker("Order", selection: Binding(get: { options.ascending }, set: { ascending in model.setViewOptions { $0.ascending = ascending } })) {
                Label(orderLabel(options.sort, ascending: true), systemImage: "arrow.up").tag(true)
                Label(orderLabel(options.sort, ascending: false), systemImage: "arrow.down").tag(false)
            }
            .pickerStyle(.menu)
            Picker("View", selection: Binding(get: { options.layout }, set: { layout in model.setViewOptions { $0.layout = layout } })) {
                Label("List", systemImage: "list.bullet").tag("list")
                Label("Icons", systemImage: "square.grid.2x2").tag("icons")
            }
            .pickerStyle(.menu)
            Picker("Rows", selection: Binding(get: { options.density }, set: { density in model.setViewOptions { $0.density = density } })) {
                Text("Comfortable").tag("comfortable")
                Text("Compact").tag("compact")
            }
            .pickerStyle(.menu)
            Divider()
            ForEach(addActions) { action in
                Button { Task { await add(action.key) } } label: { Label(action.label, systemImage: action.symbol) }
            }
        } label: { Label("More", systemImage: "ellipsis") }
        .accessibilityLabel("View options and adding")
    }
    #endif

    // MARK: selection actions

    @ViewBuilder
    private var selectionActions: some View {
        let items = selected
        let actions = actions(for: items)
        #if os(macOS)
        ForEach(actions) { action in
            MacIconButton(symbol: action.symbol, label: action.label, tint: action.destructive ? Theme.alert : nil, role: action.destructive ? .destructive : nil) { Task { await perform(action.key, on: items) } }
        }
        #else
        ForEach(actions) { action in
            Button(role: action.destructive ? .destructive : nil) { Task { await perform(action.key, on: items) } } label: { Label(action.label, systemImage: action.symbol) }
        }
        #endif
    }

    /// What can be done with `items`: the selection header's buttons and a right click's menu.
    private func actions(for items: [FileRowInfo]) -> [SheetAction] { readable(allActions(items)) }

    /// In a window onto a mirror, only what reads: Download and Share.
    private func readable(_ actions: [SheetAction]) -> [SheetAction] {
        model.session.isMirror ? actions.filter { $0.key == "download" || $0.key == "share" } : actions
    }

    /// Asks before reading `items` from a mirror when that is a lot; true to go ahead.
    private func approveReading(_ items: [FileRowInfo]) async -> Bool {
        guard model.session.isMirror, let app = model.app else { return true }
        let groups = grouped(items)
        var total = MirrorCostInfo(requests: 0, bytes: 0, needsAsking: false)
        for group in groups {
            guard let cost = try? await app.mirrorCostOfItems(parent: group.parent, names: group.names) else { continue }
            total = MirrorCostInfo(requests: total.requests + cost.requests, bytes: total.bytes + cost.bytes, needsAsking: total.needsAsking || cost.needsAsking)
        }
        return await model.session.approveMirrorCost(total)
    }

    private func allActions(_ items: [FileRowInfo]) -> [SheetAction] {
        guard !items.isEmpty else { return [SheetAction(key: "delete", label: "Delete", symbol: "trash", destructive: true)] }
        let movable = items.allSatisfy { $0.hash != nil && $0.pendingStatus == nil }
        if items.count == 1 {
            var actions = allItemActions(items[0])
            let at = actions.firstIndex { $0.key == "delete" } ?? actions.count
            if movable { actions.insert(SheetAction(key: "move", label: "Move", symbol: "folder"), at: at) }
            return actions
        }
        var actions: [SheetAction] = []
        if items.allSatisfy(canShare) { actions.append(SheetAction(key: "share", label: "Share", symbol: "square.and.arrow.up")) }
        if movable { actions.append(SheetAction(key: "sharelink", label: "Share link", symbol: "link")) }
        if items.allSatisfy(canKeepOffline) { actions.append(SheetAction(key: "offline", label: items.allSatisfy(\.pinned) ? "Remove offline copies" : "Make available offline", symbol: "arrow.down.circle")) }
        if movable { actions.append(SheetAction(key: "move", label: "Move", symbol: "folder")) }
        actions.append(SheetAction(key: "delete", label: "Delete", symbol: "trash", destructive: true))
        return actions
    }

    private func perform(_ key: String, on items: [FileRowInfo]) async {
        guard !items.isEmpty else { return }
        switch key {
        case "move": await moveSelected(items)
        case "delete": await delete(items)
        case "share": await share(items)
        case "sharelink": await shareLink(items)
        case "offline": await toggleOffline(items)
        default:
            if items.count == 1 {
                await onItemAction(items[0], key)
                selection = []
            }
        }
    }

    private func canShare(_ item: FileRowInfo) -> Bool { !item.isDir && item.hash != nil && item.pendingStatus == nil && !item.purged }
    private func canKeepOffline(_ item: FileRowInfo) -> Bool { item.hash != nil && item.pendingStatus == nil && !item.purged }
    private func pathOf(_ item: FileRowInfo) -> [String] { path + item.parent + [item.name] }

    /// The items by the folder each is in (a search shows items from subfolders too).
    private func grouped(_ items: [FileRowInfo]) -> [ItemsIn] {
        var order: [[String]] = []
        var names: [[String]: [String]] = [:]
        for item in items {
            let parent = path + item.parent
            if names[parent] == nil { order.append(parent) }
            names[parent, default: []].append(item.name)
        }
        return order.map { ItemsIn(parent: $0, names: names[$0] ?? []) }
    }

    /// What can be done with one item (`_itemActions`).
    private func allItemActions(_ item: FileRowInfo) -> [SheetAction] {
        var actions: [SheetAction] = []
        if item.purged {
            return [SheetAction(key: "rename", label: "Rename", symbol: "pencil"), SheetAction(key: "delete", label: "Delete", symbol: "trash", destructive: true)]
        }
        if !item.isDir && item.hash != nil { actions.append(SheetAction(key: "download", label: "Download", symbol: "arrow.down.to.line")) }
        if canShare(item) { actions.append(SheetAction(key: "share", label: "Share", symbol: "square.and.arrow.up")) }
        if item.hash != nil && item.pendingStatus == nil { actions.append(SheetAction(key: "sharelink", label: "Share link", symbol: "link")) }
        if canKeepOffline(item), item.pinned || !item.covered {
            actions.append(SheetAction(key: "offline", label: item.pinned ? "Remove offline copy" : "Make available offline", symbol: "arrow.down.circle"))
        }
        if !item.isDir && item.hash != nil { actions.append(SheetAction(key: "history", label: "Version history", symbol: "clock.arrow.circlepath")) }
        if item.opId != nil && item.pendingStatus == "failed" { actions.append(SheetAction(key: "retry", label: "Try again", symbol: "arrow.clockwise")) }
        if item.opId != nil && (item.pendingStatus == "failed" || item.pendingStatus == "conflicted") {
            actions.append(SheetAction(key: "discard", label: "Discard this change", symbol: "xmark", destructive: true))
        }
        actions.append(SheetAction(key: "rename", label: "Rename", symbol: "pencil"))
        actions.append(SheetAction(key: "delete", label: "Delete", symbol: "trash", destructive: true))
        return actions
    }

    private func onItemAction(_ item: FileRowInfo, _ choice: String) async {
        guard let app = model.app else { return }
        let parent = path + item.parent
        switch choice {
        case "download":
            guard let hash = item.hash, await approveReading([item]) else { return }
            do {
                let ticket = WorkTicket()
                let name = item.name
                let size = item.sizeBytes ?? 0
                let saved = try await model.session.runWithProgress(title: "Downloading “\(name)”") { run in
                    _ = TicketProgress(run, ticket: ticket, files: [(name, size)])
                    return try await app.downloadFile(hash: hash, name: name, ticket: ticket)
                }
                if let saved { model.toast("Saved to \(saved)") } else { ticket.cancel() }
            } catch {
                model.toast(fileUnavailable(error, "download"))
            }
        case "share": await share([item])
        case "sharelink": await shareLink([item])
        case "offline": await toggleOffline([item])
        case "history": model.push(.versions(pathOf(item)))
        case "retry":
            if let op = item.opId { await run("Couldn't try again") { try await app.retryChange(opId: op) } }
        case "discard":
            if let op = item.opId { await run("Couldn't discard the change") { try await app.discardChange(opId: op) } }
        case "rename":
            guard let name = await model.session.prompt(title: "Rename", confirmLabel: "Rename", text: item.name), name != item.name else { return }
            let old = item.name
            await run("Couldn't rename") { try await app.rename(parent: parent, oldName: old, newName: name) }
        case "delete": await delete([item])
        default: break
        }
    }

    private func run(_ failure: String, _ work: @escaping @Sendable () async throws -> Void) async {
        do { try await work() } catch { model.toast("\(failure): \(SessionModel.describe(error))") }
    }

    /// Deletes at once, with Undo. Asks first only when something is still on its way up: Undo has
    /// nothing in the vault to bring that back from.
    private func delete(_ items: [FileRowInfo]) async {
        guard let app = model.app, !items.isEmpty else { return }
        let what = items.count == 1 ? "“\(items[0].name)”" : "\(items.count) items"
        if items.contains(where: { $0.pendingStatus != nil }) {
            guard await model.confirm(title: "Delete \(what)?", message: "\(items.count == 1 ? "It hasn't" : "Some of them haven't") finished uploading, so this can't be undone.",
                                      confirmLabel: "Delete", destructive: true) else { return }
        }
        do {
            let undo = try await app.deleteItems(groups: grouped(items))
            selection = []
            model.toastDone("Deleted \(what)", undo: undo)
        } catch {
            model.toast("Couldn't delete: \(SessionModel.describe(error))")
        }
    }

    private func moveSelected(_ items: [FileRowInfo]) async {
        guard let app = model.app, !items.isEmpty else { return }
        let excluded = items.filter(\.isDir).map(pathOf)
        let prompt = items.count == 1 ? "Move “\(items[0].name)” to…" : "Move \(items.count) items to…"
        guard let destination = await chooseFolder(model: model, app: app, prompt: prompt, actionLabel: "Move here", start: path, excluded: excluded) else { return }
        await moveInto(grouped(items), destination)
    }

    /// Moves the rows with these keys (the drag of a selection) into `into`, a folder row's key.
    private func moveInto(keys: [String], into: String) async {
        let items = await folder.rows(Set(keys))
        guard let target = await folder.rows([into]).first else { return }
        await moveInto(grouped(items), pathOf(target))
    }

    private func moveInto(_ groups: [ItemsIn], _ destination: [String]) async {
        guard let app = model.app else { return }
        let count = groups.reduce(0) { $0 + $1.names.count }
        do {
            let result = try await app.moveItems(groups: groups, destination: destination)
            let moved = Int(result.count)
            selection = []
            let skipped = count - moved
            model.toastDone(moved == 0 ? "Nothing was moved\(skipped > 0 ? " — items still uploading or already there" : "")."
                        : "\(moved == 1 ? "Moved 1 item" : "Moved \(moved) items")\(skipped > 0 ? " (\(skipped) skipped)" : "")", undo: result.undo)
        } catch {
            model.toast("Couldn't move: \(SessionModel.describe(error))")
        }
    }

    private func toggleOffline(_ items: [FileRowInfo]) async {
        guard let app = model.app, !items.isEmpty else { return }
        if items.allSatisfy(\.pinned) {
            let paths = items.map(pathOf)
            await app.unpin(paths: paths)
            selection = []
            model.toast(items.count == 1 ? "Removed from offline" : "Removed \(items.count) items from offline")
            return
        }
        let keepable = items.filter(canKeepOffline)
        let groups = grouped(keepable)
        if !groups.isEmpty { await run("Couldn't keep it offline") { try await app.pin(groups: groups) } }
        selection = []
        model.toast(groups.isEmpty ? "Wait for it to finish uploading first." : !model.session.online ? "Will download when you're back online." : "Downloading for offline use…")
    }

    private func shareLink(_ items: [FileRowInfo]) async {
        guard let app = model.app else { return }
        let target = ShareTargetInfo.files(items: items.map { SharedFileInfo(path: pathOf($0), isFolder: $0.isDir, id: $0.id) })
        await model.session.shareLink(target, defaultTitle: items.count == 1 ? items[0].name : "\(items.count) items") { request, ticket in
            try app.sharedLinkCreate(request: request, ticket: ticket)
        }
        selection = []
    }

    /// Decrypts the files to local copies (the same ones previews use) and hands them to the system
    /// share sheet: what is picked there gets the plain files.
    private func share(_ items: [FileRowInfo]) async {
        guard let app = model.app else { return }
        let shareable = items.filter(canShare).compactMap { item in item.hash.map { ($0, item.name, item.sizeBytes ?? 0) } }
        guard !shareable.isEmpty, await approveReading(items.filter(canShare)) else { return }
        let ticket = WorkTicket()
        do {
            let title = shareable.count == 1 ? "Preparing to share" : "Preparing \(shareable.count) files to share"
            let paths = try await model.session.runWithProgress(title: title) { run in
                var done: [String] = []
                let progress = TicketProgress(run, ticket: ticket, files: shareable.map { ($0.1, $0.2) })
                for (i, (hash, name, _)) in shareable.enumerated() {
                    if run.isCancelled { break }
                    progress.begin(i)
                    await done.append(try app.prepareFile(hash: hash, name: name, ticket: ticket))
                }
                return done
            }
            guard let paths else { ticket.cancel(); return }
            await KeepShareSheet.share(paths.map { URL(fileURLWithPath: $0) })
        } catch {
            model.toast(fileUnavailable(error, "share"))
        }
    }

    // MARK: opening

    private func open(_ item: FileRowInfo) {
        if item.purged && !item.isDir {
            model.toast("“\(item.name)” was permanently deleted")
            return
        }
        if item.pendingStatus == "failed" || item.pendingStatus == "conflicted" {
            Task {
                guard let choice = await model.session.chooseAction(readable(allItemActions(item))) else { return }
                await onItemAction(item, choice)
            }
            return
        }
        if item.isDir {
            Task { await model.openFolder(pathOf(item)) }
            return
        }
        guard let hash = item.hash, isPreviewable(item.name) else { return }
        Task { await preview(hash: hash, name: item.name, size: item.sizeBytes ?? 0) }
    }

    private func preview(hash: String, name: String, size: Int64) async {
        guard let app = model.app else { return }
        let ticket = WorkTicket()
        do {
            let path = try await model.session.runWithProgress(title: "Opening “\(name)”") { run in
                _ = TicketProgress(run, ticket: ticket, files: [(name, size)])
                return try await app.prepareFile(hash: hash, name: name, ticket: ticket)
            }
            guard let path else { ticket.cancel(); return }
            QuickLook.shared.preview(path)
        } catch {
            model.toast(fileUnavailable(error, "open"))
        }
    }

    /// A file's contents come from the server the first time and from a local copy after that.
    private func fileUnavailable(_ error: Error, _ verb: String) -> String {
        let text = SessionModel.describe(error)
        let offline = text.lowercased().contains("network") || text.lowercased().contains("offline") || text.lowercased().contains("connect")
        return offline ? "Not available offline — files you've opened while connected are kept on this device." : "Couldn't \(verb) the file: \(text)"
    }

    // MARK: adding

    private func add(_ choice: String) async {
        guard let app = model.app else { return }
        switch choice {
        case "folder":
            guard let name = await model.session.prompt(title: "New folder", confirmLabel: "Create") else { return }
            let parent = path
            await run("Couldn't create the folder") { try await app.createFolder(parent: parent, name: name) }
        case "upload":
            await uploadPicked(model: model, into: path, await pickFiles())
        default: break
        }
    }

    // MARK: body

    @ViewBuilder
    private var content: some View {
        switch folder.load {
        case .failed(let error):
            MessageState(text: error.lowercased().contains("network") ? "Couldn't load this folder — offline and nothing cached yet." : "Couldn't load this folder: \(error)")
        case .loading:
            Color.clear
        case .loaded:
            ZStack {
                if let handle = folder.handle {
                    FileList(handle: handle, version: folder.version, count: folder.count, style: style, selected: selection, actions: listActions,
                             initialOffset: model.scrollOffsets[key] ?? 0)
                        .id(key)
                        .edgeToEdge()
                }
                if folder.count == 0 {
                    MessageState(symbol: filter.isEmpty ? "folder" : "magnifyingglass", text: filter.isEmpty ? "This folder is empty" : "No matches").allowsHitTesting(false)
                }
            }
        }
    }

    private var listActions: FileListActions {
        var actions = FileListActions()
        actions.open = { open($0) }
        actions.touched = { item in if item.isDir { model.prepareFolder(pathOf(item)) } }
        actions.toggle = { name in if selection.contains(name) { selection.remove(name) } else { selection.insert(name) } }
        actions.add = { names in selection.formUnion(names) }
        actions.sweep = { name, on in if on { selection.insert(name) } else { selection.remove(name) } }
        actions.selectAll = { Task { selection = Set(await folder.allNames()) } }
        actions.clear = { selection = [] }
        actions.only = { selection = [$0] }
        actions.key = { key in
            switch key {
            case .delete:
                guard !selection.isEmpty else { return false }
                Task { await delete(await folder.rows(selection)) }
                return true
            case .open:
                guard selection.count == 1 else { return false }
                Task {
                    guard let item = await folder.rows(selection).first else { return }
                    selection = []
                    open(item)
                }
                return true
            }
        }
        actions.menu = { item in
            let items = selection.contains(item.key) ? await folder.rows(selection) : [item]
            var actions = self.actions(for: items)
            if let last = actions.indices.last, actions[last].key == "delete" { actions[last].separatorBefore = true }
            return (actions, { key in Task { await perform(key, on: items) } })
        }
        actions.moveInto = { keys, into in Task { await moveInto(keys: keys, into: into) } }
        actions.dropped = { urls in Task { await dropFiles(model: model, into: path, urls) } }
        let key = key
        actions.scrolled = { [weak model] offset in model?.scrollOffsets[key] = offset }
        return actions
    }
}

/// The badges for the vault as a whole (`SessionStatusBadges`): uploads waiting for Wi-Fi, and the
/// server out of reach. Tapping one says what it means.
struct StatusBadges: View {
    let model: KeepModel

    private var finderOffLabel: String {
        #if os(macOS)
        "Finder off"
        #else
        "Files off"
        #endif
    }

    var body: some View {
        let session = model.session
        let changes = session.pending
        if session.online && !session.uploadsAllowed {
            StatusBadge(symbol: "clock", label: "Waiting for Wi-Fi · \(changes)") {
                model.toast("Uploads are paused until you're on Wi-Fi. Your changes are saved on this device. You can change this in Settings.")
            }
        }
        if model.finder.status == "userDisabled" {
            StatusBadge(symbol: "exclamationmark.circle", label: finderOffLabel) { Task { await model.explainFinderOff() } }
        }
        #if os(macOS)
        if model.finder.status == "serviceStuck" {
            StatusBadge(symbol: "exclamationmark.circle", label: "Finder stuck") {
                model.toast("macOS's Finder file service has stopped working, so Bunkerli Drive can't appear in Finder. Restarting the Mac fixes it.")
            }
        }
        #endif
        if !session.online {
            StatusBadge(symbol: "icloud.slash", label: changes == 0 ? "Offline" : "Offline · \(changes)") {
                model.toast(changes == 0
                            ? "You're offline. Anything you change is kept on this device and syncs when the connection returns."
                            : "You're offline. \(changes) change\(changes == 1 ? " is" : "s are") saved on this device and will sync when the connection returns.")
            }
        }
    }
}

/// Uploads wait because the account's storage is full: how many changes wait, and trying again
/// once space was freed.
struct StorageFullBanner: View {
    let session: SessionModel

    var body: some View {
        VStack(spacing: 0) {
            if session.storageFull {
                InlineNotice(title: "Vault full", text: "\(session.pending) change\(session.pending == 1 ? "" : "s") waiting", actionLabel: "Retry", action: retry)
            }
        }
    }

    private func retry() {
        guard let core = session.core else { return }
        Task(priority: .userInitiated) { await core.retryFullStorage() }
    }
}

/// A pill in the header for a state of the vault as a whole (`StatusBadge`).
struct StatusBadge: View {
    let symbol: String
    let label: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: Theme.Space.xs + 2) {
                Image(systemName: symbol).font(.app(size: 13))
                Text(label).font(Theme.Text.caption)
            }
            .foregroundStyle(Theme.inkDim)
            .padding(.horizontal, Theme.Space.md).padding(.vertical, Theme.Space.xs + 2).frame(minHeight: 32)
            .overlay(Capsule().strokeBorder(Theme.hairlineStrong))
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .help(label)
        .accessibilityLabel(label)
    }
}

/// "Nextcloud · 1,234 imported" once an import from Nextcloud has ended, until it is dismissed.
struct NextcloudBadge: View {
    let model: KeepModel

    var body: some View {
        if let state = model.imports.current.first(where: { $0.owner == "nextcloud" && $0.stage == "done" }) {
            let imported = state.lastRecord?.imported ?? state.imported
            let failed = state.outcome == "failed" || state.error != nil
            StatusBadge(symbol: failed ? "exclamationmark.circle" : "checkmark", label: "Nextcloud · \(failed ? "failed" : "\(formatCount(Int(imported))) imported")") {
                model.push(.place(.imports))
            }
        }
    }
}

// MARK: shared steps of adding files

/// Asks whether to upload big archives (`askAboutArchives`); the paths to leave out.
@MainActor
func askAboutArchives(model: KeepModel, app: KeepApp, prompt: ArchivePromptInfo?) async -> Set<String> {
    guard let prompt else { return [] }
    var lines = prompt.named.map { "\($0.name)\($0.bytes.map { " (\(formatBytes(Int64($0))))" } ?? "")" }
    if prompt.more > 0 { lines.append("+ \(prompt.more) more") }
    let answer = await model.session.choose(title: prompt.title, message: lines.joined(separator: "\n") + "\n\n" + prompt.message,
                                            choices: [("skip", prompt.skipLabel, false), ("upload", prompt.uploadLabel, false)], applyAllLabel: prompt.dontRemindLabel)
    if answer?.all == true { await app.stopAskingAboutArchives() }
    return answer?.key == "upload" ? [] : Set(prompt.archivePaths)
}

@MainActor
func reportUnreadable(model: KeepModel, _ failed: [String]) async {
    guard !failed.isEmpty else { return }
    let shown = failed.prefix(5).joined(separator: "\n")
    let more = failed.count > 5 ? "\nand \(failed.count - 5) more" : ""
    _ = await model.session.confirm(title: "\(failed.count) file\(failed.count == 1 ? "" : "s") could not be read", message: shown + more, confirmLabel: "OK", cancelLabel: nil)
}

/// Picked files go up as one version, after the archives question.
@MainActor
func uploadPicked(model: KeepModel, into parent: [String], _ urls: [URL]) async {
    guard let app = model.app, !urls.isEmpty else { return }
    let files = urls.map { LocalFileInfo(name: $0.lastPathComponent, path: $0.path) }
    let skipped = await askAboutArchives(model: model, app: app, prompt: await app.archivePrompt(files: files))
    let kept = files.filter { !skipped.contains($0.path) }
    guard !kept.isEmpty, await model.session.hasRoom(for: kept.map(\.path), noun: "file") else { return }
    do {
        let failed = try await app.uploadFiles(parent: parent, files: kept)
        await reportUnreadable(model: model, failed)
    } catch {
        model.toast("Couldn't upload: \(SessionModel.describe(error))")
    }
}

/// Files and folders dropped on the window go into the folder shown (`_onFilesDropped`):
/// collisions are asked about first, one at a time, then archives, then it goes up as one version.
@MainActor
func dropFiles(model: KeepModel, into parent: [String], _ urls: [URL]) async {
    guard let app = model.app, !urls.isEmpty else { return }
    var files: [LocalFileInfo] = []
    var folders: [String] = []
    for url in urls {
        var isDir: ObjCBool = false
        if FileManager.default.fileExists(atPath: url.path, isDirectory: &isDir), isDir.boolValue { folders.append(url.path) } else { files.append(LocalFileInfo(name: url.lastPathComponent, path: url.path)) }
    }
    let drop = app.planDrop(parent: parent, files: files, folders: folders)
    var answer: (key: String, all: Bool)? = nil
    do {
        while true {
            let reply = answer
            let step = try await app.dropNext(session: drop, choice: reply?.key, applyAll: reply?.all ?? false)
            switch step.state {
            case "ask":
                if DevArgs.all.contains("--overwrite") {
                    answer = ("overwrite", true)
                    continue
                }
                let labels = ["stop": "Stop", "merge": "Merge", "overwrite": "Overwrite", "skip": "Skip"]
                let choices = step.choices.map { (key: $0, label: labels[$0] ?? $0, destructive: $0 == "overwrite") }
                guard let picked = await model.session.choose(title: step.title ?? "", message: step.message ?? "", choices: choices, applyAllLabel: step.applyAllLabel) else {
                    answer = ("stop", false)
                    continue
                }
                answer = picked
            case "ready":
                let local = await app.dropFiles(session: drop)
                let skipped = await askAboutArchives(model: model, app: app, prompt: await app.archivePrompt(files: local))
                guard await model.session.hasRoom(for: local.filter { !skipped.contains($0.path) }.map(\.path), noun: "file") else { return }
                let failed = try await app.uploadDrop(session: drop, skip: Array(skipped))
                await reportUnreadable(model: model, failed)
                return
            default:
                return
            }
        }
    } catch {
        _ = await model.session.confirm(title: "Couldn't save the dropped items", message: SessionModel.describe(error), confirmLabel: "OK", cancelLabel: nil)
    }
}

/// The system's file picker: several files at a time.
@MainActor
func pickFiles() async -> [URL] {
    #if os(macOS)
    let panel = NSOpenPanel()
    panel.allowsMultipleSelection = true
    panel.canChooseFiles = true
    panel.canChooseDirectories = false
    panel.prompt = "Upload"
    return panel.runModal() == .OK ? panel.urls : []
    #else
    return await FilePicker.pick()
    #endif
}
