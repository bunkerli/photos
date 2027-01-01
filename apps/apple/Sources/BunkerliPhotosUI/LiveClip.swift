import BunkerliUI
import AVFoundation
import BunkerliKit
import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// A live photo's motion clip on its viewer page (`_clip*` of `PhotoPage`): fetched once the photo is
/// up (not in Low Power Mode), played from the start while the photo is held, and put away when it
/// is let go or ends. Holding before it is fetched plays it as soon as it is, if it is still held.
@MainActor
@Observable
final class LiveClip {
    private(set) var clip = ClipState.undefined
    private(set) var player: AVPlayer?
    private(set) var showing = false
    @ObservationIgnored private var path: String?
    @ObservationIgnored private var fetching: Task<String?, Never>?
    @ObservationIgnored private var held = false
    @ObservationIgnored private var ended: NSObjectProtocol?

    /// What the live tag says, from the core's word that the photo is live and the clip's state:
    /// nothing for a photo that is not live or whose clip could not be had; in Low Power Mode the
    /// clip is not fetched ahead, so the tag asks for a tap.
    func label(isLive: Bool) -> String? {
        guard isLive else { return nil }
        if showing { return "Playing" }
        switch clip {
        case .loaded: return "Live"
        case .failed: return nil
        case .loading: return "Loading live"
        case .undefined: return ProcessInfo.processInfo.isLowPowerModeEnabled ? "Tap to load" : "Loading live"
        }
    }

    var needsTap: Bool { clip == .undefined && ProcessInfo.processInfo.isLowPowerModeEnabled }

    /// A tap on the tag: fetches the clip even in Low Power Mode.
    func load(app: PhotosApp, key: String) {
        guard path == nil, fetching == nil else { return }
        Task { _ = await fetch(app: app, key: key) }
    }

    /// Starts fetching the clip so a hold plays at once.
    func prefetch(app: PhotosApp, key: String) {
        guard path == nil, fetching == nil, !ProcessInfo.processInfo.isLowPowerModeEnabled else { return }
        Task { _ = await fetch(app: app, key: key) }
    }

    private func fetch(app: PhotosApp, key: String) async -> String? {
        if let path { return path }
        if let fetching { return await fetching.value }
        clip = .loading
        let task = Task { (try? await app.liveClip(key: key)) ?? nil }
        fetching = task
        let found = await task.value
        fetching = nil
        if let found {
            path = found
            clip = .loaded
            playIfHeld()
        } else {
            clip = .failed
        }
        return found
    }

    /// The photo is being held: play the clip from the start for as long as it is, as soon as it is here.
    func press(app: PhotosApp, key: String) {
        held = true
        if path != nil { playIfHeld(); return }
        Task { _ = await fetch(app: app, key: key) }
    }

    private func playIfHeld() {
        guard held, !showing, let path else { return }
        if player == nil { open(URL(fileURLWithPath: path)) }
        guard let player else { return }
        Task {
            await player.seek(to: .zero)
            guard held, !showing else { return }
            player.play()
            showing = true
        }
    }

    /// The hold ended.
    func release() {
        held = false
        player?.pause()
        showing = false
    }

    private func open(_ url: URL) {
        let item = AVPlayerItem(url: url)
        let player = AVPlayer(playerItem: item)
        player.actionAtItemEnd = .pause
        ended = NotificationCenter.default.addObserver(forName: .AVPlayerItemDidPlayToEndTime, object: item, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.showing = false }
        }
        self.player = player
    }

    func stop() {
        release()
        player = nil
        if let ended { NotificationCenter.default.removeObserver(ended) }
        ended = nil
    }
}

#if os(macOS)
/// The clip drawn over the photo while it plays.
struct LiveClipSurface: NSViewRepresentable {
    let player: AVPlayer?
    func makeNSView(context: Context) -> VideoCanvas { VideoCanvas() }
    func updateNSView(_ view: VideoCanvas, context: Context) { view.show(player: player, poster: nil, disableHdr: false) }
}
#else
struct LiveClipSurface: UIViewRepresentable {
    let player: AVPlayer?
    func makeUIView(context: Context) -> VideoCanvas { VideoCanvas() }
    func updateUIView(_ view: VideoCanvas, context: Context) { view.show(player: player, poster: nil, disableHdr: false) }
}
#endif
