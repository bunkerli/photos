import BunkerliKit
import BunkerliDriveKit
import BunkerliUI
import SwiftUI

/// The 40 pt icon square of a row on these screens.
struct FileIconSquare: View {
    let symbol: String
    var color: Color = Theme.inkDim

    var body: some View {
        Image(systemName: symbol).font(.app(size: 18)).foregroundStyle(color)
            .frame(width: 40, height: 40)
            .background(RoundedRectangle(cornerRadius: Theme.Radius.m).fill(Theme.raised))
            .overlay(RoundedRectangle(cornerRadius: Theme.Radius.m).strokeBorder(Theme.hairline))
    }
}

let folderColor = Color(platform: Theme.blend(.systemYellow, 0.25, .brown))

/// A path from the vault root, said from the Files folder ("docs/2024").
func withinFiles(_ path: [String]) -> [String] { path.first == "Files" ? Array(path.dropFirst()) : path }

// MARK: Available offline

/// Everything kept available offline (`OfflineScreen`): each pinned file or folder with how much
/// of it is on this device, the space used in total, and a way to let go of any of it.
struct OfflineScreen: View {
    let model: KeepModel

    var body: some View {
        let offline = model.offline
        Screen(floating: false) {
            Header(title: "Available offline", subtitle: summary(offline)) { EmptyView() }
        } content: {
            VStack(spacing: 0) {
                if offline.refreshing && offline.filesTotal > 0 {
                    AppProgressBar(value: Double(offline.filesDone) / Double(max(offline.filesTotal, 1)), detail: nil, label: "Downloading for offline use")
                        .padding(.horizontal, Theme.Space.lg).padding(.bottom, Theme.Space.md)
                }
                if offline.items.isEmpty {
                    MessageState(symbol: "arrow.down.circle", text: "Nothing is kept offline yet")
                } else {
                    List {
                        ForEach(offline.items, id: \.path) { item in
                            PinRow(item: item, refreshing: offline.refreshing, open: item.missing ? nil : { open(item) }) { remove(item) }
                                .listRowInsets(EdgeInsets())
                                .listRowBackground(Color.clear)
                        }
                    }
                    .listStyle(.plain)
                    .scrollContentBackground(.hidden)
                }
            }
        }
    }

    private func summary(_ offline: OfflineSnapshotInfo) -> String {
        let used = formatBytes(Int64(offline.bytesOnDevice))
        if let error = offline.lastError { return "\(used) used · \(error == "Offline" ? "waiting for a connection to finish" : "couldn't finish: \(error)")" }
        return offline.refreshing ? "\(used) used · updating…" : "\(used) used"
    }

    /// A folder opens itself; a file opens the folder it is in.
    private func open(_ item: OfflineItemInfo) {
        model.showFolder(item.isDir ? item.path : Array(item.path.dropLast()))
    }

    private func remove(_ item: OfflineItemInfo) {
        guard let app = model.app else { return }
        let paths = [item.path]
        Task(priority: .userInitiated) { await app.unpin(paths: paths) }
    }
}

private struct PinRow: View {
    let item: OfflineItemInfo
    let refreshing: Bool
    let open: (() -> Void)?
    let remove: () -> Void

    private var detail: String {
        let path = withinFiles(item.path)
        let place = path.count > 1 ? "in \(path.dropLast().joined(separator: "/")) · " : ""
        if item.missing { return "\(place)no longer in the vault" }
        if item.files == 0 && !item.complete { return "\(place)\(refreshing ? "downloading…" : "waiting")" }
        let size = formatBytes(Int64(item.bytes))
        if !item.isDir { return "\(place)\(item.complete ? size : "downloading…")" }
        let files = item.files == 1 ? "1 file" : "\(item.files) files"
        return "\(place)\(item.complete ? "\(files) · \(size)" : "\(item.filesReady) of \(files) downloaded")"
    }

