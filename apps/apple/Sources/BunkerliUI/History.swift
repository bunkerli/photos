#if os(macOS)
import AppKit
#else
import UIKit
#endif
import BunkerliKit
#if os(macOS)
import Quartz
#endif
import SwiftUI

/// What is open over the History list (`HistoryScreen`, `CommitDetailScreen`, `CompareVersionsScreen`,
/// `VersionBrowseScreen`).
private enum HistoryRoute: Hashable {
    case commit(CommitInfo, isCurrent: Bool)
    case compare(older: CommitInfo, newer: CommitInfo, newerIsCurrent: Bool)
    case browse(CommitInfo, isCurrent: Bool, path: [String])
}

private func changeLabel(_ n: UInt64) -> String { n == 1 ? "1 change" : "\(n) changes" }

public struct ChangeBadge: View {
    public let kind: String

    public init(kind: String) { self.kind = kind }

    public var body: some View {
        let color: Color = kind == "added" ? Theme.cipher : kind == "removed" ? Theme.alert : Theme.inkDim
        Text(kind).font(.app(size: 11)).foregroundStyle(color)
            .padding(.horizontal, 8).padding(.vertical, 2)
            .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(color.opacity(0.14)))
    }
}

private struct HistoryIncludesHidden: EnvironmentKey {
    static let defaultValue = true
}

extension EnvironmentValues {
    /// Whether History shows the Hidden library's changes now; without, a thumbnail whose photo is
    /// in Hidden now is not loaded.
    var historyIncludesHidden: Bool {
        get { self[HistoryIncludesHidden.self] }
        set { self[HistoryIncludesHidden.self] = newValue }
    }
}

/// A version's thumbnail by content hash: `size` square, or filling a grid cell when nil.
private struct VersionThumbnail: View {
    let model: SessionModel
    let hash: String?
    var size: CGFloat? = 40
    @Environment(\.historyIncludesHidden) private var includeHidden
    @State private var image: CGImage?
    nonisolated static let decoded = DecodedThumbnails()

    var body: some View {
        RoundedRectangle(cornerRadius: 6).fill(Theme.sunken)
            .frame(width: size, height: size)
            .aspectRatio(1, contentMode: .fit)
            .overlay { if let image { Image(decorative: image, scale: 1).resizable().scaledToFill() } }
            .clipShape(RoundedRectangle(cornerRadius: 6))
            .task(id: "\(hash ?? "")\(includeHidden)") {
                image = nil
                guard let app = model.core, let hash else { return }
                let includeHidden = includeHidden
                let path = try? await app.versionThumbnail(hash: hash, includeHidden: includeHidden)
                guard let path, !Task.isCancelled else { return }
                let decoded = await withCheckedContinuation { done in Self.decoded.decode(hash: hash, path: path, maxPixel: 256) { done.resume(returning: $0) } }
                if !Task.isCancelled { image = decoded }
            }
    }
}

/// What a version did, as an icon in a tinted square (Keep's rows).
private struct EventIcon: View {
    let kind: String

    private var symbol: String {
        switch kind {
        case "added": "plus"
        case "imported": "square.and.arrow.down"
        case "backed_up": "arrow.up.circle"
        case "renamed": "pencil"
        case "moved": "arrow.right"
        case "edited": "doc.text"
        case "deleted": "trash"
        case "restored": "arrow.counterclockwise"
        case "album_added", "album_removed", "album_created", "album_deleted": "rectangle.stack"
        default: "clock"
        }
    }

    private var tint: Color {
        switch kind {
        case "added", "imported", "backed_up", "album_added", "album_created": Theme.cipher
        case "deleted", "album_removed", "album_deleted": Theme.alert
        default: Theme.inkDim
        }
    }

