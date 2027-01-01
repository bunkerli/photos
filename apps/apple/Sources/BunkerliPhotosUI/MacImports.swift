import BunkerliUI
#if os(macOS)
import AppKit
import BunkerliKit
import SwiftUI
import UniformTypeIdentifiers

/// Imports a Google Photos Takeout (zip parts, an unpacked folder, or both) into the open vault
/// (`TakeoutImportScreen`). The run belongs to the core, so leaving this screen leaves it going.
struct TakeoutImportScreen: View {
    let model: PhotosModel
    @State private var zips: [String] = []
    @State private var folders: [String] = []
    @State private var archived = true
    @State private var albums = true
    @State private var workers = 6
    @State private var starting: Task<Void, Never>?

    var body: some View {
        ImportScreen(model: model.session, owner: "takeout", idleTitle: "Import from Google Photos", form: { form },
                     footer: AnyView(PillButton(label: "Start import", enabled: starting == nil && !(zips.isEmpty && folders.isEmpty)) { begin() }))
            .onDisappear { starting?.cancel() }
    }

    private func begin() {
        guard let app = model.app else { return }
        let (z, f, a, al, w) = (zips, folders, archived, albums, UInt32(workers))
        starting = Task {
            defer { starting = nil }
            do {
                guard await fits(try await app.takeoutSize(zips: z, folders: f)), !Task.isCancelled else { return }
                try await app.takeoutBegin(zips: z, folders: f, includeArchived: a, importAlbums: al, workers: w)
                model.imports.reload()
            } catch {
                model.toast("Couldn't start the import: \(PhotosModel.describe(error))")
            }
        }
    }

    /// Asks before an import larger than the account's storage left or this Mac's free space.
    private func fits(_ size: TakeoutSize) async -> Bool {
        let values = try? URL(fileURLWithPath: AppIdentity.current.dataDirectory).resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        var short: [String] = []
        if let left = size.storageLeft, size.bytes > left { short.append("your account has \(formatBytes(left)) left") }
        if let free = values?.volumeAvailableCapacityForImportantUsage, size.bytes > free { short.append("this Mac has \(formatBytes(free)) free") }
        guard !short.isEmpty else { return true }
        return await model.session.confirm(
            title: "This import may not fit",
            message: "The files come to \(formatBytes(size.bytes)) unpacked, but \(short.joined(separator: " and ")). Photos already in this vault are skipped, so it may need less.",
            confirmLabel: "Import anyway"
        )
    }

    private func pickZips() {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = true
        panel.canChooseFiles = true
        panel.canChooseDirectories = false
        panel.allowedContentTypes = [.zip]
        guard panel.runModal() == .OK else { return }
        zips = Array(Set(zips + panel.urls.map(\.path))).sorted()
    }

    private func pickFolder() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        guard panel.runModal() == .OK, let path = panel.url?.path, !folders.contains(path) else { return }
        folders.append(path)
    }

    private var form: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Copies your photos, videos, live photos, favorites, descriptions, places and albums from a Google Takeout into this vault. It is safe to run again: anything already imported is skipped.")
                .font(Theme.Text.row).foregroundStyle(Theme.inkDim).fixedSize(horizontal: false, vertical: true)
            ImportLabel("Takeout")
            HStack(spacing: Theme.Space.sm) {
                PillButton(label: "Add zip files…", kind: .secondary, action: pickZips)
                PillButton(label: "Add a folder…", kind: .secondary, action: pickFolder)
            }
            let chosen = zips.map { ($0, true) } + folders.map { ($0, false) }
            if !chosen.isEmpty {
                ItemGroup {
                    ForEach(chosen, id: \.0) { path, isZip in
                        HStack {
                            VStack(alignment: .leading, spacing: 0) {
                                Text(URL(fileURLWithPath: path).lastPathComponent).font(Theme.Text.row).lineLimit(1)
                                Text(isZip ? "Zip file" : "Folder").font(Theme.Text.caption).foregroundStyle(Theme.inkDim)
                            }
                            Spacer()
                            PillButton(label: "Remove", kind: .tertiary) { zips.removeAll { $0 == path }; folders.removeAll { $0 == path } }
                        }
                        .padding(.vertical, Theme.Space.md)
                    }
                }
                .padding(.top, Theme.Space.lg)
            }
            ImportLabel("Bring in")
            SettingsSwitchRow(title: "Albums", subtitle: "Recreated as albums, with their descriptions.", value: $albums)
            SettingsSwitchRow(title: "Archived", subtitle: "Items archived in Google Photos go to a separate \"Archived\" library.", value: $archived)
            WorkersSlider(value: workers, max: 32) { workers = $0 }
        }
    }
}

/// Imports this Mac's Apple Photos library into the open vault (`ApplePhotosImportScreen`).
struct ApplePhotosImportScreen: View {
    let model: PhotosModel
    @State private var hidden = true
    @State private var albums = true
    @State private var edited = false
    @State private var workers = 6

    var body: some View {
        ImportScreen(model: model.session, owner: "applephotos", idleTitle: "Import from Apple Photos", form: { form },
                     footer: AnyView(PillButton(label: "Start import") { begin() }))
    }

    private func begin() {
        guard let app = model.app else { return }
        let (h, e, a, w) = (hidden, edited, albums, UInt32(workers))
        Task {
            do {
                try await app.applePhotosBegin(includeHidden: h, includeEdited: e, importAlbums: a, workers: w)
                model.imports.reload()
            } catch {
                model.toast("Couldn't start the import: \(PhotosModel.describe(error))")
            }
        }
    }

    private var form: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Copies the photos, videos, live photos, favorites and albums of this Mac's Photos library into this vault. It is safe to run again: anything already imported is skipped.")
                .font(Theme.Text.row).foregroundStyle(Theme.inkDim).fixedSize(horizontal: false, vertical: true)
            ImportLabel("Bring in")
            SettingsSwitchRow(title: "Albums", subtitle: "Your own albums, recreated here.", value: $albums)
            SettingsSwitchRow(title: "Hidden", subtitle: "The Hidden album, into a separate \"Hidden\" library.", value: $hidden)
            SettingsSwitchRow(title: "Edited versions", subtitle: "Photos you edited are also brought in as they look with the edits, next to the original.", value: $edited)
            WorkersSlider(value: workers, max: 32) { workers = $0 }
        }
    }
}
#endif
