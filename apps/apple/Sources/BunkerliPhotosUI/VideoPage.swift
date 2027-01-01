import BunkerliUI
import AVFoundation
#if os(macOS)
import AppKit
#else
import UIKit
#endif
import BunkerliKit
import SwiftUI

/// One video page's player (`_ViewerVideoPageState`): a moment after the page is landed on, the
/// start and the index of the clip are fetched and the player is opened without playing, so Play
/// starts at once. Leaving the page stops the fetching and lets the player go.
@MainActor
@Observable
final class VideoPlayback {
    let app: PhotosApp
    let key: String
    private(set) var player: AVPlayer?
    private(set) var ready = false
    private(set) var wantPlay = false
    private(set) var error: String?
    private(set) var muted = false
    private(set) var isPlaying = false
    private(set) var position: Double = 0
    private(set) var duration: Double = 0
    private(set) var buffered: Double = 0
    @ObservationIgnored private var current = false
    @ObservationIgnored private var preparing = false
    @ObservationIgnored private var prefetching = false
    @ObservationIgnored private var prefetch: Task<Void, Never>?
    @ObservationIgnored private var observations: [NSKeyValueObservation] = []
    @ObservationIgnored private var timeObserver: Any?

    init(app: PhotosApp, key: String) {
        self.app = app
        self.key = key
    }

    /// What the play button shows: the player's state once there is one, else whether Play was asked for.
    var playing: Bool { player != nil ? isPlaying : wantPlay }

    func appear() {
        current = true
        if app.core().prefetchAllowed() { schedulePrefetch() }
    }

    func disappear() {
        current = false
        stopPrefetch()
        release()
    }

    private func schedulePrefetch() {
        prefetch?.cancel()
        prefetch = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(250))
            guard let self, !Task.isCancelled, self.current, !ProcessInfo.processInfo.isLowPowerModeEnabled else { return }
            self.prefetching = true
            self.app.prefetchVideo(key: self.key)
            await self.prepare()
        }
    }

    private func stopPrefetch() {
        prefetch?.cancel()
        guard prefetching else { return }
        prefetching = false
        app.stopVideo(key: key)
    }

    /// Lets go of the player of a page that is no longer on screen; it opens again when it is.
    private func release() {
        wantPlay = false
        guard let player else { return }
        player.pause()
        if let timeObserver { player.removeTimeObserver(timeObserver) }
        timeObserver = nil
        observations = []
        self.player = nil
        ready = false
        isPlaying = false
    }

    func toggle() {
        if let player {
            if isPlaying {
                player.pause()
            } else {
                if duration > 0, position >= duration - 0.05 { player.seek(to: .zero) }
                player.play()
            }
            return
        }
        wantPlay = true
        error = nil
        Task { await prepare() }
    }

    func toggleMute() {
        muted.toggle()
        player?.isMuted = muted
    }

    func seek(to seconds: Double) {
        position = seconds
        player?.seek(to: CMTime(seconds: seconds, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero)
    }

    /// Opens the clip without starting it, unless Play has been asked for meanwhile.
    private func prepare() async {
        guard player == nil, !preparing else { return }
        preparing = true
        defer { preparing = false }
        let app = self.app, key = self.key
        do {
            let source = try await app.videoSource(key: key)
            guard current else { return }
            try await open(source)
        } catch {
            if wantPlay { self.error = "This video can't be played: \(PhotosModel.describe(error))" }
        }
    }

    /// Plays `source`. If it is a stream that can't be opened, the whole file is downloaded and
    /// played instead.
    private func open(_ source: ClipSourceInfo) async throws {
        let url = source.isUrl ? URL(string: source.location)! : URL(fileURLWithPath: source.location)
        var asset = AVURLAsset(url: url)
        var length: CMTime
        do {
            length = try await asset.load(.duration)
        } catch {
            guard source.isUrl else { throw error }
            Log.info("video \(key): the stream could not be opened, downloading it whole: \(error.localizedDescription)")
            let app = self.app, key = self.key
            let path = try await app.original(key: key)
            asset = AVURLAsset(url: URL(fileURLWithPath: path))
            length = try await asset.load(.duration)
        }
        guard current, player == nil else { return }
        let item = AVPlayerItem(asset: asset)
        let player = AVPlayer(playerItem: item)
        player.isMuted = muted
        duration = length.isNumeric ? length.seconds : 0
        observe(player, item)
        self.player = player
        if wantPlay { player.play() }
    }

    private func observe(_ player: AVPlayer, _ item: AVPlayerItem) {
        observations = [
            item.observe(\.status, options: [.initial, .new]) { [weak self] item, _ in
                let status = item.status
                let failure = item.error?.localizedDescription
                Task { @MainActor in self?.itemStatus(status, failure) }
            },
            item.observe(\.loadedTimeRanges, options: [.new]) { [weak self] item, _ in
                let ranges = item.loadedTimeRanges.map { $0.timeRangeValue }
                Task { @MainActor in self?.updateBuffered(ranges) }
            },
            player.observe(\.timeControlStatus, options: [.initial, .new]) { [weak self] player, _ in
                let status = player.timeControlStatus
                Task { @MainActor in self?.isPlaying = status != .paused }
            },
        ]
        timeObserver = player.addPeriodicTimeObserver(forInterval: CMTime(value: 1, timescale: 10), queue: .main) { [weak self] time in
            MainActor.assumeIsolated {
                guard let self, time.isNumeric else { return }
                self.position = time.seconds
                if let ranges = self.player?.currentItem?.loadedTimeRanges.map({ $0.timeRangeValue }) { self.updateBuffered(ranges) }
            }
        }
    }

    private func itemStatus(_ status: AVPlayerItem.Status, _ failure: String?) {
        switch status {
        case .readyToPlay:
            if !ready { Log.info("video \(key): ready to play") }
            ready = true
            if let length = player?.currentItem?.duration, length.isNumeric { duration = length.seconds }
        case .failed:
            if wantPlay { error = "This video can't be played: \(failure ?? "unknown error")" }
        default:
            break
        }
    }

    /// How far into the clip what has loaded reaches from the playing position.
    private func updateBuffered(_ ranges: [CMTimeRange]) {
        let spans = ranges.map { ($0.start.seconds, $0.end.seconds) }
        buffered = spans.first { $0.0 <= position + 0.5 && position <= $0.1 }?.1 ?? spans.last?.1 ?? 0
    }
}

