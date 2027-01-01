import BunkerliUI
import BunkerliKit
import SwiftUI

/// The three kinds of group, as the core names them (`DuplicateGroupInfo.kind`).
enum DuplicateKind: String, CaseIterable, Identifiable, Sendable {
    case exact, duplicates, similar

    var id: String { rawValue }

    var label: String {
        switch self {
        case .exact: "Exact"
        case .duplicates: "Likely"
        case .similar: "Similar"
        }
    }

    /// Exact and likely duplicates are merged into one photo; similar photos are stacked.
    var merges: Bool { self != .similar }

    var none: String {
        switch self {
        case .exact: "No exact duplicates"
        case .duplicates: "No likely duplicates"
        case .similar: "No similar photos"
        }
    }

    func count(_ totals: DuplicatesTotalsInfo) -> UInt64 {
        switch self {
        case .exact: totals.exact.groups
        case .duplicates: totals.duplicates.groups
        case .similar: totals.similar.groups
        }
    }
}

/// One fact under a photo of a group (`4032×3024`, `3.1 MB`, `HEIC`); `best` when no other photo
/// of the group has a better one.
struct DuplicateFact: Hashable, Sendable {
    let text: String
    let best: Bool
}

/// A group as the screens show it: the core's group, and for each photo (by key) only the facts
/// that differ within the group.
struct DuplicateGroupRow: Identifiable, Sendable {
    let group: DuplicateGroupInfo
    let kind: DuplicateKind
    let facts: [String: [DuplicateFact]]

    var id: String { group.key }

    init(_ group: DuplicateGroupInfo) {
        self.group = group
        kind = DuplicateKind(rawValue: group.kind) ?? .duplicates
        facts = Self.facts(group.members)
    }

    /// What keeping `keeper` and deleting the others frees (nothing for similar photos).
    func freed(keeping keeper: String) -> Int64 {
        guard kind.merges else { return 0 }
        return group.members.reduce(0) { $0 + ($1.photo.key == keeper ? 0 : max($1.photo.size ?? 0, 0)) }
    }

    var title: String {
        let n = group.members.count
        return kind.merges ? "\(n) copies" : "\(n) similar photos"
    }

    private static func facts(_ members: [DuplicateMemberInfo]) -> [String: [DuplicateFact]] {
        let pixels = members.map { m in m.width.flatMap { w in m.height.map { Int64(w) * Int64($0) } } }
        let sizes = members.map { $0.photo.size }
        let formats = members.map { $0.format }
        let showPixels = Set(members.map { m in m.width.flatMap { w in m.height.map { "\(w)×\($0)" } } }).count > 1
        let showSizes = Set(sizes).count > 1
        let showFormats = Set(formats).count > 1
        let mostPixels = pixels.compactMap { $0 }.max()
        let largest = sizes.compactMap { $0 }.max()
        let bestFormat = formats.compactMap { $0 }.min { formatRank($0) < formatRank($1) }
        var out: [String: [DuplicateFact]] = [:]
        for (i, m) in members.enumerated() {
            var line: [DuplicateFact] = []
            if showPixels, let w = m.width, let h = m.height { line.append(DuplicateFact(text: "\(w)×\(h)", best: pixels[i] == mostPixels)) }
            if showSizes, let size = sizes[i] { line.append(DuplicateFact(text: formatBytes(size), best: size == largest)) }
            if showFormats, let format = formats[i], let name = formatName(format) { line.append(DuplicateFact(text: name, best: formatRank(format) == bestFormat.map(formatRank))) }
            out[m.photo.key] = line
        }
        return out
    }
}

private func formatRank(_ format: DuplicatePhotoFormat) -> Int {
    switch format {
    case .raw: 0
    case .heic: 1
    case .avif: 2
    case .tiff: 3
    case .png: 4
    case .jpeg: 5
    case .webp: 6
    case .gif: 7
    case .other: 8
    }
}

private func formatName(_ format: DuplicatePhotoFormat) -> String? {
    switch format {
    case .raw: "RAW"
    case .heic: "HEIC"
    case .avif: "AVIF"
    case .tiff: "TIFF"
    case .png: "PNG"
    case .jpeg: "JPEG"
    case .webp: "WebP"
    case .gif: "GIF"
    case .other: nil
    }
}

/// One finding as the card says it, from the side of the photo kept.
private func keeperFindingText(_ f: DuplicateFindingInfo) -> String {
    switch f.kind {
    case .detailConfirmed: "Full resolution, detail confirmed"
    case .lessCompressed: "Less compressed"
    case .morePixels: f.basis == .unchecked ? "More pixels, not yet checked" : "More pixels"
    case .noExtraDetail: "The larger copy adds no detail"
    case .worseEncode: "Cleaner than the larger copy"
    case .liveClip: "Has the Live Photo"
    }
}

/// One finding from the side of the photo that loses to the one kept.
private func loserFindingText(_ f: DuplicateFindingInfo, member: DuplicateMemberInfo) -> String {
    let megapixels: String = {
        guard let w = member.width, let h = member.height else { return "" }
        let value = Double(w) * Double(h) / 1_000_000
        return " (" + (value < 10 ? value.formatted(.number.precision(.fractionLength(1))) : Int(value.rounded()).formatted()) + " MP)"
    }()
    switch f.kind {
    case .detailConfirmed: return "Resized down" + megapixels
    case .morePixels: return "Fewer pixels" + megapixels + ", not yet checked"
    case .lessCompressed: return "More compressed"
    case .noExtraDetail: return "Larger, but no extra detail"
    case .worseEncode: return "More compressed than the smaller copy"
    case .liveClip: return "No Live Photo"
    }
}

private func markText(_ mark: DuplicateMark) -> String {
    switch mark {
    case .messaging: "from a messaging app"
    case .editor: "saved by an editor"
    case .noCameraData: "no camera details"
    case .extensionMismatch: "extension doesn't match its content"
    }
}