    var body: some View {
        Image(systemName: symbol).font(.app(size: 13, weight: .medium)).foregroundStyle(tint)
            .frame(width: 30, height: 30)
            .background(RoundedRectangle(cornerRadius: 8).fill(tint == Theme.inkDim ? Theme.hairline : tint.opacity(0.14)))
            .accessibilityHidden(true)
    }
}

/// Up to four of a version's photos, then "+N" for the rest: at the end of Photos' rows, before
/// the chevron. Never squeezed; the title wraps instead.
private struct ThumbnailStrip: View {
    let model: SessionModel
    let hashes: [String]
    let items: UInt64
    private let side: CGFloat = 36

    var body: some View {
        HStack(spacing: 4) {
            ForEach(hashes, id: \.self) { VersionThumbnail(model: model, hash: $0, size: side) }
            if items > UInt64(hashes.count) {
                Text("+\(items - UInt64(hashes.count))").font(.app(size: 11, weight: .semibold)).foregroundStyle(Theme.inkDim)
                    .lineLimit(1).minimumScaleFactor(0.7)
                    .frame(width: side, height: side)
                    .background(RoundedRectangle(cornerRadius: 6).fill(Theme.hairline))
            }
        }
        .fixedSize()
    }
}

public struct ChangeRow: View {
    public let model: SessionModel
    public let change: VersionChangeInfo
    public var showThumbnail = false
    public var onTap: (() -> Void)? = nil
    /// The side margin; none in an `ItemGroup`, which gives its rows their own.
    public var inset: CGFloat = 16
    @State private var hover = false

    private var purged: Bool { (change.new ?? change.old)?.purged == true }

    public var body: some View {
        HStack(spacing: 12) {
            if showThumbnail, let hash = change.thumbnail { VersionThumbnail(model: model, hash: hash) }
            VStack(alignment: .leading, spacing: 2) {
                Text(change.shownPath).font(.app(size: 14)).lineLimit(1).truncationMode(.tail).foregroundStyle(purged ? Theme.inkDim : Color.primary)
                if purged { Text("Permanently deleted").font(.app(size: 12)).foregroundStyle(Theme.inkFaint) }
            }
            Spacer(minLength: 8)
            ChangeBadge(kind: change.kind)
        }
        .padding(.horizontal, inset).padding(.vertical, 8)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(hover && onTap != nil ? Theme.hairline : Color.clear)
        .contentShape(Rectangle())
        .onHover { hover = $0 }
        .onTapGesture { onTap?() }
    }
}

