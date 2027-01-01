import BunkerliKit
import BunkerliDriveKit
import BunkerliUI
import SwiftUI

/// The Sync screen's Conflicts group: every file two devices changed apart, with its versions
/// (features.md "Conflicting edits of one file"). Read from the core's `file_conflicts`
/// projection while the screen is shown; nothing is listed when there are none.
struct FileConflictsGroup: View {
    let model: KeepModel
    @State private var conflicts: [FileConflictInfo] = []

    var body: some View {
        ItemGroup("Conflicts") {
            ForEach(conflicts, id: \.path) { conflict in
                FileConflictRow(model: model, conflict: conflict)
            }
        }
        .padding(.bottom, conflicts.isEmpty ? 0 : Theme.Space.xxl)
        .task(id: model.app.map(ObjectIdentifier.init)) {
            guard let app = model.app else { return }
            let (changes, feed) = AsyncStream<Void>.makeStream(bufferingPolicy: .bufferingNewest(1))
            app.watchFileConflicts(listener: LibraryWatcher { feed.yield() })
            defer { app.unwatchFileConflicts() }
            feed.yield()
            for await _ in changes {
                let read = try? await app.fileConflicts()
                if let read, read != conflicts { conflicts = read }
            }
        }
    }
}

private struct FileConflictRow: View {
    let model: KeepModel
    let conflict: FileConflictInfo

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.sm) {
            HStack(spacing: Theme.Space.md) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(conflict.name).font(Theme.Text.row).lineLimit(1)
                    Text(folder).font(Theme.Text.caption).foregroundStyle(Theme.inkDim).lineLimit(1)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                PillButton(label: "Keep all", kind: .secondary) { resolve(keep: nil) }
            }
            ForEach(conflict.versions, id: \.hash) { version in
                HStack(spacing: Theme.Space.md) {
                    Text(label(version)).font(Theme.Text.caption).foregroundStyle(Theme.inkDim)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    PillButton(label: "Keep", kind: .tertiary) { resolve(keep: version.hash) }
                }
            }
        }
        .padding(.vertical, Theme.Space.md)
    }

    private var folder: String {
        let parents = conflict.path.dropLast()
        return parents.isEmpty ? "Files" : parents.joined(separator: " / ")
    }

    private func label(_ v: FileConflictVersionInfo) -> String {
        let when = v.modified.map(formatClockAndDate) ?? "No date"
        return [v.shown ? "Shown" : nil, when, formatBytes(v.size.map { Int64($0) })].compactMap { $0 }.joined(separator: " · ")
    }

    private func resolve(keep: String?) {
        guard let app = model.app else { return }
        let (path, seen, session) = (conflict.path, conflict.versions.map(\.hash), model.session)
        Task {
            if keep != nil {
                let others = conflict.versions.count - 1
                let ok = await session.confirm(title: "Keep this version?",
                                               message: others == 1 ? "The other version is removed from \(conflict.name)." : "The \(others) other versions are removed from \(conflict.name).",
                                               confirmLabel: "Keep")
                guard ok else { return }
            }
            do {
                try await app.resolveFileConflict(path: path, keep: keep, seen: seen)
            } catch {
                Log.error("conflict: \(SessionModel.describe(error))")
                session.toast("Couldn't keep that version")
            }
        }
    }
}