/// Why the core put the first photo first, as the card says it: its two strongest findings, or that
/// the choice is the user's (mixed) or that nothing tells the copies apart. None for identical
/// files and for a photo the user chose over the core's.
func keeperReasonText(_ group: DuplicateGroupInfo) -> String? {
    switch group.verdict {
    case .mixed: "Not clear-cut: larger, but more compressed than another copy"
    case .noClearBest: group.kind == "exact" ? nil : "No clear best: the copies are equivalent"
    case .clear: group.keeperFindings.isEmpty ? nil : group.keeperFindings.prefix(2).map(keeperFindingText).joined(separator: " · ")
    }
}

/// The line under a copy that is not the one kept: why it loses, what explains it.
func loserReasonText(_ member: DuplicateMemberInfo) -> String? {
    let parts = member.findings.map { loserFindingText($0, member: member) } + member.marks.map(markText)
    guard !parts.isEmpty else { return nil }
    let line = parts.joined(separator: " · ")
    return line.prefix(1).uppercased() + line.dropFirst()
}

/// What a merge would give the photo kept (`Adds location, 2 albums`), none when nothing.
func mergeAddsText(_ preview: DuplicateMergePreview) -> String? {
    var parts: [String] = []
    let people = preview.people == 1 ? "1 person" : "\(preview.people) people"
    for field in preview.fields {
        switch field {
        case .date: parts.append("date")
        case .location: parts.append("location")
        case .caption: parts.append("caption")
        case .keywords: parts.append("keywords")
        case .people: parts.append(preview.people > 0 ? people : "people")
        case .camera: parts.append("camera details")
        case .rating: parts.append("rating")
        case .originalName: parts.append("original name")
        case .stack: parts.append("stack")
        }
    }
    if preview.people > 0 && !preview.fields.contains(.people) { parts.append(people) }
    if !preview.albums.isEmpty { parts.append(preview.albums.count == 1 ? "1 album" : "\(preview.albums.count) albums") }
    if preview.favorite { parts.append("favorite") }
    if preview.liveClip { parts.append("live clip") }
    return parts.isEmpty ? nil : "Adds " + parts.joined(separator: ", ")
}

/// What the Duplicates screen reads of the core (`DuplicatesController`): the groups of the
/// library on screen by kind, the header's totals and the scan, read again off the main thread
/// whenever the core says they changed. Also the photo chosen to keep in each group, and the
/// actions on a group.
@MainActor
@Observable
final class DuplicatesModel {
    @ObservationIgnored private weak var model: PhotosModel?
    private(set) var rows: [DuplicateKind: [DuplicateGroupRow]] = [:]
    private(set) var byKey: [String: DuplicateGroupRow] = [:]
    private(set) var totals: DuplicatesTotalsInfo?
    private(set) var status: DuplicatesStatusInfo?
    /// The photo chosen to keep (or the cover) by group key, where it is not the core's first.
    private(set) var keepers: [String: String] = [:]
    /// The kind the screen shows and the Mac's selected group of each: kept here so they survive the
    /// screen being rebuilt (back from Compare).
    var kind: DuplicateKind?
    var selected: [DuplicateKind: String] = [:]
    @ObservationIgnored private var groups: [DuplicateGroupInfo] = []
    @ObservationIgnored private var watching = false
    @ObservationIgnored private var reading = false
    @ObservationIgnored private var again = false

    init(model: PhotosModel) {
        self.model = model
    }

    /// The screen appeared: follow the core's changes, read the index and let the scan start.
    func appear() {
        guard let app = model?.app, !watching else { return }
        watching = true
        app.watchDuplicates(listener: LibraryWatcher { [weak self] in Task { @MainActor in self?.reload() } })
        Task(priority: .userInitiated) {
            try? await app.duplicatesRefresh()
            await app.duplicatesPoke()
        }
        reload()
    }

    func disappear() {
        guard watching else { return }
        watching = false
        model?.app?.unwatchDuplicates()
    }