    var body: some View {
        HStack(spacing: Theme.Space.md) {
            FileIconSquare(symbol: item.isDir ? "folder" : "doc", color: item.isDir ? folderColor : Theme.inkDim)
            VStack(alignment: .leading, spacing: 2) {
                Text(item.name).font(Theme.Text.row).lineLimit(1)
                HStack(spacing: Theme.Space.xs) {
                    Image(systemName: "arrow.down.circle").font(.app(size: 11)).foregroundStyle(item.complete ? Theme.cipher : Theme.inkFaint)
                    Text(detail).font(Theme.Text.data).foregroundStyle(Theme.inkDim).lineLimit(1)
                }
            }
            Spacer(minLength: Theme.Space.md)
            PillButton(label: "Remove", kind: .destructive, action: remove)
        }
        .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.md)
        .contentShape(Rectangle())
        .onTapGesture { open?() }
        .accessibilityLabel(item.isDir ? "Open \(item.name)" : "Show \(item.name) in its folder")
    }
}

// MARK: Lost & found

/// Everything past commits deleted that isn't in the vault now, newest first, each restorable to
/// where it came from (`LostAndFoundScreen`). Read a page at a time from the deleted-items index.
struct LostFoundScreen: View {
    enum Load: Equatable { case loading, loaded, failed(String) }

    let model: KeepModel
    @State private var handle: LostFoundHandle?
    @State private var items: [DeletedItemInfo] = []
    @State private var exhausted = false
    @State private var load: Load = .loading
    @State private var reading = false
    @State private var coverage: IndexProgress?
    @State private var canPurge = false

    var body: some View {
        Screen {
            Header(title: "Lost & found") {
                if items.count > 1 {
                    #if os(macOS)
                    PillButton(label: "Restore all", kind: .tertiary) { Task { await restore(items) } }
                    #else
                    Button("Restore all") { Task { await restore(items) } }
                    #endif
                }
            }
        } content: {
            list
        }
        .storageJobNotice(session: model.session, job: .deletedFiles, text: "Recent deletions not listed")
        .task { await open() }
        .task { await catchUp() }
        .refreshes(.deletedFiles, on: model.session.core) {
            coverage = model.app?.lostFoundCoverage()
            await open()
        }
    }