private struct Message: View {
    let text: String
    var color: Color = Theme.inkDim
    var body: some View {
        Text(text).multilineTextAlignment(.center).foregroundStyle(color).font(.app(size: 14)).padding(32)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

private struct Empty: View {
    let label: String
    var body: some View { Text(label).foregroundStyle(Theme.inkFaint).font(.app(size: 14)).frame(maxWidth: .infinity, maxHeight: .infinity) }
}

private struct Footer<Content: View>: View {
    @ViewBuilder var content: () -> Content
    var body: some View {
        HStack(spacing: 8) { Spacer(); content() }
            .padding(.horizontal, 16).padding(.vertical, 12)
    }
}

/// The commits that changed something the app shows, newest first (`HistoryScreen`). With
/// `revealHidden` (Photos), what happened in the Hidden library is left out until the ⋯ menu's
/// "Show hidden changes" passes it.
public struct HistoryScreen: View {
    public let model: SessionModel
    public var revealHidden: (() async -> Bool)? = nil
    @State private var stack: [HistoryRoute] = []
    @State private var escape: EscapeHandler?
    @State private var showHidden = false

    public init(model: SessionModel, revealHidden: (() async -> Bool)? = nil) {
        self.model = model
        self.revealHidden = revealHidden
    }

    private var includeHidden: Bool { revealHidden == nil || showHidden }

    public var body: some View {
        routed
            .environment(\.historyIncludesHidden, includeHidden)
            .onAppear {
                let handler = EscapeHandler { [stack = $stack] in
                    guard !stack.wrappedValue.isEmpty else { return false }
                    _ = stack.wrappedValue.popLast()
                    return true
                }
                escape = handler
                model.escapeHandlers.append(handler)
            }
            .onDisappear {
                if let escape { model.escapeHandlers.removeAll { $0 === escape } }
            }
    }

    @ViewBuilder
    private var routed: some View {
        if let route = stack.last {
            switch route {
            case .commit(let commit, let isCurrent):
                CommitDetail(model: model, commit: commit, isCurrent: isCurrent, includeHidden: includeHidden, push: { stack.append($0) }, pop: pop, popToRoot: { stack = [] })
            case .compare(let older, let newer, let newerIsCurrent):
                CompareVersions(model: model, older: older, newer: newer, newerIsCurrent: newerIsCurrent, includeHidden: includeHidden, push: { stack.append($0) }, pop: pop)
            case .browse(let commit, let isCurrent, let path):
                VersionBrowse(model: model, commit: commit, isCurrent: isCurrent, path: path, includeHidden: includeHidden, push: { stack.append($0) }, pop: pop)
            }
        } else {
            HistoryList(model: model, includeHidden: includeHidden, toggleHidden: revealHidden.map { reveal in { Task { await toggleHidden(reveal) } } }, push: { stack.append($0) })
        }
    }

    private func pop() { _ = stack.popLast() }

    private func toggleHidden(_ reveal: () async -> Bool) async {
        if showHidden { showHidden = false } else if await reveal() { showHidden = true }
    }
}

private struct HistoryList: View {
    let model: SessionModel
    let includeHidden: Bool
    let toggleHidden: (() -> Void)?
    let push: (HistoryRoute) -> Void
    @State private var page: HistoryPageInfo?
    @State private var commits: [CommitInfo] = []
    @State private var error: String?
    @State private var comparing = false
    @State private var picked: [CommitInfo] = []
    @State private var caughtUp = false
    @Environment(\.catchUp) private var catchUp

    var body: some View {
        Screen {
            Header(title: comparing ? "Pick two versions" : "History", showsMenu: !comparing && !menuActions.isEmpty) {
                if comparing {
                    Button("Cancel") { comparing = false; picked = [] }
                }
            } menu: {
                ForEach(menuActions) { action in
                    if action.separatorBefore { Divider() }
                    Button {
                        switch action.key {
                        case "compare":
                            comparing = true
                            picked = []
                        default:
                            toggleHidden?()
                        }
                    } label: { Label(action.label, systemImage: action.symbol) }
                }
            }
        } content: {
            content
        }
        .safeAreaInset(edge: .bottom) {
            if comparing {
                Footer {
                    PillButton(label: picked.count == 2 ? "Compare" : "Pick \(2 - picked.count) more", enabled: picked.count == 2) { compare() }
                }
            }
        }
        .task(id: includeHidden) { picked = []; await load(more: false) }
        .task { await catchUp() }
        .refreshes(.history, on: model.core) { await load(more: false) }
    }

    /// The ⋯ menu: comparing two versions (once there are two), and showing or hiding the
    /// changes made in Hidden.
    private var menuActions: [SheetAction] {
        var out: [SheetAction] = []
        if commits.count >= 2 { out.append(SheetAction(key: "compare", label: "Compare versions", symbol: "arrow.left.arrow.right")) }
        if toggleHidden != nil {
            out.append(SheetAction(key: "hidden", label: includeHidden ? "Hide hidden changes" : "Show hidden changes", symbol: includeHidden ? "eye.slash" : "eye", separatorBefore: !out.isEmpty))
        }
        return out
    }

    @ViewBuilder
    private var content: some View {
        if commits.isEmpty {
            if let error { Message(text: "Couldn't load history: \(error)") }
            else if page == nil { Color.clear }
            else if !caughtUp && (page?.covered ?? 0) == 0 { LoadingState(title: "Building history", fraction: buildFraction) }
            else { Empty(label: (page?.covered ?? 0) > 0 || (page?.total ?? 0) == 0 ? "No commits yet" : "History isn't ready yet") }
        } else {
            ScrollView {
                LazyVStack(spacing: Theme.Space.lg) {
                    ForEach(days, id: \.label) { day in
                        ItemGroup(day.label) {
                            ForEach(day.commits, id: \.self) { commit in row(commit) }
                        }
                    }
                    if let next = page?.nextCursor {
                        ProgressView().controlSize(.small).frame(maxWidth: .infinity).padding(.vertical, 20)
                            .task(id: next) { await load(more: true) }
                    } else { Color.clear.frame(height: 12) }
                }
                .pageBox()
            }
        }
    }

    private var buildFraction: Double? {
        if case .catchingUp(let fraction) = catchUp { fraction } else { nil }
    }

    /// The loaded versions under their day headings, in order (the core names each one's day).
    private var days: [(label: String, commits: [CommitInfo])] {
        var out: [(label: String, commits: [CommitInfo])] = []
        for commit in commits {
            if out.last?.label == commit.day { out[out.count - 1].commits.append(commit) } else { out.append((commit.day, [commit])) }
        }
        return out
    }

    private var photos: Bool { AppIdentity.current.kind == .photos }

    private func row(_ commit: CommitInfo) -> some View {
        let isCurrent = commit.rootHash == page?.headRoot
        let pickedNow = picked.contains(commit)
        return InteractiveItem {
            if comparing { toggle(commit) } else { push(.commit(commit, isCurrent: isCurrent)) }
        } content: {
            HStack(spacing: 12) {
                if !photos { EventIcon(kind: commit.kind) }
                VStack(alignment: .leading, spacing: 4) {
                    Text(commit.title.isEmpty ? changeLabel(commit.changes) : commit.title).font(.app(size: 14))
                    Text(isCurrent ? "\(commit.time) · Current version" : commit.time)
                        .font(.app(size: 12)).foregroundStyle(isCurrent ? Theme.cipher : Theme.inkDim)
                }
                Spacer(minLength: 12)
                if photos, !commit.thumbnails.isEmpty { ThumbnailStrip(model: model, hashes: commit.thumbnails, items: commit.items) }
                if comparing {
                    Circle().strokeBorder(pickedNow ? Theme.cipher : Theme.hairlineStrong).background(Circle().fill(pickedNow ? Theme.cipher : .clear))
                        .frame(width: 22, height: 22)
                        .overlay { if pickedNow { Image(systemName: "checkmark").font(.app(size: 11, weight: .bold)).foregroundStyle(.white) } }
                } else {
                    Image(systemName: "chevron.right").font(.app(size: 12)).foregroundStyle(Theme.inkFaint)
                }
            }
            .padding(.vertical, 12)
        }
    }

    private func toggle(_ commit: CommitInfo) {
        if let i = picked.firstIndex(of: commit) { picked.remove(at: i); return }
        if picked.count == 2 { picked.removeFirst() }
        picked.append(commit)
    }

    private func compare() {
        let pair = picked.sorted { $0.seq < $1.seq }
        push(.compare(older: pair[0], newer: pair[1], newerIsCurrent: pair[1].rootHash == page?.headRoot))
    }

    private func load(more: Bool) async {
        guard let app = model.core else { return }
        let cursor = more ? page?.nextCursor : nil
        let limit: UInt32 = 30
        do {
            let includeHidden = includeHidden
            let next = try await app.historyPage(cursor: cursor, limit: limit, includeHidden: includeHidden)
            guard !more || page?.nextCursor == cursor else { return }
            page = next
            commits = more ? commits + next.commits : next.commits
            error = nil
        } catch { self.error = SessionModel.describe(error) }
    }

    private func catchUp() async {
        guard let app = model.core else { return }
        _ = await app.historyCatchUp()
        guard !Task.isCancelled else { return }
        await load(more: false)
        caughtUp = true
    }
}

private struct CommitDetail: View {
    let model: SessionModel
    let commit: CommitInfo
    let isCurrent: Bool
    let includeHidden: Bool
    let push: (HistoryRoute) -> Void
    let pop: () -> Void
    let popToRoot: () -> Void
    @State private var groups: [EventGroupInfo]?
    @State private var error: String?
    @State private var restoring = false

    private var photos: Bool { AppIdentity.current.kind == .photos }

    var body: some View {
        Screen {
            Header(title: commit.title.isEmpty ? formatShortDateTime(commit.ts) : commit.title, crumbs: ["History", formatShortDateTime(commit.ts)], onCrumb: { _ in pop() }) { EmptyView() }
        } content: {
            content
        }
        .safeAreaInset(edge: .bottom) {
            Footer {
                if !isCurrent {
                    PillButton(label: restoring ? "Restoring…" : "Restore this version", kind: .destructive, enabled: !restoring) { Task { await restore() } }
                    PillButton(label: "Compare with now", kind: .secondary) { Task { await compareWithNow() } }
                }
                PillButton(label: "Browse files") { push(.browse(commit, isCurrent: isCurrent, path: [AppIdentity.current.folder])) }
            }
        }
        .task(id: "\(commit.rootHash)\(includeHidden)") { await load() }
    }

    @ViewBuilder
    private var content: some View {
        if let error, groups == nil {
            Message(text: error)
        } else if let groups {
            VStack(spacing: 0) {
                if groups.isEmpty {
                    Empty(label: commit.parentHash == nil ? "Vault created here" : "No file changes in this commit")
                } else {
                    ScrollView {
                        VStack(alignment: .leading, spacing: Theme.Space.lg) {
                            if isCurrent { Text("This is the current version").font(.app(size: 12, design: .monospaced)).foregroundStyle(Theme.cipher) }
                            if let error { Text(error).foregroundStyle(Theme.alert).font(.app(size: 14)) }
                            ForEach(Array(groups.enumerated()), id: \.offset) { _, group in section(group) }
                        }
                        .pageBox()
                    }
                }
            }
        } else {
            Color.clear
        }
    }

    /// One event: its sentence over its photos (Photos) or its files (Keep).
    @ViewBuilder
    private func section(_ group: EventGroupInfo) -> some View {
        if photos {
            ItemGroup(group.title, trailing: "\(group.changes.count)") {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 72), spacing: 3)], spacing: 3) {
                    ForEach(Array(group.changes.enumerated()), id: \.offset) { _, change in VersionThumbnail(model: model, hash: change.thumbnail, size: nil) }
                }
                .padding(.vertical, 8)
            }
        } else {
            ItemGroup(group.title) {
                ForEach(Array(group.changes.enumerated()), id: \.offset) { _, change in
                    ChangeRow(model: model, change: change, showThumbnail: true, inset: 0)
                }
            }
        }
    }

    private func load() async {
        guard let app = model.core else { return }
        let (root, parent, note, includeHidden) = (commit.rootHash, commit.parentHash, commit.note, includeHidden)
        do { groups = try await app.commitEvents(rootHash: root, parentHash: parent, note: note, includeHidden: includeHidden) }
        catch { self.error = SessionModel.describe(error) }
    }

    private func restore() async {
        guard let app = model.core else { return }
        let pending = app.unsyncedChangeCount()
        let message = pending > 0
            ? "Everything in \(AppIdentity.current.folder) will revert to how it looked at this point. You have \(pending) unsynced change\(pending == 1 ? "" : "s") — they'll be applied on top of the restored version once they sync."
            : "Everything in \(AppIdentity.current.folder) will revert to how it looked at this point. This doesn't erase history — you can always undo by restoring the current version again."
        guard await model.confirm(title: "Restore this version?", message: message, confirmLabel: "Restore", destructive: true) else { return }
        restoring = true
        let (root, ts) = (commit.rootHash, commit.ts)
        do {
            try await app.restoreVersion(root: root, ts: ts)
            popToRoot()
        } catch {
            restoring = false
            self.error = "Restore failed: \(SessionModel.describe(error))"
        }
    }

    private func compareWithNow() async {
        guard let app = model.core else { return }
        do {
            guard let head = try await app.headCommit() else { return }
            push(.compare(older: commit, newer: head, newerIsCurrent: true))
        } catch { self.error = "Couldn't load the current version: \(SessionModel.describe(error))" }
    }
}