/// A video in the viewer (`ViewerVideoPage`): its poster with the controls already showing, the
/// player over it once it can draw. Clicking the picture pauses and resumes.
struct VideoPage: View {
    let app: PhotosApp
    let photo: PhotoInfo
    let poster: PlatformImage?
    let bottomInset: CGFloat
    let disableHdr: Bool
    /// A tap on the picture while there is no player yet (the phone shows or hides its controls).
    var onTap: (() -> Void)? = nil
    var onZoom: (Bool) -> Void = { _ in }
    @State private var playback: VideoPlayback

    init(app: PhotosApp, photo: PhotoInfo, poster: PlatformImage?, bottomInset: CGFloat, disableHdr: Bool, onTap: (() -> Void)? = nil, onZoom: @escaping (Bool) -> Void = { _ in }) {
        self.onTap = onTap
        self.onZoom = onZoom
        self.app = app
        self.photo = photo
        self.poster = poster
        self.bottomInset = bottomInset
        self.disableHdr = disableHdr
        _playback = State(initialValue: VideoPlayback(app: app, key: photo.key))
    }

    var body: some View {
        ZStack(alignment: .bottom) {
            ZoomVideo(player: playback.ready ? playback.player : nil, poster: poster, disableHdr: disableHdr, onZoom: onZoom) {
                if playback.player != nil { playback.toggle() } else { onTap?() }
            }
            VStack(spacing: Theme.Space.sm) {
                if let error = playback.error {
                    Text(error).font(Theme.Text.caption).foregroundStyle(Theme.alert).multilineTextAlignment(.center)
                        .padding(.horizontal, Theme.Space.xl - Theme.Space.lg)
                }
                VideoControls(playing: playback.playing, position: playback.position, duration: playback.duration, buffered: playback.buffered,
                              muted: playback.muted, onToggle: playback.toggle, onMute: playback.toggleMute, onSeek: playback.seek)
            }
            .padding(.horizontal, Theme.Space.lg)
            .padding(.bottom, bottomInset + Theme.Space.lg)
        }
        .onAppear {
            playback.appear()
            if DevArgs.all.contains("--play") { playback.toggle() }
        }
        .onDisappear { playback.disappear() }
    }
}

/// A video's controls (`ViewerVideoControls`): play/pause, the time played and a scrubber, on a
/// dark bar over the bottom of the picture. Dragging the scrubber seeks as it goes; what has
/// loaded is drawn in a lighter shade behind the played part.
struct VideoControls: View {
    let playing: Bool
    let position: Double
    let duration: Double
    let buffered: Double
    let muted: Bool
    let onToggle: () -> Void
    let onMute: () -> Void
    let onSeek: (Double) -> Void
    @State private var scrub: Double?

    static func time(_ seconds: Double) -> String {
        let total = Int(seconds.isFinite ? max(0, seconds) : 0)
        let s = String(format: "%02d", total % 60)
        let m = (total / 60) % 60
        let h = total / 3600
        return h > 0 ? "\(h):\(String(format: "%02d", m)):\(s)" : "\(m):\(s)"
    }