    @ViewBuilder
    private var emptyState: some View {
        switch load {
        case .loading: Color.clear
        case .failed(let error): MessageState(text: error)
        case .loaded:
            VStack(spacing: Theme.Space.md) {
                MessageState(symbol: "archivebox", text: coverage == nil ? "Lost & found isn't ready yet" : exhausted ? "Nothing has been deleted" : "Nothing found in what's been read so far").fixedSize()
                if !exhausted { PillButton(label: "Load more", kind: .secondary, enabled: !reading) { Task { await more() } } }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    private var caption: some View {
        Text("Files and folders that were deleted. Restoring puts them back where they were.")
            .font(Theme.Text.caption).foregroundStyle(Theme.inkDim)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.md)
    }

    @ViewBuilder
    private var list: some View {
        if items.isEmpty {
            VStack(spacing: 0) {
                caption
                emptyState
            }
            #if os(macOS)
            .padding(.top, Theme.headerHeight)
            #endif
        } else {
            List {
                caption
                    .listRowInsets(EdgeInsets()).listRowBackground(Color.clear).listRowSeparator(.hidden)
                ForEach(items, id: \.key) { item in
                    DeletedRow(item: item, canPurge: canPurge, restore: { Task { await restore([item]) } }, purge: { Task { await purge([item]) } }, open: { Task { await preview(item) } })
                        .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
                }
                if !exhausted {
                    Button { Task { await more() } } label: { Text("Load more").font(Theme.Text.row).foregroundStyle(Theme.cipher).opacity(reading ? 0 : 1) }
                        .buttonStyle(.plain).disabled(reading)
                        .frame(maxWidth: .infinity).padding(.vertical, Theme.Space.xl)
                        .listRowBackground(Color.clear)
                }
            }
            .listStyle(.plain).scrollContentBackground(.hidden)
        }
    }

    private func open() async {
        guard let app = model.app else { return }
        do {
            let handle = try await app.openLostFound()
            self.handle = handle
            read(handle)
            load = .loaded
            canPurge = await Task.detached(priority: .utility) { handle.canPurge() }.value
            if items.count < 10 && !exhausted { await more() }
        } catch {
            load = .failed(describe(error))
        }
    }

    /// Brings the index up to date while the screen is open, then reads the list again.
    private func catchUp() async {
        guard let app = model.app else { return }
        coverage = app.lostFoundCoverage()
        let watch = Task {
            while !Task.isCancelled {
                coverage = app.lostFoundCoverage()
                try? await Task.sleep(for: .milliseconds(500))
            }
        }
        let moved = await app.lostFoundCatchUp()
        watch.cancel()
        coverage = app.lostFoundCoverage()
        if moved, !Task.isCancelled { await open() }
    }

    private func read(_ handle: LostFoundHandle) {
        items = handle.items()
        exhausted = handle.exhausted()
    }

    private func more() async {
        guard let handle, !reading else { return }
        reading = true
        defer { reading = false }
        do {
            try await handle.loadMore()
            read(handle)
        } catch {
            load = .failed(describe(error))
        }
    }

    private func describe(_ error: Error) -> String {
        let text = SessionModel.describe(error)
        return text.lowercased().contains("network") ? "You're offline. Lost & found reads the vault's index from the server, so it needs a connection." : "Couldn't read the index: \(text)"
    }

    private func restore(_ chosen: [DeletedItemInfo]) async {
        guard let handle, !chosen.isEmpty else { return }
        let keys = chosen.map(\.key)
        do {
            let names = try await handle.restore(keys: keys)
            read(handle)
            let renamed = zip(chosen, names).filter { $0.name != $1 }.count
            model.toast(chosen.count == 1 ? "Restored “\(names.first ?? chosen[0].name)”" : "Restored \(chosen.count) items\(renamed == 0 ? "" : " (\(renamed) renamed — the name was taken)")")
        } catch {
            model.toast("Couldn't restore: \(SessionModel.describe(error))")
        }
    }

    private func purge(_ chosen: [DeletedItemInfo]) async {
        guard let handle, !chosen.isEmpty else { return }
        let ok = await model.confirm(title: chosen.count == 1 ? "Delete “\(chosen[0].name)” permanently?" : "Delete \(chosen.count) items permanently?",
                                     message: "Every version is removed from the server. This can't be undone.",
                                     confirmLabel: "Delete permanently", destructive: true)
        guard ok else { return }
        let keys = chosen.map(\.key)
        do {
            try await handle.purge(keys: keys)
            read(handle)
        } catch {
            model.toast("Couldn't delete: \(SessionModel.describe(error))")
        }
    }

    private func preview(_ item: DeletedItemInfo) async {
        guard let app = model.app, !item.isDir, isPreviewable(item.name) else { return }
        let (hash, name) = (item.hash, item.name)
        guard let path = try? await app.prepareFile(hash: hash, name: name, ticket: WorkTicket()) else { return }
        QuickLook.shared.preview(path)
    }
}

private struct DeletedRow: View {
    let item: DeletedItemInfo
    let canPurge: Bool
    let restore: () -> Void
    let purge: () -> Void
    let open: () -> Void

    private var detail: String {
        let parent = withinFiles(item.parentPath)
        let place = parent.isEmpty ? "" : "in \(parent.joined(separator: "/")) · "
        return item.isDir ? "\(place)folder" : "\(place)\(formatBytes(item.size.map(Int64.init)))"
    }

    var body: some View {
        HStack(spacing: Theme.Space.md) {
            FileIconSquare(symbol: item.isDir ? "folder" : "doc", color: item.isDir ? folderColor : Theme.inkDim)
            VStack(alignment: .leading, spacing: 2) {
                Text(item.name).font(Theme.Text.row).lineLimit(1)
                Text(detail).font(Theme.Text.data).foregroundStyle(Theme.inkDim).lineLimit(1)
                Text("Deleted \(formatTimestamp(item.deletedAt))").font(Theme.Text.caption).foregroundStyle(Theme.inkFaint).lineLimit(1)
            }
            Spacer(minLength: Theme.Space.sm)
            Button(action: purge) { Text("Delete").font(Theme.Text.row).foregroundStyle(Theme.inkDim).padding(Theme.Space.sm) }
                .buttonStyle(.plain).help("Delete “\(item.name)” permanently")
                .opacity(canPurge ? 1 : 0).disabled(!canPurge)
            Button(action: restore) { Text("Restore").font(Theme.Text.row).foregroundStyle(Theme.cipher).padding(Theme.Space.sm) }
                .buttonStyle(.plain).help("Restore “\(item.name)”")
        }
        .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.md)
        .contentShape(Rectangle())
        .onTapGesture(perform: open)
    }
}

// MARK: Duplicates

/// Files that exist more than once with identical content, anywhere in Files (`DuplicatesScreen`):
/// per group one copy is kept and the others are deleted in one change. On the Mac a list of
/// groups beside the selected group; on the phone a card per group.
struct FileDuplicatesScreen: View {
    enum Load { case loading, loaded(DuplicateFilesPage), failed(String) }