private struct CompareVersions: View {
    let model: SessionModel
    let older: CommitInfo
    let newer: CommitInfo
    let newerIsCurrent: Bool
    let includeHidden: Bool
    let push: (HistoryRoute) -> Void
    let pop: () -> Void
    @State private var changes: [VersionChangeInfo]?
    @State private var error: String?

    private var newerLabel: String { newerIsCurrent ? "now" : formatTimestamp(newer.ts) }

    var body: some View {
        Screen {
            Header(title: "Compare", back: pop) { EmptyView() }
        } content: {
            content
        }
        .task(id: "\(older.rootHash)\(newer.rootHash)\(includeHidden)") { await load() }
    }

    @ViewBuilder
    private var content: some View {
        if let error { Message(text: error) }
        else if let changes {
            if changes.isEmpty { Empty(label: "No differences between these versions") }
            else {
                let summary = ["added", "removed", "modified"].compactMap { kind -> String? in
                    let n = changes.filter { $0.kind == kind }.count
                    return n > 0 ? "\(n) \(kind)" : nil
                }.joined(separator: " · ")
                ScrollView {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("\(formatTimestamp(older.ts)) → \(newerLabel)").font(.app(size: 12, design: .monospaced)).padding(.horizontal, 16)
                        Text(summary).font(.app(size: 14)).foregroundStyle(Theme.inkDim).padding(.horizontal, 16).padding(.bottom, 4)
                        LazyVStack(spacing: 0) {
                            ForEach(Array(changes.enumerated()), id: \.offset) { i, change in
                                ChangeRow(model: model, change: change, onTap: { Task { await actions(change) } })
                                Rectangle().fill(Theme.hairline).frame(height: 1).padding(.leading, 16)
                            }
                        }
                    }
                    .padding(.vertical, 12)
                }
            }
        } else { Color.clear }
    }

    private func load() async {
        guard let app = model.core else { return }
        let (a, b, includeHidden) = (older.rootHash, newer.rootHash, includeHidden)
        do { changes = try await app.compareVersions(olderRoot: a, newerRoot: b, includeHidden: includeHidden) }
        catch { self.error = "Couldn't compare: \(SessionModel.describe(error))" }
    }

    private func actions(_ change: VersionChangeInfo) async {
        var options: [SheetAction] = []
        func opens(_ e: VersionEntryInfo?) -> Bool { e != nil && e?.isDir == false && e?.purged == false && isPreviewable(e!.name) }
        if opens(change.old) { options.append(SheetAction(key: "open-old", label: "Open older version", symbol: "doc")) }
        if opens(change.new) { options.append(SheetAction(key: "open-new", label: newerIsCurrent ? "Open current version" : "Open newer version", symbol: "doc")) }
        if change.old != nil { options.append(SheetAction(key: "show-old", label: "Show in older version", symbol: "folder")) }
        if change.new != nil { options.append(SheetAction(key: "show-new", label: newerIsCurrent ? "Show in current version" : "Show in newer version", symbol: "folder")) }
        guard let choice = await model.chooseAction(options) else { return }
        let path = change.path.split(separator: "/").map(String.init)
        func folder(_ e: VersionEntryInfo) -> [String] { e.isDir ? path : Array(path.dropLast()) }
        switch choice {
        case "open-old": await model.openVersionFile(change.old!)
        case "open-new": await model.openVersionFile(change.new!)
        case "show-old": push(.browse(older, isCurrent: false, path: folder(change.old!)))
        case "show-new": push(.browse(newer, isCurrent: newerIsCurrent, path: folder(change.new!)))
        default: break
        }
    }
}

