import Foundation
import os
import BunkerliKit

/// The app's log: stderr (shown when the app is run from a terminal; a dev run's `--log-file <path>` appends it to a file) and the unified log (`log stream --predicate
/// 'subsystem == "com.bunkerli.photos"'`). The Rust core writes to the same stderr. Messages
/// carry file, album and folder names, so the unified log keeps them private (redacted unless a
/// debugger or a logging profile asks).
public enum Log {
    private static let logger = Logger(subsystem: "com.bunkerli.photos", category: "app")
    private static let started: Void = {
        if DevArgs.isDev, let i = DevArgs.all.firstIndex(of: "--log-file"), i + 1 < DevArgs.all.count {
            let path = DevArgs.all[i + 1]
            try? FileManager.default.createDirectory(atPath: (path as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
            freopen(path, "a", stderr)
        }
        initLogging(level: level)
        if DevArgs.isDev { StallWatch.start() }
    }()
    /// The most detailed level written (1 error … 5 trace; `BUNKERLI_LOG`, info when not set).
    private static let level = ProcessInfo.processInfo.environment["BUNKERLI_LOG"].flatMap(UInt8.init) ?? 3
    private static var debugging: Bool { level >= 4 }
    private static let clock: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm:ss.SSS"
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "UTC")
        return f
    }()

    public static func start() { _ = started }

    public static func info(_ message: String) { write("INFO", message); logger.info("\(message, privacy: .private)") }
    public static func warn(_ message: String) { write("WARN", message); logger.warning("\(message, privacy: .private)") }
    public static func error(_ message: String) { write("ERROR", message); logger.error("\(message, privacy: .private)") }

    // LAUNCHDBG: launch milestones, in ms since the process started, written only at debug level (`BUNKERLI_LOG=4`); public so Console.app shows them on a device
    private static let processStart: Date = {
        var info = kinfo_proc()
        var size = MemoryLayout<kinfo_proc>.size
        var mib: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid()]
        guard sysctl(&mib, 4, &info, &size, nil, 0) == 0 else { return Date() }
        let t = info.kp_proc.p_starttime
        return Date(timeIntervalSince1970: Double(t.tv_sec) + Double(t.tv_usec) / 1_000_000)
    }()
    public static func launch(_ message: @autoclosure () -> String) {
        guard debugging else { return }
        let line = "LAUNCHDBG +\(Int(Date().timeIntervalSince(processStart) * 1000))ms \(message())"
        write("DEBUG", line)
        logger.debug("\(line, privacy: .public)")
    }

    // LAUNCHDBG: reports every stall of the main thread over 100 ms during the first 20 s
    @MainActor public static func watchMainThread() {
        guard debugging else { return }
        Task { @MainActor in
            var last = Date()
            while Date().timeIntervalSince(processStart) < 20 {
                try? await Task.sleep(for: .milliseconds(20))
                let gap = Int(Date().timeIntervalSince(last) * 1000)
                if gap > 100 { launch("main thread stalled \(gap)ms") }
                last = Date()
            }
        }
    }

    private static func write(_ level: String, _ message: String) {
        let line = "\(clock.string(from: Date())) UTC \(level.padding(toLength: 5, withPad: " ", startingAt: 0)) app: \(message)\n"
        FileHandle.standardError.write(Data(line.utf8))
    }
}