    /// Reads everything again; changes that arrive meanwhile are read in one more pass.
    func reload() {
        guard let app = model?.app else { return }
        if reading { again = true; return }
        reading = true
        let shown = groups
        Task {
            let read = await Task.detached(priority: .userInitiated) { () -> ([DuplicateGroupInfo], [DuplicateGroupRow]?, DuplicatesTotalsInfo, DuplicatesStatusInfo) in
                let groups = await app.duplicateGroups()
                return (groups, groups == shown ? nil : groups.map(DuplicateGroupRow.init), await app.duplicatesTotals(), await app.duplicatesStatus())
            }.value
            if let rows = read.1 {
                groups = read.0
                self.rows = Dictionary(grouping: rows, by: \.kind)
                byKey = Dictionary(rows.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
                let keys = Set(read.0.map(\.key))
                keepers = keepers.filter { keys.contains($0.key) }
            }
            if totals != read.2 { totals = read.2 }
            status = read.3
            reading = false
            if again {
                again = false
                reload()
            }
        }
    }

    func row(_ key: String) -> DuplicateGroupRow? { byKey[key] }

    func keeper(of row: DuplicateGroupRow) -> String {
        keepers[row.id] ?? row.group.members.first?.photo.key ?? ""
    }

    func choose(_ key: String, in row: DuplicateGroupRow) {
        keepers[row.id] = key == row.group.members.first?.photo.key ? nil : key
    }

    /// Reads the library again and regroups (after a merge, a stack).
    func refresh() async {
        guard let app = model?.app else { return }
        try? await app.duplicatesRefresh()
        reload()
    }

    /// The group leaves the screen at once; the core's regrouping follows.
    private func collapse(_ row: DuplicateGroupRow) {
        withAnimation(.easeOut(duration: 0.2)) { rows[row.kind]?.removeAll { $0.id == row.id } }
        byKey[row.id] = nil
        keepers[row.id] = nil
    }

    /// Merges every exact group into its chosen photo as one batch (one version): the groups leave
    /// the screen at once, then one toast offers Undo for all of them.
    func mergeExact() async {
        guard let model, let app = model.app, let exact = rows[.exact], !exact.isEmpty else { return }
        let choices = exact.map { DuplicateMergeChoice(key: $0.id, keeper: keeper(of: $0)) }
        withAnimation(.easeOut(duration: 0.2)) { rows[.exact] = [] }
        for row in exact { byKey[row.id] = nil }
        let outcome = await model.runEdit("Couldn't merge the duplicates") { try await app.duplicateMergeMany(choices: choices) }
        groups = []
        if let outcome {
            for key in outcome.merged { keepers[key] = nil }
            let n = outcome.merged.count
            var text = n == 1 ? "Merged 1 group" : "Merged \(n) groups"
            if !outcome.failed.isEmpty { text += outcome.failed.count == 1 ? "; 1 couldn't be merged" : "; \(outcome.failed.count) couldn't be merged" }
            model.toast(text, action: outcome.undo.map { token in ToastAction(label: "Undo") { [weak self] in Task { await self?.undoMerge(token) } } })
        }
        await refresh()
    }

    /// Merges the group into `keeper` and deletes the others, then offers Undo.
    func merge(_ row: DuplicateGroupRow, keeping keeper: String) async {
        guard let model, let app = model.app else { return }
        let key = row.id
        guard let outcome = await model.runEdit("Couldn't merge the photos", { try await app.duplicateMerge(key: key, keeper: keeper) }) else { return }
        collapse(row)
        let others = row.group.members.count - 1
        let text = others == 1 ? "Merged and deleted 1 other" : "Merged and deleted \(others) others"
        model.toast(text, action: outcome.undo.map { token in ToastAction(label: "Undo") { [weak self] in Task { await self?.undoMerge(token) } } })
        await refresh()
    }

    private func undoMerge(_ token: String) async {
        guard let model, let app = model.app else { return }
        _ = await model.runEdit("Couldn't undo the merge") { try await app.duplicateMergeUndo(token: token) }
        await refresh()
    }

    /// Stacks the group's photos under `cover`, then offers Undo.
    func stack(_ row: DuplicateGroupRow, cover: String) async {
        guard let model, let app = model.app else { return }
        let keys = row.group.members.map(\.photo.key)
        guard let made = await model.runEdit("Couldn't stack the photos", { try await app.stackPhotos(keys: keys, cover: cover) }) else { return }
        guard made > 0 else {
            model.toast("Couldn't stack the photos.")
            return
        }
        collapse(row)
        model.toast("Stacked \(keys.count) photos", action: ToastAction(label: "Undo") { [weak self] in Task { await self?.unstack(cover) } })
        await refresh()
    }

    private func unstack(_ cover: String) async {
        guard let model, let app = model.app else { return }
        _ = await model.runEdit("Couldn't undo the stack") { try await app.unstack(key: cover) }
        await refresh()
    }

    func keepApart(_ row: DuplicateGroupRow) async {
        guard let model, let app = model.app else { return }
        let key = row.id
        guard await model.runEdit("Couldn't save that", { try await app.duplicateKeepApart(key: key) }) != nil else { return }
        collapse(row)
        reload()
    }
}

/// Photos that look like the same picture: the totals, a filter by kind, and the groups of that
/// kind: on the Mac a list beside the selected group (`DuplicatesListDetail`), on the phone a card
/// per group (`DuplicatePhoneCard`).
struct DuplicatesScreen: View {
    let model: PhotosModel
    private var duplicates: DuplicatesModel { model.duplicates }

    var body: some View {
        Screen(floating: false) {
            Header(title: "Duplicates") { EmptyView() }
        } content: {
            content
        }
        .storageJobNotice(session: model.session, job: .duplicates, text: "New duplicates can't be saved")
        .onAppear { duplicates.appear() }
        .onDisappear { duplicates.disappear() }
        .refreshes(.duplicates, on: model.session.core)
    }

    @ViewBuilder
    private var content: some View {
        if let totals = duplicates.totals, totals.groups > 0 {
            let shown: DuplicateKind = duplicates.kind ?? DuplicateKind.allCases.first(where: { $0.count(totals) > 0 }) ?? .exact
            let rows = duplicates.rows[shown] ?? []
            #if os(macOS)
            VStack(alignment: .leading, spacing: 0) {
                HStack(alignment: .center, spacing: Theme.Space.lg) {
                    DuplicateKindFilter(totals: totals, kind: shown) { duplicates.kind = $0 }
                    if shown == .exact { DuplicateBulkMerge(model: model, totals: totals) }
                    Spacer(minLength: 0)
                    DuplicatesSummary(totals: totals)
                }
                .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.md)
                Theme.hairline.frame(height: 1)
                DuplicatesListDetail(model: model, kind: shown, rows: rows)
            }
            #else
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    VStack(alignment: .leading, spacing: 0) {
                        DuplicatesSummary(totals: totals)
                        DuplicateKindFilter(totals: totals, kind: shown) { duplicates.kind = $0 }
                            .padding(.top, Theme.Space.lg)
                        if shown == .exact {
                            DuplicateBulkMerge(model: model, totals: totals).padding(.top, Theme.Space.sm)
                        }
                    }
                    .padding(.top, Theme.Space.sm).padding(.bottom, Theme.Space.lg)
                    if rows.isEmpty {
                        Text(shown.none).font(Theme.Text.data).foregroundStyle(Theme.inkFaint).padding(.vertical, Theme.Space.lg)
                    }
                    ForEach(rows) { row in
                        DuplicatePhoneCard(model: model, row: row)
                            .transition(.opacity)
                    }
                }
                .padding(.horizontal, Theme.Space.lg).padding(.bottom, Theme.Space.xxxl)
            }
            #endif
        } else if duplicates.status?.loaded == true {
            MessageState(symbol: "square.on.square", text: duplicates.status?.error != nil ? "Couldn't look for duplicates" : "No duplicates")
        } else {
            Color.clear
        }
    }
}

/// `Merge all exact duplicates (310 MB)`: every exact group merged into its chosen photo at once.
struct DuplicateBulkMerge: View {
    let model: PhotosModel
    let totals: DuplicatesTotalsInfo
    @State private var acting = false