private struct VersionBrowse: View {
    let model: SessionModel
    let commit: CommitInfo
    let isCurrent: Bool
    let path: [String]
    let includeHidden: Bool
    let push: (HistoryRoute) -> Void
    let pop: () -> Void
    @State private var entries: [VersionEntryInfo]?
    @State private var missing = false
    @State private var error: String?

    private var shown: [String] { Array(path.dropFirst(1)) }

    var body: some View {
        Screen {
            Header(title: shown.last ?? AppIdentity.current.folder, back: pop) { EmptyView() }
        } content: {
            content
        }
        .task(id: "\(path)\(includeHidden)") { await load() }
    }

    @ViewBuilder
    private var content: some View {
        if let error { Message(text: error) }
        else if let entries {
            if missing { Message(text: "This folder didn't exist in this version.", color: Theme.inkFaint) }
            else {
                if entries.isEmpty {
                    Empty(label: "Empty folder")
                } else {
                    ScrollView {
                        VStack(alignment: .leading, spacing: 0) {
                            Text(isCurrent ? "Current version · read-only" : "As of \(formatFullTimestamp(commit.ts)) · read-only")
                                .font(.app(size: 12, design: .monospaced)).foregroundStyle(Theme.cipher).padding(.horizontal, 16).padding(.vertical, 10)
                            LazyVStack(spacing: 0) {
                                ForEach(entries, id: \.name) { entry in
                                    VersionRow(entry: entry, isCurrent: isCurrent, open: { open(entry) }, restore: { Task { await restore(entry) } })
                                    Rectangle().fill(Theme.hairline).frame(height: 1).padding(.leading, 16)
                                }
                            }
                        }
                    }
                }
            }
        } else { Color.clear }
    }

