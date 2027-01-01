#if os(iOS)
import Foundation
import BunkerliKit
import BunkerliDriveKit
import BunkerliUI
import SwiftUI

/// What the iOS share extension (`ShareViewController`) staged in the App Group's Inbox, waiting
/// to be saved into the vault (`SharedImportService`). Staged names are `<uuid>__<original name>`.
enum ShareInbox {
    static var directory: URL? {
        FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: SharedContainer.group)?.appendingPathComponent("Inbox", isDirectory: true)
    }

    static func pending() -> [LocalFileInfo] {
        guard let dir = directory, let names = try? FileManager.default.contentsOfDirectory(atPath: dir.path) else { return [] }
        return names.sorted().map { staged in
            let name = staged.range(of: "__").map { String(staged[$0.upperBound...]) } ?? staged
            return LocalFileInfo(name: name, path: dir.appendingPathComponent(staged).path)
        }
    }
}

/// Shown when the app comes to the front and finds shared files (`ShareImportScreen`): pick a
/// folder and they all go there as one version, through the normal upload; staged copies are
/// cleared once the core has them. "Not now" leaves them for next time.
@MainActor
func saveSharedFiles(model: KeepModel) async {
    guard model.app != nil, !model.checkingShares else { return }
    model.checkingShares = true
    defer { model.checkingShares = false }
    let files = await Task.detached(priority: .userInitiated) { ShareInbox.pending() }.value
    guard !files.isEmpty else { return }
    let go: Bool? = await model.session.present { done in ShareInDialog(files: files, done: done) }
    guard go == true, let app = model.app else { return }
    guard let folder = await chooseFolder(model: model, app: app, prompt: "Choose where to save", actionLabel: "Save here", start: ["Files"]) else { return }
    let skipped = await askAboutArchives(model: model, app: app, prompt: await app.archivePrompt(files: files))
    let kept = files.filter { !skipped.contains($0.path) }
    guard await model.session.hasRoom(for: kept.map(\.path), noun: "file") else { return }
    do {
        if !kept.isEmpty {
            let failed = try await app.uploadStagedFiles(parent: folder, files: kept)
            await reportUnreadable(model: model, failed)
        }
        for file in files where skipped.contains(file.path) { try? FileManager.default.removeItem(atPath: file.path) }
    } catch {
        model.toast("Couldn't save: \(SessionModel.describe(error))")
    }
}

private struct ShareInDialog: View {
    let files: [LocalFileInfo]
    let done: (Bool?) -> Void

    var body: some View {
        AppDialog(width: 400) {
            DialogTitle(files.count == 1 ? "Save shared file" : "Save \(files.count) shared files")
            ScrollView {
                VStack(alignment: .leading, spacing: Theme.Space.sm) {
                    ForEach(files, id: \.path) { file in
                        HStack(spacing: Theme.Space.md) {
                            Image(systemName: "doc").font(.app(size: 15)).foregroundStyle(Theme.inkDim)
                            Text(file.name).font(Theme.Text.body).lineLimit(1).truncationMode(.middle)
                        }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, Theme.Space.lg)
            }
            .frame(maxHeight: 280)
            DialogButtons(confirmLabel: "Choose folder", confirm: { done(true) }, cancelLabel: "Not now") { done(false) }
        }
    }
}
#endif
