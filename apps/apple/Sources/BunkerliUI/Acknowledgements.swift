import SwiftUI

/// The third-party notices the app bundles (THIRD_PARTY_NOTICES.md, made by
/// scripts/generate-licenses.sh): one group per section, one row per package or asset, and the
/// full license texts in licenses/, opened in Quick Look.
public struct AcknowledgementsScreen: View {
    public let back: () -> Void
    @State private var notices: Notices = .loading

    public init(back: @escaping () -> Void) {
        self.back = back
    }

    enum Notices {
        case loading
        case loaded([NoticeGroup])
        case missing
    }

    public var body: some View {
        Screen {
            Header(title: "Acknowledgements", back: back) { EmptyView() }
        } content: {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    switch notices {
                    case .loading: EmptyView()
                    case .missing:
                        Text("The notices are not in this build.").font(Theme.Text.caption).foregroundStyle(Theme.inkDim).padding(.vertical, 16)
                    case .loaded(let groups):
                        ForEach(groups) { group in
                            ItemGroup(group.title) {
                                ForEach(group.rows) { row in noticeRow(row) }
                            }
                        }
                    }
                }
                .pageBox()
                #if os(iOS)
                .containerRelativeFrame(.horizontal)
                #endif
            }
        }
        .task { notices = await Task.detached(priority: .utility) { Self.load() }.value }
    }

    @ViewBuilder
    private func noticeRow(_ row: NoticeRow) -> some View {
        let text = VStack(alignment: .leading, spacing: 3) {
            if !row.title.isEmpty { Text(row.title).font(.app(size: 15)) }
            if !row.detail.isEmpty { Text(row.detail).font(Theme.Text.caption).foregroundStyle(Theme.inkDim).fixedSize(horizontal: false, vertical: true) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.vertical, 10)
        if let file = row.file {
            InteractiveItem(action: { QuickLook.shared.preview(file) }) { text }.help("Open \(row.title)")
        } else {
            text
        }
    }

    struct NoticeGroup: Identifiable {
        let id: Int
        let title: String
        var rows: [NoticeRow]
    }

    struct NoticeRow: Identifiable {
        let id: Int
        var title: String
        var detail: String
        var file: String? = nil
    }

    nonisolated private static func load() -> Notices {
        guard let url = Bundle.main.url(forResource: "THIRD_PARTY_NOTICES", withExtension: "md"),
              let markdown = try? String(contentsOf: url, encoding: .utf8) else { return .missing }
        var groups = parse(markdown)
        if let dir = Bundle.main.url(forResource: "licenses", withExtension: nil) {
            let files = (FileManager.default.enumerator(at: dir, includingPropertiesForKeys: nil)?.allObjects as? [URL] ?? [])
                .filter { $0.pathExtension == "txt" }
                .sorted { $0.lastPathComponent < $1.lastPathComponent }
            let rows = files.enumerated().map { i, file in
                NoticeRow(id: i, title: file.deletingPathExtension().lastPathComponent, detail: "", file: file.path)
            }
            if !rows.isEmpty { groups.append(NoticeGroup(id: groups.count, title: "License texts", rows: rows)) }
        }
        return .loaded(groups)
    }

    /// Sections (`##`) become groups; a `###` heading or a table row becomes a row, and the lines
    /// under a heading its detail.
    nonisolated static func parse(_ markdown: String) -> [NoticeGroup] {
        var groups: [NoticeGroup] = []
        func add(_ row: NoticeRow) {
            guard !groups.isEmpty else { return }
            groups[groups.count - 1].rows.append(row)
        }
        func extend(_ line: String) {
            guard var group = groups.popLast() else { return }
            if group.rows.isEmpty { group.rows.append(NoticeRow(id: 0, title: "", detail: "")) }
            let last = group.rows.count - 1
            group.rows[last].detail += (group.rows[last].detail.isEmpty ? "" : "\n") + line
            groups.append(group)
        }
        var inTable = false
        for raw in markdown.split(separator: "\n", omittingEmptySubsequences: false) {
            let line = plain(String(raw)).trimmingCharacters(in: .whitespaces)
            if line.hasPrefix("## ") {
                groups.append(NoticeGroup(id: groups.count, title: String(line.dropFirst(3)), rows: []))
                inTable = false
            } else if line.hasPrefix("### ") {
                add(NoticeRow(id: groups.last?.rows.count ?? 0, title: String(line.dropFirst(4)), detail: ""))
                inTable = false
            } else if line.hasPrefix("|") {
                let cells = line.split(separator: "|").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
                if !inTable { inTable = true; continue }
                guard let name = cells.first, !cells.allSatisfy({ $0.allSatisfy { $0 == "-" } }) else { continue }
                add(NoticeRow(id: groups.last?.rows.count ?? 0, title: name, detail: cells.dropFirst().joined(separator: " · ")))
            } else if !line.isEmpty, !line.hasPrefix("# ") {
                inTable = false
                extend(line.hasPrefix("- ") ? String(line.dropFirst(2)) : line)
            }
        }
        return groups
    }

    /// `[text](link)` → text, and no backticks.
    nonisolated private static func plain(_ line: String) -> String {
        line.replacing(#/\[([^\]]*)\]\([^)]*\)/#) { String($0.output.1) }.replacingOccurrences(of: "`", with: "")
    }
}