    private func open(_ entry: VersionEntryInfo) {
        if entry.isDir { push(.browse(commit, isCurrent: isCurrent, path: path + [entry.name])) }
        else if !entry.purged, isPreviewable(entry.name) { Task { await model.openVersionFile(entry) } }
    }

    private func load() async {
        guard let app = model.core else { return }
        let (root, path, includeHidden) = (commit.rootHash, path, includeHidden)
        do {
            let listing = try await app.versionListing(root: root, path: path, includeHidden: includeHidden)
            entries = (listing ?? []).filter { !isHiddenItem($0.name, isDir: $0.isDir) }
            missing = listing == nil
        } catch { self.error = "Couldn't read this version: \(SessionModel.describe(error))" }
    }

    private func restore(_ entry: VersionEntryInfo) async {
        guard let app = model.core else { return }
        guard await model.confirm(
            title: "Restore “\(entry.name)”?",
            message: "It goes back to how it was on \(formatFullTimestamp(commit.ts)). If a file with this name is there now, it is replaced by this version; a folder is kept alongside as a copy. Nothing is lost: the current version stays in history.",
            confirmLabel: "Restore"
        ) else { return }
        let (root, parent, name) = (commit.rootHash, path, entry.name)
        do {
            let result = try await app.restoreFromVersion(root: root, parent: parent, name: name)
            model.toast(result == nil ? "“\(name)” is already the same as this version." : result == name ? "Restored “\(name)”." : "Restored as “\(result!)”.")
        } catch { model.toast("Couldn't restore: \(SessionModel.describe(error))") }
    }
}

