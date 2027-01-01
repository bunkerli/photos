#if os(iOS)
import BunkerliKit
import UIKit

/// Lets go of the vaults' files while the app is in the background (`suspendVaults`). iOS ends a
/// suspended app that holds a lock on a file in a shared container (0xdead10cc), and both apps
/// keep their vaults in one, so without this the app was ended in the background and opened at
/// its first screen next time. The work runs in a background task; when the task's time runs out
/// the core stops waiting. A processing window counts as being in the foreground.
@MainActor
enum Suspension {
    /// Nil until the first notification: read from the application then.
    private static var foreground: Bool?
    private static var windows = 0
    private static var suspended = false
    private static var ticket: CancelTicket?
    private static var task = UIBackgroundTaskIdentifier.invalid
    private static var last: Task<Void, Never>?
    private static var observers: [NSObjectProtocol] = []

    static func install() {
        guard observers.isEmpty else { return }
        let center = NotificationCenter.default
        observers = [
            center.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main) { _ in
                MainActor.assumeIsolated { set(foreground: false) }
            },
            center.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { _ in
                MainActor.assumeIsolated { set(foreground: true) }
            },
        ]
    }

    /// A processing window begins: the vaults work as in the foreground until `windowEnded`.
    static func windowBegan() async {
        windows += 1
        await apply().value
    }

    /// Resolves once the vaults have let go again, if the app is still in the background.
    static func windowEnded() async {
        windows -= 1
        await apply().value
    }

    private static func set(foreground value: Bool) {
        foreground = value
        apply()
    }

    private static var awake: Bool {
        windows > 0 || (foreground ?? (UIApplication.shared.applicationState != .background))
    }

    /// Suspends or resumes the vaults to match `awake`, after whatever the last change started.
    @discardableResult
    private static func apply() -> Task<Void, Never> {
        ticket?.cancel()
        ticket = nil
        let previous = last
        let next: Task<Void, Never>
        if awake {
            endTask()
            guard suspended else { return Task {} }
            suspended = false
            next = Task {
                await previous?.value
                await resumeVaults()
            }
        } else {
            let ticket = CancelTicket()
            self.ticket = ticket
            suspended = true
            if task == .invalid {
                task = UIApplication.shared.beginBackgroundTask(withName: "Closing the vault") {
                    MainActor.assumeIsolated {
                        ticket.cancel()
                        endTask()
                    }
                }
            }
            next = Task {
                await previous?.value
                let done = await suspendVaults(ticket: ticket)
                if !done { Log.warn("background: the vault still had work when the time ran out") }
                if self.ticket === ticket { endTask() }
            }
        }
        last = next
        return next
    }

    private static func endTask() {
        guard task != .invalid else { return }
        UIApplication.shared.endBackgroundTask(task)
        task = .invalid
    }
}
#endif