    var body: some View {
        if totals.exact.groups > 0 {
            let bytes = totals.exact.bytes > 0 ? " (\(formatBytes(Int64(totals.exact.bytes))))" : ""
            PillButton(label: "Merge all exact duplicates" + bytes, enabled: !acting, fullWidth: isPhone) {
                acting = true
                Task {
                    await model.duplicates.mergeExact()
                    acting = false
                }
            }
            .help("Keep the marked photo of every exact group, give it what the others have, and delete the others")
            .accessibilityIdentifier("duplicates.mergeAll")
        }
    }
}

/// `42 groups · 1.3 GB to free`, and `Checking 1,200 more photos` while the scan has work left.
struct DuplicatesSummary: View {
    let totals: DuplicatesTotalsInfo

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            let groups = totals.groups == 1 ? "1 group" : "\(Int(totals.groups).formatted()) groups"
            Text(totals.bytes > 0 ? "\(groups) · \(formatBytes(Int64(totals.bytes))) to free" : groups)
                .font(Theme.Text.row)
                .accessibilityIdentifier("duplicates.summary")
            if totals.backlog > 0 {
                Text(totals.backlog == 1 ? "Checking 1 more photo" : "Checking \(Int(totals.backlog).formatted()) more photos")
                    .font(Theme.Text.data).foregroundStyle(Theme.inkFaint)
            }
        }
    }
}

/// `Exact 12 · Likely 23 · Similar 7`: which kind of group the screen shows.
struct DuplicateKindFilter: View {
    let totals: DuplicatesTotalsInfo
    let kind: DuplicateKind
    let change: (DuplicateKind) -> Void

    var body: some View {
        FlatSegments(labels: DuplicateKind.allCases.map { "\($0.label) \($0.count(totals))" }, index: DuplicateKind.allCases.firstIndex(of: kind) ?? 0, fill: isPhone) {
            change(DuplicateKind.allCases[$0])
        }
        .fixedSize(horizontal: !isPhone, vertical: true)
    }
}

/// One group: the photo to keep large with its badge and the others beside it, why it is kept and
/// what merging adds, and the group's action with the rest in a `…` menu.
struct DuplicateGroupCard: View {
    let model: PhotosModel
    let row: DuplicateGroupRow
    var keeperSide: CGFloat = 200
    var otherSide: CGFloat = 96
    var onAct: (() -> Void)? = nil

    var body: some View {
        let keeper = model.duplicates.keeper(of: row)
        let freed = row.freed(keeping: keeper)
        ItemGroup(row.title, trailing: freed > 0 ? "frees \(formatBytes(freed))" : nil) {
            DuplicateMembers(model: model, row: row, keeper: keeper, keeperSide: keeperSide, otherSide: otherSide)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.vertical, Theme.Space.md)
            VStack(alignment: .leading, spacing: Theme.Space.sm) {
                DuplicateGroupNotes(model: model, row: row, keeper: keeper)
                DuplicateGroupActions(model: model, row: row, keeper: keeper, onAct: onAct)
            }
            .padding(.vertical, Theme.Space.sm)
        }
    }
}

/// The photo kept large with a Keep (or Cover) badge, the others smaller beside it, wrapping.
/// Tapping another makes it the one kept; tapping the kept one opens it.
struct DuplicateMembers: View {
    let model: PhotosModel
    let row: DuplicateGroupRow
    let keeper: String
    var keeperSide: CGFloat = 200
    var otherSide: CGFloat = 96

    var body: some View {
        let members = row.group.members
        HStack(alignment: .top, spacing: Theme.Space.md) {
            ForEach(Array(members.enumerated()), id: \.element.photo.key) { index, member in
                if member.photo.key == keeper {
                    DuplicateTile(model: model, member: member, facts: row.facts[member.photo.key] ?? [], side: keeperSide, badge: row.kind.merges ? "Keep" : "Cover")
                        .onTapGesture { model.openPhoto(index: index, key: member.photo.key, keys: members.map(\.photo.key)) }
                        .accessibilityLabel(row.kind.merges ? "Photo to keep" : "Cover photo")
                        .accessibilityHint("Opens the photo")
                }
            }
            DuplicateFlow(spacing: Theme.Space.sm) {
                ForEach(members, id: \.photo.key) { member in
                    if member.photo.key != keeper {
                        DuplicateTile(model: model, member: member, facts: row.facts[member.photo.key] ?? [], side: otherSide, badge: nil)
                            .onTapGesture { withAnimation(.easeOut(duration: 0.15)) { model.duplicates.choose(member.photo.key, in: row) } }
                            .accessibilityLabel(row.kind.merges ? "Keep this photo instead" : "Make this the cover")
                            .accessibilityIdentifier("duplicates.other")
                    }
                }
            }
        }
    }
}

/// One photo of a group: its thumbnail and the facts that tell it from the others.
struct DuplicateTile: View {
    let model: PhotosModel
    let member: DuplicateMemberInfo
    let facts: [DuplicateFact]
    let side: CGFloat
    let badge: String?

    var body: some View {
        let photo = member.photo
        VStack(alignment: .leading, spacing: Theme.Space.xs) {
            ThumbView(model: model, key: photo.key, thumbHash: photo.thumb, side: side, turns: photo.quarterTurns)
                .frame(width: side, height: side)
                .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.s))
                .overlay(alignment: .topLeading) {
                    if let badge { DuplicateBadge(text: badge) }
                }
            DuplicateFactsText(facts: facts)
        }
        .frame(width: side, alignment: .leading)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isButton)
    }
}

/// `4032×3024 · 3.1 MB · HEIC`, the best values emphasised.
struct DuplicateFactsText: View {
    let facts: [DuplicateFact]