private struct VersionRow: View {
    let entry: VersionEntryInfo
    let isCurrent: Bool
    let open: () -> Void
    let restore: () -> Void
    @State private var hover = false

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: entry.isDir ? "folder" : "doc").frame(width: 24).foregroundStyle(Theme.inkDim)
            VStack(alignment: .leading, spacing: 2) {
                Text(entry.name).font(.app(size: 14)).lineLimit(1).foregroundStyle(entry.purged ? Theme.inkDim : Color.primary)
                if entry.purged { Text("Permanently deleted").font(.app(size: 12)).foregroundStyle(Theme.inkFaint) }
                else if !entry.isDir, let size = entry.size { Text(formatBytes(size)).font(.app(size: 12)).foregroundStyle(Theme.inkFaint) }
            }
            Spacer()
            if !isCurrent {
                Button(action: restore) { Image(systemName: "clock.arrow.circlepath").font(.app(size: 14)).frame(width: 28, height: 28) }
                    .buttonStyle(.plain).help("Restore").accessibilityLabel("Restore")
            }
        }
        .padding(.horizontal, 16).padding(.vertical, 8)
        .background(hover ? Theme.hairline : .clear).contentShape(Rectangle())
        .onHover { hover = $0 }.onTapGesture(perform: open)
    }
}