    let model: KeepModel
    @State private var handle: DuplicatesHandle?
    @State private var load: Load = .loading
    @State private var watcher: LibraryWatcher?
    @State private var keepers: [String: [String]] = [:]
    @State private var collapsed: Set<String> = []
    @State private var selected: String?
    @FocusState private var focused: Bool

    var body: some View {
        let groups = shownGroups
        Screen {
            Header(title: "Duplicates", subtitle: headline(groups)) { EmptyView() }
        } content: {
            switch load {
            case .loading: Color.clear
            case .failed(let error): MessageState(text: error)
            case .loaded(let page):
                if groups.isEmpty && !page.hasMore {
                    MessageState(symbol: "square.on.square", text: "No duplicates")
                } else {
                    content(groups, hasMore: page.hasMore)
                }
            }
        }
        .task { await open() }
    }

    private var page: DuplicateFilesPage? {
        if case .loaded(let page) = load { page } else { nil }
    }

    private var shownGroups: [DuplicateFilesInfo] {
        guard let page else { return [] }
        return collapsed.isEmpty ? page.groups : page.groups.filter { !collapsed.contains($0.hash) }
    }

    private func headline(_ groups: [DuplicateFilesInfo]) -> String? {
        guard let page, !groups.isEmpty else { return nil }
        let count = max(Int(page.total) - collapsed.count, groups.count)
        let bytes = groups.reduce(Int64(0)) { $0 + $1.size * Int64($1.paths.count - 1) }
        return "\(count) \(count == 1 ? "group" : "groups") · \(formatBytes(bytes))\(page.hasMore ? "+" : "") to free"
    }