    var body: some View {
        let played = duration > 0 ? position / duration : 0
        let fraction = min(max(scrub ?? played, 0), 1)
        let loaded = duration > 0 ? min(max(buffered / duration, 0), 1) : 0
        HStack(spacing: 0) {
            iconButton(playing ? "pause.fill" : "play.fill", label: playing ? "Pause" : "Play", action: onToggle)
            Text(Self.time(duration * fraction)).font(Theme.Text.data).foregroundStyle(Theme.onScrim)
            Spacer().frame(width: Theme.Space.md)
            GeometryReader { box in
                let width = box.size.width
                ZStack(alignment: .leading) {
                    Capsule().fill(Theme.onScrimHairline).frame(height: 4)
                    Capsule().fill(Theme.onScrim.opacity(0.4)).frame(width: width * loaded, height: 4)
                    Capsule().fill(Theme.cipher).frame(width: width * fraction, height: 4)
                }
                .frame(maxHeight: .infinity)
                .contentShape(Rectangle())
                .gesture(DragGesture(minimumDistance: 0)
                    .onChanged { seek($0.location.x, width) }
                    .onEnded { _ in scrub = nil })
            }
            .frame(height: 40)
            Spacer().frame(width: Theme.Space.md)
            Text(Self.time(duration)).font(Theme.Text.data).foregroundStyle(Theme.onScrim.opacity(0.7))
            iconButton(muted ? "speaker.slash.fill" : "speaker.wave.2.fill", label: muted ? "Unmute" : "Mute", action: onMute)
        }
        .padding(.trailing, Theme.Space.xs)
        .frame(height: 40)
        .background(Capsule().fill(Theme.scrim))
        .overlay(Capsule().strokeBorder(Theme.onScrimHairline, lineWidth: 1))
        .frame(maxWidth: 560)
    }

    private func seek(_ x: Double, _ width: Double) {
        guard width > 0 else { return }
        let to = min(max(x / width, 0), 1)
        scrub = to
        onSeek(duration * to)
    }

    private func iconButton(_ symbol: String, label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.app(size: 15)).foregroundStyle(Theme.onScrim)
                .frame(width: 40, height: 40).contentShape(Rectangle())
        }
        .buttonStyle(.plain).help(label).accessibilityLabel(label)
    }
}

#if os(macOS)
/// The picture of a video page: the poster, then the player once it can draw, pinch-zoomable up
/// to 6x like a photo. A click is handed to `onClick`.
struct ZoomVideo: NSViewRepresentable {
    let player: AVPlayer?
    let poster: PlatformImage?
    let disableHdr: Bool
    var onZoom: (Bool) -> Void = { _ in }
    let onClick: () -> Void

    func makeNSView(context: Context) -> ZoomVideoScroll { ZoomVideoScroll() }

    func updateNSView(_ view: ZoomVideoScroll, context: Context) {
        view.onClick = onClick
        view.canvas.show(player: player, poster: poster, disableHdr: disableHdr)
    }

    static func dismantleNSView(_ view: ZoomVideoScroll, coordinator: ()) { view.canvas.show(player: nil, poster: nil, disableHdr: false) }
}

final class ZoomVideoScroll: NSScrollView {
    let canvas = VideoCanvas()
    var onClick: () -> Void = {}

    init() {
        super.init(frame: .zero)
        allowsMagnification = true
        minMagnification = 1
        maxMagnification = 6
        hasHorizontalScroller = false
        hasVerticalScroller = false
        drawsBackground = false
        documentView = canvas
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        canvas.frame = NSRect(origin: .zero, size: contentSize)
    }

    override func mouseDown(with event: NSEvent) {
        if event.clickCount == 1 { onClick() }
    }
}

#else
/// The picture of a video page on iOS: the poster, then the player once it can draw, pinch and
/// double-tap zoomable like a photo; a tap is handed to `onClick`.
struct ZoomVideo: UIViewRepresentable {
    let player: AVPlayer?
    let poster: PlatformImage?
    let disableHdr: Bool
    var onZoom: (Bool) -> Void = { _ in }
    let onClick: () -> Void

    func makeUIView(context: Context) -> ZoomScrollView { ZoomScrollView(content: VideoCanvas()) }

    func updateUIView(_ view: ZoomScrollView, context: Context) {
        view.onTap = onClick
        view.onZoom = onZoom
        (view.content as? VideoCanvas)?.show(player: player, poster: poster, disableHdr: disableHdr)
    }

    static func dismantleUIView(_ view: ZoomScrollView, coordinator: ()) { (view.content as? VideoCanvas)?.show(player: nil, poster: nil, disableHdr: false) }
}
#endif

final class VideoCanvas: LayerView {
    private let posterLayer = CALayer()
    private let playerLayer = AVPlayerLayer()

    override init(frame: CGRect) {
        super.init(frame: frame)
        posterLayer.contentsGravity = .resizeAspect
        playerLayer.videoGravity = .resizeAspect
        root.addSublayer(posterLayer)
        root.addSublayer(playerLayer)
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layoutLayers() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        posterLayer.frame = bounds
        playerLayer.frame = bounds
        CATransaction.commit()
    }

    func show(player: AVPlayer?, poster: PlatformImage?, disableHdr: Bool) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if playerLayer.player !== player { playerLayer.player = player }
        if #available(macOS 26.0, iOS 26.0, *) { playerLayer.preferredDynamicRange = disableHdr ? .standard : .high }
        posterLayer.contents = player == nil ? poster?.cgImageValue : nil
        posterLayer.contentsScale = displayScale
        CATransaction.commit()
    }
}