public func isPreviewable(_ name: String) -> Bool {
    let ext = (name as NSString).pathExtension.lowercased()
    return !ext.isEmpty && ["jpg", "jpeg", "png", "gif", "heic", "heif", "webp", "avif", "tif", "tiff", "bmp", "mov", "mp4", "m4v", "pdf", "txt", "md", "json", "csv", "rtf", "html", "xml", "mp3", "m4a", "wav", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "pages", "numbers", "key"].contains(ext)
}

public func isHiddenItem(_ name: String, isDir: Bool) -> Bool {
    let generated: Set<String> = [".thumbs", ".live", ".meta", ".faces", ".labels", ".people", ".photos.v1", ".dupes.v1", ".dupes.v2", ".dupes.v3", ".search", ".search.v1", ".faces.v1", ".people.v1", ".settings.json", ".settings"]
    let folders: Set<String> = [".Spotlight-V100", ".Trashes", ".fseventsd", ".TemporaryItems", ".DocumentRevisions-V100"]
    let files: Set<String> = [".DS_Store", "Thumbs.db", "desktop.ini", "Icon\r"]
    return generated.contains(name) || (isDir ? folders.contains(name) : files.contains(name) || name.hasPrefix("._"))
}

#if os(macOS)
/// Quick Look on one file (`QuickLook.preview`).
@MainActor
public final class QuickLook: NSObject, QLPreviewPanelDataSource {
    public static let shared = QuickLook()
    private var url: URL?

    public func preview(_ path: String) {
        url = URL(fileURLWithPath: path)
        guard let panel = QLPreviewPanel.shared() else { return }
        panel.dataSource = self
        panel.reloadData()
        panel.makeKeyAndOrderFront(nil)
    }

    public nonisolated func numberOfPreviewItems(in panel: QLPreviewPanel!) -> Int { 1 }
    public nonisolated func previewPanel(_ panel: QLPreviewPanel!, previewItemAt index: Int) -> (any QLPreviewItem)! { MainActor.assumeIsolated { url as NSURL? } }
}

#else
/// Quick Look on one file: the root view shows `SessionModel.previewFile` in the system's previewer.
@MainActor
public final class QuickLook {
    public static let shared = QuickLook()
    public weak var model: SessionModel?

    public func preview(_ path: String) {
        model?.previewFile = URL(fileURLWithPath: path)
    }
}
#endif

public extension SessionModel {
    func openVersionFile(_ entry: VersionEntryInfo) async {
        guard let app = core else { return }
        let (hash, name) = (entry.hash, entry.name)
        do {
            let path = try await app.prepareVersionFile(hash: hash, name: name)
            QuickLook.shared.preview(path)
        } catch { toast("Couldn't open the file: \(SessionModel.describe(error))") }
    }
}