    var body: some View {
        facts.enumerated().reduce(Text("")) { line, item in
            let fact = Text(item.element.text).foregroundStyle(item.element.best ? Color.primary : Theme.inkFaint).fontWeight(item.element.best ? .semibold : .regular)
            return item.offset == 0 ? line + fact : line + Text(" · ").foregroundStyle(Theme.inkFaint) + fact
        }
        .font(Theme.Text.data)
        .lineLimit(2)
    }
}

private enum MergePreviewState {
    case loading, loaded(DuplicateMergePreview), failed
}

/// Why the photo is kept (when it is the core's choice) and what merging adds to it.
struct DuplicateGroupNotes: View {
    let model: PhotosModel
    let row: DuplicateGroupRow
    let keeper: String
    /// Kept under the lines, when there are any.
    var gap: CGFloat = 0
    @State private var preview = MergePreviewState.loading

    var body: some View {
        let reason = keeper == row.group.members.first?.photo.key ? keeperReasonText(row.group) : nil
        let adds: String? = if case .loaded(let p) = preview { mergeAddsText(p) } else { nil }
        VStack(alignment: .leading, spacing: 2) {
            if let reason {
                Text((row.kind.merges && row.group.verdict == .clear ? "Kept: " : "") + reason)
            }
            if let adds {
                Text(adds).accessibilityIdentifier("duplicates.adds")
            }
        }
        .padding(.bottom, reason == nil && adds == nil ? 0 : gap)
        .font(Theme.Text.data).foregroundStyle(Theme.inkFaint)
        .task(id: "\(row.id)|\(keeper)") {
            guard row.kind.merges, let app = model.app else { return }
            preview = .loading
            let key = row.id
            let read = try? await app.duplicateMergePreview(key: key, keeper: keeper)
            guard !Task.isCancelled else { return }
            preview = read.map { .loaded($0) } ?? .failed
        }
    }
}

/// The group's one action (`Merge and delete 2 others`, `Stack 3`) and a `…` menu with Compare,
/// Not duplicates and Stack instead.
struct DuplicateGroupActions<Others: View>: View {
    let model: PhotosModel
    let row: DuplicateGroupRow
    let keeper: String
    var onAct: (() -> Void)? = nil
    /// The phone's card: the other photos, `3 copies · frees 3.9 MB` and the menu on one line, the
    /// button full width under it.
    var phone = false
    @ViewBuilder let others: () -> Others
    @State private var acting = false

    var body: some View {
        if phone {
            VStack(alignment: .leading, spacing: Theme.Space.md) {
                HStack(spacing: Theme.Space.md) {
                    others()
                    let freed = row.freed(keeping: keeper)
                    Text(freed > 0 ? "\(row.title) · frees \(formatBytes(freed))" : row.title)
                        .font(Theme.Text.data).foregroundStyle(Theme.inkDim)
                    Spacer(minLength: 0)
                    more
                }
                primary(fullWidth: true)
            }
        } else {
            HStack(spacing: Theme.Space.sm) {
                Spacer(minLength: 0)
                more
                primary(fullWidth: false)
            }
        }
    }

    private func primary(fullWidth: Bool) -> some View {
        let n = row.group.members.count
        let duplicates = model.duplicates
        return PillButton(label: row.kind.merges ? (n == 2 ? "Merge and delete 1 other" : "Merge and delete \(n - 1) others") : "Stack \(n)", enabled: !acting, fullWidth: fullWidth) {
            act { row.kind.merges ? await duplicates.merge(row, keeping: keeper) : await duplicates.stack(row, cover: keeper) }
        }
        .help(row.kind.merges ? "Keep the marked photo, give it what the others have, and delete the others" : "Show these as one photo, the marked one on top")
        .accessibilityIdentifier("duplicates.primary")
    }

    private var more: some View {
        let duplicates = model.duplicates
        return Menu {
            Button("Compare", systemImage: "rectangle.split.2x1") { model.push(.compare(row.group.members.map(\.photo.key))) }
            if row.kind != .exact {
                Button(row.kind.merges ? "Not duplicates" : "Not similar", systemImage: "nosign") { act { await duplicates.keepApart(row) } }
            }
            if row.kind.merges {
                Button("Stack instead", systemImage: "square.stack") { act { await duplicates.stack(row, cover: keeper) } }
            }
        } label: {
            Image(systemName: "ellipsis")
                .font(.app(size: 15, weight: .semibold))
                .foregroundStyle(Theme.inkDim)
                .frame(width: 32, height: 28)
                .contentShape(Rectangle())
        }
        .menuStyle(.button)
        .buttonStyle(.plain)
        .menuIndicator(.hidden)
        .fixedSize()
        .disabled(acting)
        .help("More")
        .accessibilityLabel("More")
        .accessibilityIdentifier("duplicates.more")
    }

    private func act(_ work: @escaping @MainActor () async -> Void) {
        onAct?()
        acting = true
        Task {
            await work()
            acting = false
        }
    }
}

extension DuplicateGroupActions where Others == EmptyView {
    init(model: PhotosModel, row: DuplicateGroupRow, keeper: String, onAct: (() -> Void)? = nil) {
        self.init(model: model, row: row, keeper: keeper, onAct: onAct, others: { EmptyView() })
    }
}

/// Views that wrap onto further lines when they do not fit.
struct DuplicateFlow: Layout {
    var spacing: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        arrange(width: proposal.width ?? .infinity, subviews: subviews).size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let arranged = arrange(width: bounds.width, subviews: subviews)
        for (subview, origin) in zip(subviews, arranged.origins) {
            subview.place(at: CGPoint(x: bounds.minX + origin.x, y: bounds.minY + origin.y), proposal: .unspecified)
        }
    }

    private func arrange(width: CGFloat, subviews: Subviews) -> (size: CGSize, origins: [CGPoint]) {
        var x: CGFloat = 0, y: CGFloat = 0, row: CGFloat = 0, widest: CGFloat = 0
        var origins: [CGPoint] = []
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            if x > 0, x + size.width > width {
                x = 0
                y += row + spacing
                row = 0
            }
            origins.append(CGPoint(x: x, y: y))
            x += size.width + spacing
            row = max(row, size.height)
            widest = max(widest, x - spacing)
        }
        return (CGSize(width: widest, height: y + row), origins)
    }
}

