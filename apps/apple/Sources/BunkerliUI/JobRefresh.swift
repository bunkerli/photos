import SwiftUI
import BunkerliKit

public extension VaultCore {
    /// Asks `job` to run now and waits until that pass has ended; stops waiting (the job carries
    /// on) when the calling task is cancelled.
    func runNow(_ job: BackgroundJob) async {
        let ticket = CancelTicket()
        await withTaskCancellationHandler {
            await self.runJobNow(job: job, ticket: ticket)
        } onCancel: {
            ticket.cancel()
        }
    }
}

public extension View {
    /// A screen that shows the index `job` keeps: pull to refresh on the phone runs the job now
    /// and spins until the pass has ended, saying how far it has got. A screen without a watch of
    /// its own on the index passes `reload`, which runs after each pass of the job ends while the
    /// screen is shown.
    func refreshes(_ job: BackgroundJob, on core: VaultCore?, reload: (@MainActor () async -> Void)? = nil) -> some View {
        modifier(JobRefresh(source: .job(job, reload: reload), core: core))
    }

    /// A screen that shows what the store holds: pull to refresh on the phone runs `refresh` (asks
    /// the server for changes) and spins until it has ended, saying how many of the server's new
    /// commits have been fetched once the core counts them.
    func refreshesFromServer(on core: VaultCore?, refresh: @escaping @MainActor () async -> Void) -> some View {
        modifier(JobRefresh(source: .server(refresh), core: core))
    }
}

private final class JobWatcher: JobListener, @unchecked Sendable {
    let onProgress: @Sendable (UInt64, UInt64) -> Void
    let onEnd: @Sendable () -> Void

    init(progressed: @escaping @Sendable (UInt64, UInt64) -> Void, ended: @escaping @Sendable () -> Void) {
        onProgress = progressed
        onEnd = ended
    }

    func progressed(done: UInt64, total: UInt64) { onProgress(done, total) }
    func ended() { onEnd() }
}

private struct JobRefresh: ViewModifier {
    enum Source {
        case job(BackgroundJob, reload: (@MainActor () async -> Void)?)
        case server(@MainActor () async -> Void)
    }

    let source: Source
    let core: VaultCore?
    @State private var refreshing = false
    @State private var progress: PassProgress?

    struct PassProgress: Equatable {
        let done: UInt64
        let total: UInt64
    }

    private enum Event {
        case progressed(PassProgress)
        case ended
    }

    func body(content: Content) -> some View {
        content
            #if os(iOS)
            .refreshable {
                progress = nil
                refreshing = true
                switch source {
                case .job(let job, _): await core?.runNow(job)
                case .server(let refresh): await refresh()
                }
                refreshing = false
                progress = nil
            }
            .overlay(alignment: .bottom) {
                if refreshing, let progress, progress.total > 0 {
                    WorkCapsule(text: "\(verb) \(progress.done.formatted()) of \(progress.total.formatted()) changes").padding(.bottom, 20)
                }
            }
            #endif
            .task(id: core.map(ObjectIdentifier.init)) {
                guard let core else { return }
                let (events, feed) = AsyncStream<Event>.makeStream(bufferingPolicy: .bufferingNewest(8))
                let watcher = JobWatcher(progressed: { feed.yield(.progressed(PassProgress(done: $0, total: $1))) }, ended: { feed.yield(.ended) })
                let watch = switch source {
                case .job(let job, _): core.watchJob(job: job, listener: watcher)
                case .server: core.watchCatchUp(listener: watcher)
                }
                defer { watch.close() }
                for await event in events {
                    switch (event, source) {
                    case (.progressed(let now), _): progress = now
                    case (.ended, .job(_, let reload)): await reload?()
                    case (.ended, .server): progress = nil
                    }
                }
            }
    }

    private var verb: String {
        if case .server = source { "Fetching" } else { "Processing" }
    }
}
