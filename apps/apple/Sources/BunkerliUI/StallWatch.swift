import Foundation
import BunkerliKit
#if os(iOS)
import UIKit
#else
import AppKit
#endif

/// Dev runs only: a thread of its own asks the main thread to answer every 50 ms and logs
/// `STALL main thread blocked <ms> ms` whenever an answer took `reportMs` or longer, so the UI
/// tests can fail a step that blocked the main thread. A wait that began before the app first
/// became active is logged as `STALL at launch <ms> ms`, which the tests do not fail on: launch
/// time is its own measure. On iOS a wait that spans a stay in the background (where the system
/// suspends the app) is not counted. Once a wait passes `reportMs` the main thread's stack is
/// sampled, and its frames follow the STALL line (`  at <image> <symbol>`). A call into the core
/// made on the main thread that takes `slowFfiMs` or longer is logged as
/// `SLOW FFI on main <method> (bindings line <n>) <ms> ms`: the main thread may only read what the
/// core has already worked out.
enum StallWatch {
    static let reportMs: UInt64 = 100
    static let slowFfiMs: UInt64 = 2
    private static let lock = NSLock()
    nonisolated(unsafe) private static var epoch = 0
    nonisolated(unsafe) private static var background = false
    nonisolated(unsafe) private static var launched = false

    static func start() {
        FfiTiming.onMain = { function, line, nanos in
            let ms = nanos / 1_000_000
            if ms >= slowFfiMs { Log.warn("SLOW FFI on main \(function) (bindings line \(line)) \(ms) ms") }
        }
        if Thread.isMainThread { MainStack.thread = mach_thread_self() } else { DispatchQueue.main.async { MainStack.thread = mach_thread_self() } }
        let center = NotificationCenter.default
        #if os(iOS)
        center.addObserver(forName: UIApplication.didBecomeActiveNotification, object: nil, queue: nil) { _ in becameActive() }
        #else
        center.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: nil) { _ in becameActive() }
        center.addObserver(forName: NSApplication.didFinishLaunchingNotification, object: nil, queue: nil) { _ in becameActive() }
        #endif
        #if os(iOS)
        center.addObserver(forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: nil) { _ in moved(toBackground: true) }
        center.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: nil) { _ in moved(toBackground: false) }
        #endif
        let thread = Thread { watch() }
        thread.name = "bunkerli.stall-watch"
        thread.qualityOfService = .userInteractive
        thread.start()
    }

    private static func moved(toBackground: Bool) {
        lock.lock()
        background = toBackground
        epoch += 1
        lock.unlock()
    }

    private static func becameActive() {
        lock.lock()
        launched = true
        lock.unlock()
    }

    private static func state() -> (epoch: Int, background: Bool, launched: Bool) {
        lock.lock()
        defer { lock.unlock() }
        return (epoch, background, launched)
    }

    private static func watch() {
        let answered = DispatchSemaphore(value: 0)
        while true {
            Thread.sleep(forTimeInterval: 0.05)
            let before = state()
            if before.background { continue }
            let sent = DispatchTime.now().uptimeNanoseconds
            DispatchQueue.main.async { answered.signal() }
            var frames: [String] = []
            if answered.wait(timeout: .now() + .milliseconds(Int(reportMs))) == .timedOut {
                frames = MainStack.sample()
                answered.wait()
            }
            let ms = (DispatchTime.now().uptimeNanoseconds - sent) / 1_000_000
            guard ms >= reportMs, state().epoch == before.epoch else { continue }
            let head = before.launched ? "STALL main thread blocked \(ms) ms" : "STALL at launch \(ms) ms"
            Log.warn(([head] + frames.map { "  at \($0)" }).joined(separator: "\n"))
        }
    }
}

/// The main thread's stack, read from another thread: the main thread is suspended only while its
/// registers and frame records are copied into a buffer made beforehand (nothing may allocate then,
/// since the main thread can hold the allocator's lock), then the return addresses are named.
enum MainStack {
    nonisolated(unsafe) static var thread: thread_act_t = 0
    private static let capacity = 48
    nonisolated(unsafe) private static let buffer = UnsafeMutablePointer<UInt>.allocate(capacity: capacity)
    private static let demangle: (@convention(c) (UnsafePointer<CChar>?, Int, UnsafeMutablePointer<CChar>?, UnsafeMutablePointer<Int>?, UInt32) -> UnsafeMutablePointer<CChar>?)? = {
        guard let f = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "swift_demangle") else { return nil }
        return unsafeBitCast(f, to: (@convention(c) (UnsafePointer<CChar>?, Int, UnsafeMutablePointer<CChar>?, UnsafeMutablePointer<Int>?, UInt32) -> UnsafeMutablePointer<CChar>?).self)
    }()

    static func sample() -> [String] {
        #if arch(arm64)
        let count = copy()
        return (0..<count).map { name(buffer[$0]) }
        #else
        return []
        #endif
    }

    #if arch(arm64)
    private static func copy() -> Int {
        let out = buffer, max = capacity, thread = thread
        guard thread != 0, thread_suspend(thread) == KERN_SUCCESS else { return 0 }
        defer { thread_resume(thread) }
        var state = arm_thread_state64_t()
        var stateCount = mach_msg_type_number_t(MemoryLayout<arm_thread_state64_t>.size / MemoryLayout<natural_t>.size)
        let read = withUnsafeMutablePointer(to: &state) {
            $0.withMemoryRebound(to: natural_t.self, capacity: Int(stateCount)) { thread_get_state(thread, ARM_THREAD_STATE64, $0, &stateCount) }
        }
        guard read == KERN_SUCCESS else { return 0 }
        out[0] = strip(UInt(state.__pc))
        out[1] = strip(UInt(state.__lr))
        var n = 2
        var fp = UInt(state.__fp)
        var record: (UInt, UInt) = (0, 0)
        while n < max, fp != 0, fp % 8 == 0 {
            var size = vm_size_t(0)
            let ok = withUnsafeMutablePointer(to: &record) {
                vm_read_overwrite(mach_task_self_, vm_address_t(fp), vm_size_t(MemoryLayout<(UInt, UInt)>.size), vm_address_t(UInt(bitPattern: $0)), &size)
            }
            guard ok == KERN_SUCCESS, record.1 != 0 else { break }
            out[n] = strip(record.1)
            n += 1
            guard record.0 > fp else { break }
            fp = record.0
        }
        return n
    }

    /// Drops the pointer-authentication bits a system framework signs its return addresses with.
    private static func strip(_ address: UInt) -> UInt { address & 0x0000_7FFF_FFFF_FFFF }
    #endif

    private static func name(_ address: UInt) -> String {
        var info = Dl_info()
        guard dladdr(UnsafeRawPointer(bitPattern: address), &info) != 0 else { return String(address, radix: 16) }
        let image = info.dli_fname.map { (String(cString: $0) as NSString).lastPathComponent } ?? "?"
        guard let symbol = info.dli_sname else { return "\(image) 0x\(String(address, radix: 16))" }
        if let demangle, let plain = demangle(symbol, strlen(symbol), nil, nil, 0) {
            defer { free(plain) }
            return "\(image) \(String(cString: plain))"
        }
        return "\(image) \(String(cString: symbol))"
    }
}