#if os(macOS)
/// The Mac's groups of one kind: a list on the left (thumbnail, `3 copies`, what it frees) and the
/// selected group on the right. ↑↓ group, ←→ the photo kept, ⌫ merge and delete the others, S stack,
/// N not duplicates, Space Quick Look of the photo kept; after an action the next group is selected.
struct DuplicatesListDetail: View {
    let model: PhotosModel
    let kind: DuplicateKind
    let rows: [DuplicateGroupRow]
    @FocusState private var focused: Bool

    private var selected: String? {
        get { model.duplicates.selected[kind] }
        nonmutating set { model.duplicates.selected[kind] = newValue }
    }

    var body: some View {
        let current = rows.first { $0.id == selected } ?? rows.first
        HStack(spacing: 0) {
            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(spacing: 2) {
                        if rows.isEmpty {
                            Text(kind.none).font(Theme.Text.data).foregroundStyle(Theme.inkFaint).padding(.vertical, Theme.Space.lg)
                        }
                        ForEach(rows) { row in
                            DuplicateListRow(model: model, row: row, selected: row.id == current?.id) {
                                selected = row.id
                                focused = true
                            }
                            .id(row.id)
                        }
                    }
                    .padding(Theme.Space.sm)
                }
                .onChange(of: selected) { _, id in
                    if let id { withAnimation(Motion.animation(.default)) { proxy.scrollTo(id) } }
                }
                .onAppear {
                    if let id = selected { proxy.scrollTo(id, anchor: .center) }
                }
            }
            .frame(width: 280)
            Theme.hairline.frame(width: 1)
            ScrollView {
                if let current {
                    DuplicateGroupCard(model: model, row: current, keeperSide: 360, otherSide: 180, onAct: { advance(from: current) })
                        .id(current.id)
                        .pageBox()
                }
            }
            .frame(maxWidth: .infinity)
        }
        .focusable()
        .focused($focused)
        .focusEffectDisabled()
        .onAppear { focused = true }
        .onKeyPress(phases: .down) { press in
            guard let current else { return .ignored }
            return key(press, current)
        }
    }

    private func key(_ press: KeyPress, _ current: DuplicateGroupRow) -> KeyPress.Result {
        let duplicates = model.duplicates
        let keeper = duplicates.keeper(of: current)
        let members = current.group.members.map(\.photo.key)
        switch press.key {
        case .upArrow, .downArrow:
            guard let i = rows.firstIndex(where: { $0.id == current.id }) else { return .ignored }
            let next = press.key == .upArrow ? i - 1 : i + 1
            if rows.indices.contains(next) { selected = rows[next].id }
        case .leftArrow, .rightArrow:
            guard let i = members.firstIndex(of: keeper) else { return .ignored }
            let next = press.key == .leftArrow ? i - 1 : i + 1
            if members.indices.contains(next) { withAnimation(.easeOut(duration: 0.15)) { duplicates.choose(members[next], in: current) } }
        case .delete, .deleteForward:
            guard current.kind.merges else { return .ignored }
            advance(from: current)
            Task { await duplicates.merge(current, keeping: keeper) }
        case .space:
            quickLook(keeper)
        default:
            switch press.characters.lowercased() {
            case "s":
                advance(from: current)
                Task { await duplicates.stack(current, cover: keeper) }
            case "n":
                guard current.kind != .exact else { return .ignored }
                advance(from: current)
                Task { await duplicates.keepApart(current) }
            default:
                return .ignored
            }
        }
        return .handled
    }

    private func advance(from row: DuplicateGroupRow) {
        guard let i = rows.firstIndex(where: { $0.id == row.id }) else { return }
        selected = rows.indices.contains(i + 1) ? rows[i + 1].id : i > 0 ? rows[i - 1].id : nil
    }

    private func quickLook(_ key: String) {
        guard let app = model.app else { return }
        Task {
            guard let path = await originalPath(app, key: key) else {
                model.toast("Couldn't open the photo.")
                return
            }
            QuickLook.shared.preview(path)
        }
    }
}

/// A group in the Mac's list: its photo kept, `3 copies` and what merging frees.
private struct DuplicateListRow: View {
    let model: PhotosModel
    let row: DuplicateGroupRow
    let selected: Bool
    let action: () -> Void

    var body: some View {
        let keeper = model.duplicates.keeper(of: row)
        let member = row.group.members.first { $0.photo.key == keeper } ?? row.group.members.first
        let freed = row.freed(keeping: keeper)
        Button(action: action) {
            HStack(spacing: Theme.Space.md) {
                if let photo = member?.photo {
                    ThumbView(model: model, key: photo.key, thumbHash: photo.thumb, side: 40, turns: photo.quarterTurns)
                        .frame(width: 40, height: 40)
                        .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.s))
                }
                Text(row.title).font(Theme.Text.row).lineLimit(1)
                Spacer(minLength: 0)
                if freed > 0 {
                    Text(formatBytes(freed)).font(Theme.Text.data).foregroundStyle(Theme.inkDim)
                }
            }
            .padding(.horizontal, Theme.Space.sm).padding(.vertical, Theme.Space.xs)
            .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(selected ? Theme.cipherDim : Color.clear))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}
#endif

#if os(iOS)
/// A group on the phone: the photo kept full width (4:3) with its badge, under it the others small
/// (`+N` when they do not fit) beside `3 copies · frees 3.9 MB` and the `…` menu, and the group's
/// button. Tapping the photos opens the review (`DuplicateReviewScreen`); swiping the card left
/// says the photos are not duplicates.
struct DuplicatePhoneCard: View {
    let model: PhotosModel
    let row: DuplicateGroupRow
    @State private var offset: CGFloat = 0
    /// The finger on the row is swiping it, so letting go does not open it.
    @State private var swiped = false

    private static let threshold: CGFloat = 110

    private func review() {
        if !swiped { model.push(.duplicateReview(row.id)) }
    }

