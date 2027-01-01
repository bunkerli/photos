import BunkerliKit
import BunkerliDriveKit
import BunkerliUI
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
import UniformTypeIdentifiers
#endif

/// Picks a folder of the vault (`FolderPickerScreen`): browsing starts at `start`, the folders
/// being moved can be neither chosen nor entered. The path chosen, or nil.
@MainActor
func chooseFolder(model: KeepModel, app: KeepApp, prompt: String, actionLabel: String, start: [String], excluded: [[String]] = []) async -> [String]? {
    await model.session.present { done in
        FolderPickerDialog(app: app, prompt: prompt, actionLabel: actionLabel, start: start, excluded: excluded, done: done)
    }
}

private struct FolderPickerDialog: View {
    /// While a folder loads, the list keeps the height it had.
    enum Load: Equatable {
        case loading(rows: Int), loaded([String]), failed

        var rows: Int {
            switch self {
            case .loading(let rows): rows
            case .loaded(let names): names.count
            case .failed: 0
            }
        }
    }

    let app: KeepApp
    let prompt: String
    let actionLabel: String
    let start: [String]
    let excluded: [[String]]
    let done: ([String]?) -> Void
    @State private var path: [String] = []
    @State private var load: Load = .loading(rows: 0)

    var body: some View {
        let atRoot = path.count <= 1
        AppDialog(width: 420) {
            DialogPadding {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(spacing: Theme.Space.sm) {
                        if !atRoot { BackButton { path.removeLast() } }
                        Text(atRoot ? "Files" : path.last ?? "Files").font(Theme.Text.heading).lineLimit(1)
                    }
                    Text(prompt).font(Theme.Text.caption).foregroundStyle(Theme.inkDim)
                }
            }
            Group {
                switch load {
                case .loading: Color.clear
                case .failed: MessageState(text: "Couldn't load this folder — offline and nothing cached yet.")
                case .loaded(let names) where names.isEmpty: MessageState(text: "No subfolders here")
                case .loaded(let names):
                    ScrollView {
                        LazyVStack(spacing: 0) {
                            ForEach(names, id: \.self) { name in
                                PanelRow(label: name, symbol: "folder", action: { path.append(name) }) {
                                    Image(systemName: "chevron.right").font(.app(size: 12, weight: .semibold)).foregroundStyle(Theme.inkFaint)
                                }
                            }
                        }
                    }
                }
            }
            .frame(height: CGFloat(min(max(load.rows, 4), 7)) * 44)
            DialogButtons(confirmLabel: actionLabel, confirm: { done(path) }) { done(nil) }
        }
        .onAppear { if path.isEmpty { path = start } }
        .task(id: path) { await read() }
    }

    private func read() async {
        guard !path.isEmpty else { return }
        load = .loading(rows: load.rows)
        let (path, excluded) = (path, excluded)
        let read: [String]? = await Task.detached(priority: .userInitiated) {
            guard let handle = try? await app.openFolder(path: path, listener: LibraryWatcher {}) else { return nil }
            defer { handle.close() }
            return handle.window(start: 0, len: handle.count()).filter { $0.isDir && !excluded.contains(path + [$0.name]) }.map(\.name)
        }.value
        guard !Task.isCancelled else { return }
        load = read.map { .loaded($0) } ?? .failed
    }
}

/// The system share sheet with decrypted files, from the bottom middle of the window.
@MainActor
enum KeepShareSheet {
    static func share(_ items: [URL]) async {
        #if os(macOS)
        guard let view = NSApp.keyWindow?.contentView else { return }
        let picker = NSSharingServicePicker(items: items)
        let y = view.isFlipped ? view.bounds.maxY - 80 : 80
        picker.show(relativeTo: NSRect(x: view.bounds.midX, y: y, width: 1, height: 1), of: view, preferredEdge: .minY)
        #else
        guard let top = topViewController() else { return }
        await withCheckedContinuation { (c: CheckedContinuation<Void, Never>) in
            let sheet = UIActivityViewController(activityItems: items, applicationActivities: nil)
            sheet.completionWithItemsHandler = { _, _, _, _ in c.resume() }
            if let popover = sheet.popoverPresentationController {
                popover.sourceView = top.view
                popover.sourceRect = CGRect(x: top.view.bounds.midX, y: top.view.bounds.maxY - 80, width: 1, height: 1)
            }
            top.present(sheet, animated: true)
        }
        #endif
    }
}

#if os(iOS)
@MainActor
func topViewController() -> UIViewController? {
    var top = UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.keyWindow }.first?.rootViewController
    while let presented = top?.presentedViewController, !presented.isBeingDismissed { top = presented }
    return top
}

/// The system's document picker for "Upload files": copies of the picked files.
@MainActor
enum FilePicker {
    private static var delegate: Delegate?

    static func pick() async -> [URL] {
        guard let top = topViewController() else { return [] }
        return await withCheckedContinuation { c in
            let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.item], asCopy: true)
            picker.allowsMultipleSelection = true
            let delegate = Delegate { urls in
                c.resume(returning: urls)
                FilePicker.delegate = nil
            }
            FilePicker.delegate = delegate
            picker.delegate = delegate
            top.present(picker, animated: true)
        }
    }

    private final class Delegate: NSObject, UIDocumentPickerDelegate {
        let done: ([URL]) -> Void
        init(done: @escaping ([URL]) -> Void) { self.done = done }
        func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) { done(urls) }
        func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) { done([]) }
    }
}
#endif

/// Tells a `runWithProgress` dialog how far the reads under one `WorkTicket` have got, for files
/// read one after another (`MaterializeProgress`): which file, and bytes over all of them (the
/// sizes from the rows) or, for one file, of the size the read learns.
final class TicketProgress: TicketListener, @unchecked Sendable {
    private let run: ProgressRun
    private let files: [(name: String, size: Int64)]
    private let lock = NSLock()
    private var index = 0
    private var base: UInt64 = 0
    private var last: UInt64 = 0

    init(_ run: ProgressRun, ticket: WorkTicket, files: [(name: String, size: Int64)]) {
        self.run = run
        self.files = files
        ticket.watch(listener: self)
    }

    /// File `i` is starting.
    func begin(_ i: Int) {
        lock.lock()
        index = i
        base = last
        lock.unlock()
        send(done: 0, total: 0)
    }

    func progress(done: UInt64, total: UInt64) {
        lock.lock()
        last = done
        let current = done >= base ? done - base : 0
        lock.unlock()
        send(done: current, total: total)
    }

    private func send(done: UInt64, total: UInt64) {
        lock.lock()
        let i = index
        lock.unlock()
        guard i < files.count else { return }
        if files.count == 1 {
            run.report(MaterializeProgress(filesDone: 0, filesTotal: 1, bytesDone: Int64(done), bytesTotal: Int64(total), currentName: files[0].name))
            return
        }
        let finished = files[..<i].reduce(Int64(0)) { $0 + $1.size }
        let all = files.reduce(Int64(0)) { $0 + $1.size }
        run.report(MaterializeProgress(filesDone: i, filesTotal: files.count, bytesDone: finished + min(Int64(done), files[i].size), bytesTotal: all, currentName: files[i].name))
    }
}