    @ViewBuilder
    private func content(_ groups: [DuplicateFilesInfo], hasMore: Bool) -> some View {
        #if os(macOS)
        let current = groups.first { $0.hash == selected } ?? groups.first
        HStack(spacing: 0) {
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(spacing: 2) {
                        ForEach(groups, id: \.hash) { group in
                            GroupListRow(group: group, selected: group.hash == current?.hash) {
                                selected = group.hash
                                focused = true
                            }
                            .id(group.hash)
                        }
                        if hasMore { PillButton(label: "Load more", kind: .tertiary) { more() }.padding(.vertical, Theme.Space.md) }
                    }
                    .padding(Theme.Space.sm)
                }
                .onChange(of: selected) { _, hash in
                    if let hash { proxy.scrollTo(hash) }
                }
            }
            .frame(width: 280)
            Theme.hairline.frame(width: 1).padding(.top, Theme.headerHeight)
            ScrollView {
                if let current {
                    GroupDetail(model: model, group: current, keeper: keeper(of: current), choose: { choose($0, in: current) }, deleteOthers: { deleteOthers(current, groups: groups) })
                        .pageBox()
                }
            }
            .frame(maxWidth: .infinity)
        }
        .focusable()
        .focused($focused)
        .focusEffectDisabled()
        .onAppear { focused = true }
        .onKeyPress(keys: [.upArrow, .downArrow, .leftArrow, .rightArrow, .delete, .deleteForward]) { press in
            guard let current else { return .ignored }
            switch press.key {
            case .upArrow, .downArrow:
                guard let i = groups.firstIndex(where: { $0.hash == current.hash }) else { return .ignored }
                let next = press.key == .upArrow ? i - 1 : i + 1
                if groups.indices.contains(next) { selected = groups[next].hash }
            case .leftArrow, .rightArrow:
                guard let i = current.paths.firstIndex(of: keeper(of: current)) else { return .ignored }
                let next = press.key == .leftArrow ? i - 1 : i + 1
                if current.paths.indices.contains(next) { choose(current.paths[next], in: current) }
            default:
                deleteOthers(current, groups: groups)
            }
            return .handled
        }
        #else
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(groups, id: \.hash) { group in
                    GroupDetail(model: model, group: group, keeper: keeper(of: group), choose: { choose($0, in: group) }, deleteOthers: { deleteOthers(group, groups: groups) })
                        .transition(Motion.transition(.opacity.combined(with: .move(edge: .top))))
                }
                if hasMore { PillButton(label: "Load more", kind: .tertiary) { more() }.frame(maxWidth: .infinity) }
            }
            .pageBox()
        }
        #endif
    }

    private func keeper(of group: DuplicateFilesInfo) -> [String] {
        if let chosen = keepers[group.hash], group.paths.contains(chosen) { return chosen }
        return group.paths.first ?? []
    }

    private func choose(_ path: [String], in group: DuplicateFilesInfo) {
        keepers[group.hash] = path
    }

    private func deleteOthers(_ group: DuplicateFilesInfo, groups: [DuplicateFilesInfo]) {
        guard let app = model.app else { return }
        let keep = keeper(of: group)
        let others = group.paths.filter { $0 != keep }
        guard !others.isEmpty else { return }
        var order: [[String]] = []
        var names: [[String]: [String]] = [:]
        for path in others {
            let parent = ["Files"] + path.dropLast()
            if names[parent] == nil { order.append(parent) }
            names[parent, default: []].append(path.last ?? "")
        }
        let items = order.map { ItemsIn(parent: $0, names: names[$0] ?? []) }
        if let i = groups.firstIndex(where: { $0.hash == group.hash }) {
            selected = groups.indices.contains(i + 1) ? groups[i + 1].hash : i > 0 ? groups[i - 1].hash : nil
        }
        let hash = group.hash
        let name = keep.last ?? ""
        withAnimation(.easeOut(duration: 0.2)) { _ = collapsed.insert(hash) }
        Task {
            do {
                let undo = try await app.deleteItems(groups: items)
                model.toastDone("Deleted \(others.count == 1 ? "1 copy" : "\(others.count) copies") of “\(name)”. They're in Lost & found.", undo: undo)
            } catch {
                withAnimation { _ = collapsed.remove(hash) }
                model.toast("Couldn't delete: \(SessionModel.describe(error))")
            }
        }
    }

    private func open() async {
        guard let app = model.app else { return }
        let watcher = LibraryWatcher { [handle = $handle, load = $load, collapsed = $collapsed] in
            Task { @MainActor in
                guard let h = handle.wrappedValue else { return }
                let page = h.page()
                let hashes = Set(page.groups.map(\.hash))
                collapsed.wrappedValue.formIntersection(hashes)
                load.wrappedValue = .loaded(page)
            }
        }
        self.watcher = watcher
        do {
            let handle = try await app.openDuplicates(listener: watcher)
            self.handle = handle
            load = .loaded(handle.page())
        } catch {
            let text = SessionModel.describe(error)
            load = .failed(text.lowercased().contains("network") ? "Couldn't reach the server, and this device has no copy of the vault to look through." : "Couldn't look for duplicates: \(text)")
        }
    }

    private func more() {
        guard let handle else { return }
        Task(priority: .userInitiated) { try? await handle.loadMore() }
    }
}