    var body: some View {
        let keeper = model.duplicates.keeper(of: row)
        let canKeepApart = row.kind != .exact
        ItemGroup {
            VStack(alignment: .leading, spacing: 0) {
                InteractiveItem(action: review) {
                    DuplicatePhoneKept(model: model, row: row, keeper: keeper)
                        .padding(.top, Theme.Space.lg).padding(.bottom, Theme.Space.md)
                }
                .accessibilityLabel("Review \(row.title)")
                .accessibilityIdentifier("duplicates.card")
                DuplicateGroupNotes(model: model, row: row, keeper: keeper, gap: Theme.Space.md)
                DuplicateGroupActions(model: model, row: row, keeper: keeper, phone: true) {
                    Button(action: review) { DuplicatePhoneOthers(model: model, row: row, keeper: keeper) }
                        .buttonStyle(.plain)
                        .accessibilityHidden(true)
                }
            }
            .padding(.bottom, Theme.Space.lg)
        }
        .offset(x: offset)
        .background(alignment: .trailing) {
            if offset < 0 {
                Label(row.kind.merges ? "Not duplicates" : "Not similar", systemImage: "nosign")
                    .font(Theme.Text.row).foregroundStyle(offset <= -Self.threshold ? Color.red : Theme.inkFaint)
                    .padding(.trailing, Theme.Space.lg)
            }
        }
        .simultaneousGesture(
            DragGesture(minimumDistance: 24)
                .onChanged { drag in
                    guard canKeepApart, abs(drag.translation.width) > abs(drag.translation.height) * 2 else { return }
                    swiped = true
                    offset = min(0, drag.translation.width)
                }
                .onEnded { _ in
                    let apart = offset <= -Self.threshold
                    // The row's button is let go by the same finger, before or after this.
                    DispatchQueue.main.async { swiped = false }
                    withAnimation(Motion.animation(.easeOut(duration: 0.2))) { offset = 0 }
                    if apart { Task { await model.duplicates.keepApart(row) } }
                }
        )
        .accessibilityAction(named: row.kind.merges ? "Not duplicates" : "Not similar") {
            if canKeepApart { Task { await model.duplicates.keepApart(row) } }
        }
    }
}

/// The photo kept, full width at 4:3, with its badge and its facts.
private struct DuplicatePhoneKept: View {
    let model: PhotosModel
    let row: DuplicateGroupRow
    let keeper: String

    var body: some View {
        let members = row.group.members
        let kept = members.first { $0.photo.key == keeper } ?? members[0]
        let facts = row.facts[kept.photo.key] ?? []
        Color.clear
            .aspectRatio(4 / 3, contentMode: .fit)
            .frame(maxWidth: .infinity)
            .overlay { ThumbView(model: model, key: kept.photo.key, thumbHash: kept.photo.thumb, side: 600, turns: kept.photo.quarterTurns) }
            .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.s))
            .overlay(alignment: .topLeading) { DuplicateBadge(text: row.kind.merges ? "Keep" : "Cover") }
            .overlay(alignment: .bottomLeading) {
                DuplicateFactsText(facts: facts)
                    .padding(.horizontal, Theme.Space.sm).padding(.vertical, 3)
                    .background(Capsule().fill(.regularMaterial))
                    .padding(Theme.Space.sm)
                    .opacity(facts.isEmpty ? 0 : 1)
            }
    }
}

/// Up to three of the other photos as small squares; with more, the third says `+N`.
private struct DuplicatePhoneOthers: View {
    let model: PhotosModel
    let row: DuplicateGroupRow
    let keeper: String
    private static let side: CGFloat = 48

    var body: some View {
        let others = row.group.members.filter { $0.photo.key != keeper }
        let shown = others.count > 3 ? Array(others.prefix(2)) : others
        HStack(spacing: Theme.Space.xs) {
            ForEach(shown, id: \.photo.key) { member in
                ThumbView(model: model, key: member.photo.key, thumbHash: member.photo.thumb, side: 120, turns: member.photo.quarterTurns)
                    .frame(width: Self.side, height: Self.side)
                    .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.s))
            }
            if others.count > shown.count {
                Text("+\(others.count - shown.count)").font(Theme.Text.row).foregroundStyle(Theme.inkDim)
                    .frame(width: Self.side, height: Self.side)
                    .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(Theme.hairline))
            }
        }
    }
}

private enum MeasureState {
    case loading
    case loaded(row: DuplicateGroupRow?)
    case failed
}

/// The phone's review of a group: a pager over its photos, drawn from their originals, each with
/// its facts and why it loses to the photo kept, and a bar pinned under them:
/// `Keep this one` / `Merge and delete others` (similar: `Make cover` / `Stack N`). Opening it
/// fetches and decodes the originals and has the core measure them, which can change the photo the
/// core keeps (and the group's key); leaving it cancels that.
struct DuplicateReviewScreen: View {
    let model: PhotosModel
    let groupKey: String
    @State private var page: String?
    @State private var originals: [String: CGImage] = [:]
    @State private var measured = MeasureState.loading
    @State private var acting = false

    private var row: DuplicateGroupRow? {
        if case .loaded(let row?) = measured { return model.duplicates.row(row.id) ?? row }
        return model.duplicates.row(groupKey)
    }

    var body: some View {
        let row = row
        Screen(floating: false) {
            Header(title: row?.title ?? "Duplicates", subtitle: subtitle(row), back: { model.pop() }) { EmptyView() }
        } content: {
            if let row {
                content(row)
            } else {
                Color.clear
            }
        }
        .task(id: groupKey) { await measure() }
    }

    private func subtitle(_ row: DuplicateGroupRow?) -> String? {
        guard let row else { return nil }
        let shown = page ?? model.duplicates.keeper(of: row)
        guard let i = row.group.members.firstIndex(where: { $0.photo.key == shown }) else { return nil }
        return "\(i + 1) of \(row.group.members.count)"
    }

