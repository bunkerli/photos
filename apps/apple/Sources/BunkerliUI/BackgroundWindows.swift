#if os(iOS)
import BackgroundTasks
import BunkerliKit
import UIKit

/// Asks iOS for processing windows while some job wants one (`wantsBackgroundWindow`), and runs
/// the job queue in each (`runBackgroundWindow`). iOS gives them when the phone is charging,
/// online and idle, usually overnight, never on our schedule. The request is made when the app
/// goes to the background and again at the start of every window; it is withdrawn when no job
/// wants one. A window opens the remembered vault itself when the system launched the app for it.
@MainActor
public final class BackgroundWindows {
    private static var current: (@MainActor () -> VaultCore?)?
    private static var open: (@MainActor () async -> VaultCore?)?
    private static var observer: NSObjectProtocol?

    private static var identifier: String { (Bundle.main.bundleIdentifier ?? "com.bunkerli") + ".jobs" }

    /// Must run before the app finishes launching (the `App`'s init). `current` is the open
    /// vault's core, if any; `open` returns it, opening the remembered vault first if needed.
    public static func register(current: @escaping @MainActor () -> VaultCore?, open: @escaping @MainActor () async -> VaultCore?) {
        self.current = current
        self.open = open
        Suspension.install()
        BGTaskScheduler.shared.register(forTaskWithIdentifier: identifier, using: .main) { task in
            MainActor.assumeIsolated {
                guard let task = task as? BGProcessingTask else {
                    task.setTaskCompleted(success: false)
                    return
                }
                handle(task)
            }
        }
        observer = NotificationCenter.default.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { update(current()) }
        }
    }

    /// Asks for a window when a job of `core` wants one, and withdraws the request otherwise.
    private static func update(_ core: VaultCore?) {
        let id = identifier
        Task.detached(priority: .utility) {
            if core?.wantsBackgroundWindow() == true {
                submit(id)
            } else {
                BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: id)
            }
        }
    }

    private nonisolated static func submit(_ id: String) {
        let request = BGProcessingTaskRequest(identifier: id)
        request.requiresExternalPower = true
        request.requiresNetworkConnectivity = true
        request.earliestBeginDate = Date(timeIntervalSinceNow: 15 * 60)
        do {
            try BGTaskScheduler.shared.submit(request)
        } catch {
            Log.warn("background window: could not ask for one: \(error)")
        }
    }

    private static func handle(_ task: BGProcessingTask) {
        submit(identifier)
        let window = Window(task)
        task.expirationHandler = { window.expire() }
        Task { @MainActor in
            Log.info("background window: started")
            await Suspension.windowBegan()
            guard let core = await open?() else {
                Log.info("background window: no vault to open")
                BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: identifier)
                await Suspension.windowEnded()
                window.finish(false)
                return
            }
            let ticket = window.ticket
            await core.runBackgroundWindow(ticket: ticket)
            Log.info("background window: done")
            update(core)
            await Suspension.windowEnded()
            window.finish(true)
        }
    }

    /// One window: completed once, when the queue is done or a few seconds after iOS asks for it
    /// back (the jobs stop between items when it does).
    private final class Window: @unchecked Sendable {
        let ticket = CancelTicket()
        private let task: BGProcessingTask
        private let lock = NSLock()
        private var done = false

        init(_ task: BGProcessingTask) {
            self.task = task
        }

        func expire() {
            Log.info("background window: ending")
            ticket.cancel()
            DispatchQueue.main.asyncAfter(deadline: .now() + 8) { self.finish(false) }
        }

        func finish(_ success: Bool) {
            lock.lock()
            let first = !done
            done = true
            lock.unlock()
            if first { task.setTaskCompleted(success: success) }
        }
    }
}
#endif
