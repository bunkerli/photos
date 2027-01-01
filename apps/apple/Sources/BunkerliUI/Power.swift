import Foundation
import Network
import BunkerliKit
#if os(macOS)
import IOKit.ps
#else
import UIKit
#endif

/// Tells the core the power state (`PowerSource`): on the battery, and in Low Power Mode, now and
/// whenever either changes.
@MainActor
public final class PowerMonitor {
    private let app: VaultCore
    private var observers: [NSObjectProtocol] = []
    #if os(macOS)
    private var source: CFRunLoopSource?
    #endif

    public init(app: VaultCore) {
        self.app = app
        let center = NotificationCenter.default
        observers.append(center.addObserver(forName: .NSProcessInfoPowerStateDidChange, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.report() }
        })
        #if os(macOS)
        let context = Unmanaged.passUnretained(self).toOpaque()
        if let made = IOPSNotificationCreateRunLoopSource({ context in
            guard let context else { return }
            let me = Unmanaged<PowerMonitor>.fromOpaque(context).takeUnretainedValue()
            MainActor.assumeIsolated { me.report() }
        }, context)?.takeRetainedValue() {
            source = made
            CFRunLoopAddSource(CFRunLoopGetMain(), made, .defaultMode)
        }
        #else
        UIDevice.current.isBatteryMonitoringEnabled = true
        observers.append(center.addObserver(forName: UIDevice.batteryStateDidChangeNotification, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.report() }
        })
        #endif
        report()
    }

    public func stop() {
        #if os(macOS)
        if let source { CFRunLoopRemoveSource(CFRunLoopGetMain(), source, .defaultMode) }
        source = nil
        #endif
        observers.forEach { NotificationCenter.default.removeObserver($0) }
        observers = []
    }

    private var onBattery: Bool {
        #if os(macOS)
        let info = IOPSCopyPowerSourcesInfo()?.takeRetainedValue()
        let type = info.flatMap { IOPSGetProvidingPowerSourceType($0)?.takeUnretainedValue() as String? }
        return type == kIOPSBatteryPowerValue
        #else
        return UIDevice.current.batteryState == .unplugged
        #endif
    }

    private func report() {
        app.setPowerState(onBattery: onBattery, lowPower: ProcessInfo.processInfo.isLowPowerModeEnabled)
    }
}

/// Tells the core what the route out is (`HotspotMonitor`, `NetworkWake`): on the Mac, a hotspot
/// (the system marks a route expensive on a Personal Hotspot or a metered network, and Low Data
/// Mode counts too); on the phone, cellular data. When the network comes back it says so, which is
/// what tries a job again that failed for want of a connection.
public final class NetworkMonitor: @unchecked Sendable {
    private let monitor = NWPathMonitor()
    private let app: VaultCore
    private var satisfied = true

    public init(app: VaultCore) {
        self.app = app
        monitor.pathUpdateHandler = { [weak self] path in self?.report(path) }
        monitor.start(queue: DispatchQueue(label: "com.bunkerli.photos.network"))
    }

    public func stop() {
        monitor.cancel()
    }

    private func report(_ path: NWPath) {
        #if os(macOS)
        app.setNetworkState(onHotspot: path.isExpensive || path.isConstrained, onCellular: false)
        #else
        app.setNetworkState(onHotspot: false, onCellular: path.usesInterfaceType(.cellular) && !path.usesInterfaceType(.wifi))
        #endif
        let back = path.status == .satisfied && !satisfied
        satisfied = path.status == .satisfied
        if back { app.networkWoke() }
    }
}
