import SwiftUI

/// How far a task run by `runWithProgress` has got (`MaterializeProgress`).
public struct MaterializeProgress: Sendable {
    public var filesDone = 0
    public var filesTotal = 0
    public var bytesDone: Int64 = 0
    public var bytesTotal: Int64 = 0
    public var currentName: String?

    public init(filesDone: Int = 0, filesTotal: Int = 0, bytesDone: Int64 = 0, bytesTotal: Int64 = 0, currentName: String? = nil) {
        self.filesDone = filesDone
        self.filesTotal = filesTotal
        self.bytesDone = bytesDone
        self.bytesTotal = bytesTotal
        self.currentName = currentName
    }

    /// 0...1, by bytes when every file's size is known, otherwise by files.
    public var fraction: Double {
        if bytesTotal > 0 { return min(max(Double(bytesDone) / Double(bytesTotal), 0), 1) }
        return filesTotal == 0 ? 0 : min(max(Double(filesDone) / Double(filesTotal), 0), 1)
    }
}

@MainActor
@Observable
public final class ProgressState {
    public var value: MaterializeProgress?
    public var cancelling = false
}

/// What a task run by `runWithProgress` is handed: where it reports, and its cancel token.
public final class ProgressRun: @unchecked Sendable {
    private let lock = NSLock()
    private var cancelled = false
    private var onCancel: (() -> Void)?
    @MainActor public let state = ProgressState()

    @MainActor public init() {}

    public var isCancelled: Bool { lock.lock(); defer { lock.unlock() }; return cancelled }

    public func report(_ progress: MaterializeProgress) {
        Task { @MainActor in if !self.isCancelled { self.state.value = progress } }
    }

    public func cancel() {
        lock.lock()
        guard !cancelled else { lock.unlock(); return }
        cancelled = true
        let call = onCancel
        onCancel = nil
        lock.unlock()
        call?()
    }

    fileprivate func whenCancelled(_ call: @escaping () -> Void) {
        lock.lock()
        if cancelled { lock.unlock(); call(); return }
        onCancel = call
        lock.unlock()
    }
}

private final class ResumeOnce<T>: @unchecked Sendable {
    private let lock = NSLock()
    private var continuation: CheckedContinuation<T, Never>?

    init(_ continuation: CheckedContinuation<T, Never>) { self.continuation = continuation }

    func resume(_ value: T) {
        lock.lock()
        let c = continuation
        continuation = nil
        lock.unlock()
        c?.resume(returning: value)
    }
}

public extension SessionModel {
    /// Runs `task` behind a progress dialog with a Cancel button (`runWithProgress`) and answers its
    /// result, or nil when it was cancelled. The dialog only appears if the work is still going after
    /// `showAfter`, so preparing something already on the device shows nothing. Cancelling answers
    /// nil at once; the task is told through its token and winds down on its own.
    func runWithProgress<T: Sendable>(title: String, summary: (@MainActor (MaterializeProgress?) -> String)? = nil, showAfter: Duration = .milliseconds(250),
                                      _ task: @escaping @Sendable (ProgressRun) async throws -> T) async throws -> T? {
        let run = ProgressRun()
        var shown: UUID?
        let timer = Task { @MainActor [weak self] in
            try? await Task.sleep(for: showAfter)
            guard let self, !Task.isCancelled, !run.isCancelled else { return }
            self.dialog?.close()
            let presented = PresentedDialog(content: AnyView(ProgressDialog(title: title, describe: summary, state: run.state, cancel: run.cancel)),
                                            dismiss: {})
            shown = presented.id
            self.dialog = presented
        }
        let work = Task.detached { try await task(run) }
        let outcome: Result<T, Error>? = await withTaskCancellationHandler {
            await withCheckedContinuation { c in
                let once = ResumeOnce<Result<T, Error>?>(c)
                run.whenCancelled { once.resume(nil) }
                Task { once.resume(await work.result) }
            }
        } onCancel: { run.cancel() }
        timer.cancel()
        if let shown, dialog?.id == shown { dialog = nil }
        guard let outcome, !run.isCancelled else { return nil }
        if case .failure(let error) = outcome, error is CancellationError { return nil }
        return try outcome.get()
    }
}

/// The dialog of `runWithProgress`: the bar, which file of how many (or the caller's `describe`), and Cancel. Only the button
/// closes it, so a stray tap can't abandon a half-finished download.
private struct ProgressDialog: View {
    let title: String
    let describe: (@MainActor (MaterializeProgress?) -> String)?
    let state: ProgressState
    let cancel: () -> Void

    var body: some View {
        AlertCard(title: title, width: 360) {
            VStack(alignment: .leading, spacing: 0) {
                ProgressBar(fraction: state.value?.fraction ?? 0)
                Text(summary).font(Theme.Text.body).padding(.top, Theme.Space.md)
                Text(detail).font(Theme.Text.caption).foregroundStyle(Theme.inkFaint).lineLimit(1).truncationMode(.middle)
                    .padding(.top, 2)
            }
        } actions: {
            AlertButton(label: state.cancelling ? "Cancelling…" : "Cancel", color: state.cancelling ? Theme.inkFaint : Theme.alert) {
                guard !state.cancelling else { return }
                state.cancelling = true
                cancel()
            }
        }
    }

    private var summary: String {
        if let describe { return describe(state.value) }
        guard let p = state.value, p.filesTotal > 1 else { return "Downloading…" }
        return "File \(min(max(p.filesDone + 1, 1), p.filesTotal)) of \(p.filesTotal)"
    }

    private var detail: String {
        guard let p = state.value else { return "" }
        let bytes = p.bytesTotal > 0 ? "\(formatBytes(p.bytesDone)) of \(formatBytes(p.bytesTotal))" : ""
        guard let name = p.currentName else { return bytes }
        return bytes.isEmpty ? name : "\(bytes) · \(name)"
    }
}

private struct ProgressBar: View {
    let fraction: Double

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(Theme.hairline)
                if fraction > 0 { Capsule().fill(Theme.cipher).frame(width: geo.size.width * min(max(fraction, 0), 1)) }
            }
        }
        .frame(height: 4)
    }
}
