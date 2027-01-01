import BunkerliKit
import BunkerliUI
import SwiftUI

/// The Sync screen's Conflicts group in Photos: one row per photo two devices changed apart,
/// with every detail that clashed (features.md "Conflicting edits of a photo's details"). Read
/// from the core's `photo_conflicts` projection while the screen is shown; nothing is listed when
/// there are none.
struct PhotoConflictsGroup: View {
    let model: PhotosModel
    @State private var conflicts: [PhotoConflictInfo] = []

    var body: some View {
        ItemGroup("Conflicts") {
            ForEach(conflicts, id: \.rowId) { conflict in
                PhotoConflictRow(model: model, conflict: conflict)
            }
        }
        .padding(.bottom, conflicts.isEmpty ? 0 : Theme.Space.xxl)
        .task(id: model.app.map(ObjectIdentifier.init)) {
            guard let app = model.app else { return }
            let (changes, feed) = AsyncStream<Void>.makeStream(bufferingPolicy: .bufferingNewest(1))
            app.watchPhotoConflicts(listener: LibraryWatcher { feed.yield() })
            defer { app.unwatchPhotoConflicts() }
            feed.yield()
            for await _ in changes {
                let read = try? await app.photoConflicts()
                if let read, read != conflicts { conflicts = read }
            }
        }
    }
}

private extension PhotoConflictInfo {
    var rowId: String { library.joined(separator: "/") + "\u{0}" + id }
}

private struct PhotoConflictRow: View {
    let model: PhotosModel
    let conflict: PhotoConflictInfo

    var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.md) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(Theme.Text.row).lineLimit(1)
                Text(conflict.details.map { detailName($0.field) }.joined(separator: ", ")).font(Theme.Text.caption).foregroundStyle(Theme.inkDim).lineLimit(1)
            }
            ForEach(conflict.details, id: \.field) { detail in
                VStack(alignment: .leading, spacing: Theme.Space.xs) {
                    Text(detailName(detail.field)).font(Theme.Text.caption).foregroundStyle(Theme.inkFaint)
                    ForEach(detail.values, id: \.value) { value in
                        HStack(spacing: Theme.Space.md) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(label(detail.field, value)).font(Theme.Text.caption).lineLimit(2)
                                Text(when(value)).font(Theme.Text.caption).foregroundStyle(Theme.inkDim).lineLimit(1)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                            PillButton(label: "Keep", kind: .tertiary) { keep(detail, value) }
                        }
                    }
                }
            }
        }
        .padding(.vertical, Theme.Space.md)
    }

    private var title: String {
        if let taken = conflict.capturedMs { return "Photo from \(takenLabel(wallMs: taken))" }
        return conflict.name ?? "Photo"
    }

    private func detailName(_ field: String) -> String {
        switch field {
        case "loc": "Location"
        case "stack": "Stack"
        case "description": "Description"
        case "rating": "Rating"
        case "tags": "Tags"
        case "rotation": "Rotation"
        case "image": "Image"
        case "sidecar": "Details file"
        default: field
        }
    }

    private func label(_ field: String, _ v: PhotoConflictValueInfo) -> String {
        switch field {
        case "image", "sidecar": return formatBytes(v.size.map { Int64($0) })
        case "stack": return v.value == "null" ? "Not in a stack" : "In a stack"
        case "loc": return coordinatesLabel(v.latitude, v.longitude) ?? "No location"
        default: return v.label ?? "None"
        }
    }

    private func when(_ v: PhotoConflictValueInfo) -> String {
        let at = v.at.map(formatClockAndDate) ?? "No date"
        return v.shown ? "Shown · \(at)" : at
    }

    private func keep(_ detail: PhotoConflictDetailInfo, _ value: PhotoConflictValueInfo) {
        guard let app = model.app else { return }
        let (library, id, field, seen, session) = (conflict.library, conflict.id, detail.field, detail.values.map(\.value), model.session)
        Task {
            do {
                try await app.resolvePhotoConflict(library: library, id: id, field: field, value: value.value, seen: seen)
            } catch {
                Log.error("conflict: \(SessionModel.describe(error))")
                session.toast("Couldn't keep that version")
            }
        }
    }
}