private func freedLabel(_ group: DuplicateFilesInfo) -> String {
    "\(group.paths.count) copies · frees \(formatBytes(group.size * Int64(group.paths.count - 1)))"
}

#if os(macOS)
private struct GroupListRow: View {
    let group: DuplicateFilesInfo
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: Theme.Space.md) {
                FileIconSquare(symbol: "doc.on.doc")
                VStack(alignment: .leading, spacing: 2) {
                    Text(group.paths.first?.last ?? "").font(Theme.Text.row).lineLimit(1).truncationMode(.middle)
                    Text(freedLabel(group)).font(Theme.Text.caption).foregroundStyle(Theme.inkDim)
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, Theme.Space.sm).padding(.vertical, Theme.Space.xs)
            .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(selected ? Theme.cipherDim : Color.clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}
#endif

/// One group: every copy by its path, the one kept ticked (tap another to keep it instead), and
/// deleting the others.
private struct GroupDetail: View {
    let model: KeepModel
    let group: DuplicateFilesInfo
    let keeper: [String]
    let choose: ([String]) -> Void
    let deleteOthers: () -> Void

    var body: some View {
        let others = group.paths.count - 1
        ItemGroup(keeper.last ?? "", trailing: freedLabel(group)) {
            ForEach(group.paths, id: \.self) { path in
                InteractiveItem(action: { choose(path) }) {
                    CopyRow(path: path, kept: path == keeper)
                }
            }
            HStack(spacing: Theme.Space.sm) {
                PillButton(label: others == 1 ? "Delete 1 other copy" : "Delete \(others) other copies", action: deleteOthers)
                    .help("Keep the ticked copy and delete the others; they stay in History and Lost & found")
                Spacer(minLength: 0)
                Menu {
                    if isPreviewable(keeper.last ?? "") { Button("Open") { Task { await open(keeper) } } }
                    Button("Show in folder") { model.showFolder(["Files"] + keeper.dropLast()) }
                } label: {
                    Image(systemName: "ellipsis").font(.app(size: 15, weight: .semibold)).frame(width: 32, height: 32).contentShape(Rectangle())
                }
                .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
                .foregroundStyle(Theme.inkDim)
                .accessibilityLabel("More")
                .help("More")
            }
            .padding(.vertical, Theme.Space.sm)
        }
    }

    private func open(_ path: [String]) async {
        guard let app = model.app, let name = path.last else { return }
        let hash = group.hash
        let ticket = WorkTicket()
        do {
            let file = try await model.session.runWithProgress(title: "Opening “\(name)”") { run in
                _ = TicketProgress(run, ticket: ticket, files: [(name, 0)])
                return try await app.prepareFile(hash: hash, name: name, ticket: ticket)
            }
            guard let file else { ticket.cancel(); return }
            QuickLook.shared.preview(file)
        } catch {
            let text = SessionModel.describe(error)
            model.toast(text.lowercased().contains("network") ? "Not available offline — files you've opened while connected are kept on this device." : "Couldn't open the file: \(text)")
        }
    }
}

private struct CopyRow: View {
    let path: [String]
    let kept: Bool

    var body: some View {
        HStack(spacing: Theme.Space.sm) {
            Image(systemName: kept ? "checkmark.circle.fill" : "circle")
                .font(.app(size: 17)).foregroundStyle(kept ? Theme.cipher : Theme.inkFaint)
            Text(path.joined(separator: "/")).font(Theme.Text.row).foregroundStyle(kept ? Color.primary : Theme.inkDim)
                .frame(maxWidth: .infinity, alignment: .leading)
            if kept {
                Text("Keep").font(Theme.Text.caption.weight(.medium)).foregroundStyle(Theme.cipher)
                    .padding(.horizontal, Theme.Space.sm).padding(.vertical, 2)
                    .background(Capsule().fill(Theme.cipherDim))
            }
        }
        .padding(.vertical, Theme.Space.sm)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(kept ? .isSelected : [])
    }
}

// MARK: a file's versions

/// Every past version of one file (`FileHistoryScreen`): tap one to download or restore it.
struct FileVersionsScreen: View {
    enum Load: Equatable { case loading, loaded([FileVersionInfo]), failed(String) }

    let model: KeepModel
    let path: [String]
    @State private var load: Load = .loading

    var body: some View {
        Screen(floating: false) {
            Header(title: path.last ?? "", back: { model.pop() }) { EmptyView() }
        } content: {
            VStack(alignment: .leading, spacing: 0) {
                Text("Version history").font(Theme.Text.data).foregroundStyle(Theme.inkDim).padding(.horizontal, Theme.Space.lg).padding(.bottom, Theme.Space.md)
                switch load {
                case .loading: Color.clear
                case .failed(let error): MessageState(text: error)
                case .loaded(let versions) where versions.isEmpty: MessageState(text: "No history found for this file")
                case .loaded(let versions):
                    List {
                        ForEach(Array(versions.enumerated()), id: \.element.seq) { index, version in
                            let current = index == 0 && version.hash != nil
                            VersionRow(version: version, current: current)
                                .contentShape(Rectangle())
                                .onTapGesture { Task { await actions(version, current: current) } }
                                .listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
                        }
                    }
                    .listStyle(.plain).scrollContentBackground(.hidden)
                }
            }
        }
        .task(id: model.session.pending) { await read() }
    }

    private func read() async {
        guard let app = model.app else { return }
        let ticket = WorkTicket()
        let path = path
        do {
            let versions = try await withTaskCancellationHandler {
                try await app.fileVersions(path: path, ticket: ticket)
            } onCancel: { ticket.cancel() }
            load = .loaded(versions)
        } catch {
            if !Task.isCancelled { load = .failed(SessionModel.describe(error)) }
        }
    }

    private func actions(_ version: FileVersionInfo, current: Bool) async {
        guard let app = model.app, let hash = version.hash, let name = path.last, !version.purged else { return }
        var choices = [SheetAction(key: "download", label: "Download this version", symbol: "arrow.down.to.line")]
        if !current { choices.append(SheetAction(key: "restore", label: "Restore this version", symbol: "clock.arrow.circlepath")) }
        guard let choice = await model.session.chooseAction(choices) else { return }
        switch choice {
        case "download":
            do {
                let saved = try await app.downloadFile(hash: hash, name: name, ticket: WorkTicket())
                model.toast("Saved to \(saved)")
            } catch {
                model.toast("Couldn't download: \(SessionModel.describe(error))")
            }
        case "restore":
            let (path, seq) = (path, version.seq)
            do {
                try await app.restoreFileVersion(path: path, seq: seq)
                model.toast("Restored")
                model.pop()
            } catch {
                model.toast("Couldn't restore: \(SessionModel.describe(error))")
            }
        default: break
        }
    }
}

private struct VersionRow: View {
    let version: FileVersionInfo
    let current: Bool

    var body: some View {
        HStack(spacing: Theme.Space.md) {
            FileIconSquare(symbol: "clock")
            VStack(alignment: .leading, spacing: 2) {
                Text(formatTimestamp(version.ts)).font(Theme.Text.row)
                Text(version.purged ? "Permanently deleted" : current ? "Current version" : formatBytes(version.size.map(Int64.init))).font(Theme.Text.data).foregroundStyle(current && !version.purged ? Theme.cipher : Theme.inkDim)
            }
            Spacer(minLength: Theme.Space.sm)
            ChangeBadge(kind: version.kind)
        }
        .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.md)
    }
}