    @ViewBuilder
    private func content(_ row: DuplicateGroupRow) -> some View {
        let keeper = model.duplicates.keeper(of: row)
        let shown = page ?? keeper
        TabView(selection: Binding(get: { shown }, set: { page = $0 })) {
            ForEach(row.group.members, id: \.photo.key) { member in
                DuplicateReviewPage(model: model, row: row, member: member, keeper: keeper, original: originals[member.photo.key])
                    .tag(member.photo.key)
            }
        }
        .tabViewStyle(.page(indexDisplayMode: .always))
        .safeAreaInset(edge: .bottom) { bar(row, keeper: keeper, shown: shown) }
    }

    private func bar(_ row: DuplicateGroupRow, keeper: String, shown: String) -> some View {
        let duplicates = model.duplicates
        let n = row.group.members.count
        return VStack(alignment: .leading, spacing: Theme.Space.sm) {
            Group {
                switch measured {
                case .loading: Text("Measuring the originals…")
                case .failed: Text("Couldn't measure the originals")
                case .loaded:
                    if keeper == row.group.members.first?.photo.key, let reason = keeperReasonText(row.group) {
                        Text((row.kind.merges && row.group.verdict == .clear ? "Kept: " : "") + reason)
                    }
                }
            }
            .font(Theme.Text.data).foregroundStyle(Theme.inkFaint)
            .accessibilityIdentifier("duplicates.review.status")
            HStack(spacing: Theme.Space.sm) {
                PillButton(label: row.kind.merges ? "Keep this one" : "Make cover", kind: .secondary, enabled: shown != keeper && !acting) {
                    withAnimation(.easeOut(duration: 0.15)) { duplicates.choose(shown, in: row) }
                }
                .accessibilityIdentifier("duplicates.review.keep")
                Spacer(minLength: 0)
                PillButton(label: row.kind.merges ? "Merge and delete others" : "Stack \(n)", enabled: !acting) {
                    acting = true
                    Task {
                        if row.kind.merges { await duplicates.merge(row, keeping: keeper) } else { await duplicates.stack(row, cover: keeper) }
                        acting = false
                        if duplicates.row(row.id) == nil { model.pop() }
                    }
                }
                .accessibilityIdentifier("duplicates.review.primary")
            }
        }
        .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.md)
        .background(.bar)
    }

    /// Fetches and decodes each original off the main thread (showing it as it arrives), then has
    /// the core measure them all and rank the group again.
    private func measure() async {
        guard let app = model.app, let start = model.duplicates.row(groupKey) else { measured = .failed; return }
        measured = .loading
        var pictures: [DuplicatePicture] = []
        for member in start.group.members {
            let key = member.photo.key
            guard let path = await originalPath(app, key: key), !Task.isCancelled,
                  let decoded = await Task.detached(priority: .userInitiated, operation: { decodeForReview(path: path, key: key) }).value else {
                if !Task.isCancelled { measured = .failed }
                return
            }
            guard !Task.isCancelled else { return }
            originals[key] = decoded.display
            pictures.append(decoded.picture)
        }
        let key = start.id
        let info = try? await app.duplicateMeasurePixels(key: key, pictures: pictures)
        let result: DuplicateGroupRow?? = info.map { $0.group.map(DuplicateGroupRow.init) }
        guard !Task.isCancelled else { return }
        measured = result.map { .loaded(row: $0) } ?? .failed
    }
}

/// One photo of the review: its original (its thumbnail until that arrives), the Keep badge when it
/// is the one kept, its facts and, when it is not the core's choice, why it loses.
private struct DuplicateReviewPage: View {
    let model: PhotosModel
    let row: DuplicateGroupRow
    let member: DuplicateMemberInfo
    let keeper: String
    let original: CGImage?

    var body: some View {
        let photo = member.photo
        VStack(spacing: Theme.Space.md) {
            Color.clear
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .overlay {
                    if let original {
                        Image(decorative: original, scale: 1).resizable().scaledToFit()
                    } else {
                        ThumbView(model: model, key: photo.key, thumbHash: photo.thumb, side: 600, turns: photo.quarterTurns)
                            .aspectRatio(1, contentMode: .fit)
                    }
                }
                .overlay(alignment: .topLeading) {
                    if photo.key == keeper { DuplicateBadge(text: row.kind.merges ? "Keep" : "Cover") }
                }
            VStack(spacing: 2) {
                DuplicateFactsText(facts: row.facts[photo.key] ?? [])
                if member.photo.key != row.group.members.first?.photo.key, let why = loserReasonText(member) {
                    Text(why).font(Theme.Text.data).foregroundStyle(Theme.inkFaint).lineLimit(2)
                        .accessibilityIdentifier("duplicates.review.why")
                }
            }
            .padding(.bottom, Theme.Space.xxl)
        }
        .padding(.horizontal, Theme.Space.lg)
    }
}

/// The original at full size for the core's measures, and a smaller copy to show.
private func decodeForReview(path: String, key: String) -> (display: CGImage, picture: DuplicatePicture)? {
    guard let full = decodePicture(path: path) else { return nil }
    let longest = max(full.width, full.height)
    let scale = min(1, 1600 / Double(longest))
    let (w, h) = (max(1, Int(Double(full.width) * scale)), max(1, Int(Double(full.height) * scale)))
    guard let context = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
    context.interpolationQuality = .high
    context.draw(full.image, in: CGRect(x: 0, y: 0, width: w, height: h))
    guard let display = context.makeImage() else { return nil }
    return (display, DuplicatePicture(key: key, rgba: full.rgba, width: UInt32(full.width), height: UInt32(full.height)))
}

#endif

/// The Keep (or Cover) badge on the photo kept.
struct DuplicateBadge: View {
    let text: String

    var body: some View {
        Label(text, systemImage: "checkmark")
            .font(Theme.Text.caption).foregroundStyle(.white)
            .padding(.horizontal, Theme.Space.sm).padding(.vertical, 3)
            .background(Capsule().fill(Theme.cipher))
            .padding(Theme.Space.sm)
    }
}
