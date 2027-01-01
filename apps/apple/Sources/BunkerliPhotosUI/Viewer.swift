import BunkerliUI
import AVKit
#if os(macOS)
import AppKit
#else
import UIKit
#endif
import ImageIO
import BunkerliKit
import SwiftUI

/// The sink of one viewer download.
final class OriginalWaiter: OriginalSink, @unchecked Sendable {
    let onStart: @Sendable () -> Void
    let onDone: @Sendable (String?, String?) -> Void
    init(onStart: @escaping @Sendable () -> Void, onDone: @escaping @Sendable (String?, String?) -> Void) { self.onStart = onStart; self.onDone = onDone }
    func started() { onStart() }
    func loaded(path: String) { onDone(path, nil) }
    func failed(message: String) { onDone(nil, message) }
    func withheld() { onDone(nil, Self.withheldMark) }
    /// What `onDone` hears for a photo in Hidden asked for from another library.
    static let withheldMark = "withheld"
}

/// Stands in for a photo that is in the Hidden library now, seen from another library.
struct WithheldPhoto: View {
    var body: some View {
        Image(systemName: "eye.slash").font(.app(size: 34, weight: .light)).foregroundStyle(Theme.inkFaint)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .accessibilityLabel("In Hidden")
    }
}

enum HdrState { case undefined, sdr, hdr }
enum ClipState { case undefined, loading, loaded, failed }

/// What one page of the viewer has: the thumbnail at once, the original when it has downloaded.
@MainActor
@Observable
final class PageState {
    var thumb: PlatformImage?
    var original: PlatformImage?
    var originalPath: String?
    var failure: String?
    /// In the Hidden library now and asked for from another: a placeholder is shown instead.
    var withheld = false
    var started = false
    /// Whether the original is HDR, read from its header once the file is on disk.
    var hdrState = HdrState.undefined
    /// The photo's stack, for the strip under it.
    var members: [PhotoInfo] = []
    /// The motion clip, for a live photo.
    let live = LiveClip()

    var hdr: Bool { hdrState == .hdr }
    private var decodedTurns = -1
    private var decodedHdrAllowed = true
    private var ticket: TileTicket?
    private var task: Task<Void, Never>?

    /// `high` for the page on screen: only it is decoded; a neighbour only downloads. A video only
    /// has its poster: it streams when played (`VideoPlayback`).
    func load(model: PhotosModel, key: String, high: Bool, hold: NeighbourHold?, turns: Int = 0, video: Bool = false) {
        task?.cancel()
        task = Task { [weak self] in
            await self?.perform(model: model, key: key, high: high, hold: hold, turns: turns, video: video)
        }
    }

    /// `load`, run by the caller's own task: cancelling that task (the page left the neighbourhood
    /// of the one on show) cancels the thumbnail and the download, and the hold is let go however
    /// this ends.
    func perform(model: PhotosModel, key: String, high: Bool, hold: NeighbourHold?, turns: Int = 0, video: Bool = false, thumbOnly: Bool = false) async {
        defer { hold?.release() }
        guard let app = model.app else { return }
        failure = nil
        let hdrAllowed = !model.deviceSettings.disableHdr
        if thumb == nil, let t = await loadThumbnail(app: app, key: key, side: 1200) { thumb = t }
        guard !Task.isCancelled, !video, !thumbOnly else { return }
        await fetchOriginal(app: app, key: key, high: high, hold: hold, turns: turns & 3, hdrAllowed: hdrAllowed)
    }

    private func fetchOriginal(app: PhotosApp, key: String, high: Bool, hold: NeighbourHold?, turns: Int, hdrAllowed: Bool) async {
        if original != nil && decodedTurns == turns && decodedHdrAllowed == hdrAllowed { hold?.release(); return }
        if let path = originalPath, high {
            hold?.release()
            await probeHdr(path)
            await show(path, key: key, turns: turns, hdrAllowed: hdrAllowed)
            return
        }
        var t: TileTicket?
        let result: (String?, String?) = await withTaskCancellationHandler {
            await withCheckedContinuation { (c: CheckedContinuation<(String?, String?), Never>) in
                let waiter = OriginalWaiter(onStart: { [weak self] in Task { @MainActor in self?.started = true } }, onDone: { path, error in c.resume(returning: (path, error)) })
                t = app.requestOriginal(key: key, high: high, sink: waiter)
                ticket = t
            }
        } onCancel: { t?.cancel() }
        hold?.release()
        guard !Task.isCancelled else { return }
        if let path = result.0 {
            originalPath = path
            await probeHdr(path)
            if high { await show(path, key: key, turns: turns, hdrAllowed: hdrAllowed) }
        } else if result.1 == OriginalWaiter.withheldMark {
            withheld = true
        } else {
            Log.error("viewer \(key): \(result.1 ?? "no original")")
            failure = "Tap to retry"
        }
    }

    /// Whether the file is HDR, read from its header as soon as it is on disk, so the tag does not wait for the decode.
    private func probeHdr(_ path: String) async {
        guard hdrState == .undefined else { return }
        let capable = await Task.detached(priority: .utility) { () -> Bool in
            guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil) else { return false }
            return ViewerPicture.isHDR(source)
        }.value
        guard !Task.isCancelled else { return }
        hdrState = capable ? .hdr : .sdr
    }

    /// Decodes the original off the main thread, one at a time, skipped if the page has moved on.
    private func show(_ path: String, key: String, turns: Int, hdrAllowed: Bool) async {
        let alive = DecodeTicket()
        let decoded = await withTaskCancellationHandler {
            await withCheckedContinuation { (c: CheckedContinuation<ViewerPicture?, Never>) in
                ViewerPicture.queue.async {
                    c.resume(returning: alive.cancelled ? nil : ViewerPicture.decode(path: path, turns: turns, hdrAllowed: hdrAllowed))
                }
            }
        } onCancel: { alive.cancel() }
        guard !Task.isCancelled else { return }
        guard let decoded else {
            Log.error("viewer \(key): could not decode the original at \(path)")
            failure = "Tap to retry"
            return
        }
        decodedTurns = turns
        decodedHdrAllowed = hdrAllowed
        withAnimation(.easeOut(duration: 0.25)) {
            original = decoded.image
            hdrState = decoded.capable ? .hdr : .sdr
        }
    }

    func stop() {
        task?.cancel()
        ticket?.cancel()
        live.stop()
    }

    /// Lets go of the pictures (the memory) and keeps what is known about the photo.
    func releasePictures() {
        stop()
        thumb = nil
        original = nil
        originalPath = nil
        decodedTurns = -1
    }

    /// The stack's members, off the main thread.
    func loadStack(app: PhotosApp, key: String, stacked: Bool) async {
        guard stacked else { if !members.isEmpty { members = [] }; return }
        let found = app.stackMembers(key: key)
        guard !Task.isCancelled else { return }
        members = found
    }

}

/// The viewer's pages by photo, kept while it is open; the ones least recently on show are let go
/// so a long swipe through the timeline does not hold every picture.
@MainActor
final class PageStore {
    private static let limit = 50
    private static let withPictures = 12
    private var pages: [String: PageState] = [:]
    private var order: [String] = []

    func state(_ key: String) -> PageState {
        if let s = pages[key] {
            if order.last != key, let i = order.firstIndex(of: key) { order.append(order.remove(at: i)) }
            return s
        }
        let s = PageState()
        pages[key] = s
        order.append(key)
        if order.count > Self.limit {
            let old = order.removeFirst()
            pages[old]?.stop()
            pages[old] = nil
        }
        if order.count > Self.withPictures { pages[order[order.count - 1 - Self.withPictures]]?.releasePictures() }
        return s
    }
}

#if os(macOS)
/// An image that can be zoomed up to 6x with a pinch, and panned.
struct ZoomImage: NSViewRepresentable {
    let image: NSImage
    let turns: Int
    let hdr: Bool
    var onHold: ((Bool) -> Void)?

    func makeNSView(context: Context) -> ZoomScroll { ZoomScroll() }

    func updateNSView(_ view: ZoomScroll, context: Context) {
        view.onHold = onHold
        view.show(image, turns: turns, hdr: hdr)
    }
}

/// The unturned thumbnail fitted at its turned aspect, so it lies exactly under the original.
struct TurnedThumb: View {
    let image: NSImage
    let turns: Int

    var body: some View {
        let odd = turns & 1 == 1
        let w = max(image.size.width, 1), h = max(image.size.height, 1)
        Color.clear
            .aspectRatio(odd ? h / w : w / h, contentMode: .fit)
            .overlay {
                GeometryReader { g in
                    Image(platformImage: image).resizable()
                        .frame(width: odd ? g.size.height : g.size.width, height: odd ? g.size.width : g.size.height)
                        .rotationEffect(.degrees(Double(turns & 3) * 90))
                        .position(x: g.size.width / 2, y: g.size.height / 2)
                }
            }
    }
}

final class ZoomScroll: NSScrollView {
    private let imageView = NSImageView()
    private var shown: NSImage?
    private var turns = 0
    /// Called with true once the picture has been pressed for a moment and false when the mouse is
    /// let go (a live photo plays while held).
    var onHold: ((Bool) -> Void)?
    private var holdTimer: Timer?
    private var holding = false

    init() {
        super.init(frame: .zero)
        allowsMagnification = true
        minMagnification = 1
        maxMagnification = 6
        hasHorizontalScroller = false
        hasVerticalScroller = false
        drawsBackground = false
        imageView.imageScaling = .scaleProportionallyUpOrDown
        imageView.wantsLayer = true
        documentView = imageView
        contentView.postsBoundsChangedNotifications = true
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layout() {
        super.layout()
        imageView.frame = NSRect(origin: .zero, size: contentSize)
    }

    /// `image` is already turned (`ViewerPicture`); `turns` only tells a new turn from the old.
    func show(_ image: NSImage, turns: Int, hdr: Bool) {
        if shown !== image || self.turns != turns {
            shown = image
            self.turns = turns
            magnification = 1
            imageView.image = image
        }
        if #available(macOS 14.0, *) { imageView.preferredImageDynamicRange = hdr ? .high : .standard }
    }

    override func mouseDown(with event: NSEvent) {
        if event.clickCount == 2 {
            let point = convert(event.locationInWindow, from: nil)
            setMagnification(magnification > 1.01 ? 1 : 3, centeredAt: contentView.convert(point, from: self))
        } else {
            super.mouseDown(with: event)
            guard onHold != nil else { return }
            holdTimer?.invalidate()
            holdTimer = Timer.scheduledTimer(withTimeInterval: 0.3, repeats: false) { [weak self] _ in
                guard let self else { return }
                self.holding = true
                self.onHold?(true)
            }
        }
    }

    override func mouseUp(with event: NSEvent) {
        super.mouseUp(with: event)
        holdTimer?.invalidate()
        holdTimer = nil
        if holding {
            holding = false
            onHold?(false)
        }
    }
}

/// Keys for the viewer: the arrows step, Escape goes back.
struct ViewerKeys: NSViewRepresentable {
    let step: (Int) -> Void
    let close: () -> Void

    func makeNSView(context: Context) -> KeyView {
        let v = KeyView()
        v.step = step
        v.close = close
        DispatchQueue.main.async { v.window?.makeFirstResponder(v) }
        return v
    }

    func updateNSView(_ v: KeyView, context: Context) {
        v.step = step
        v.close = close
    }

    final class KeyView: NSView {
        var step: (Int) -> Void = { _ in }
        var close: () -> Void = {}
        override var acceptsFirstResponder: Bool { true }
        override func viewDidMoveToWindow() { window?.makeFirstResponder(self) }
        override func keyDown(with event: NSEvent) {
            switch event.keyCode {
            case 123: step(-1)
            case 124: step(1)
            case 49: close()
            default: super.keyDown(with: event)
            }
        }
        override func swipe(with event: NSEvent) {
            if event.deltaX > 0 { step(-1) } else if event.deltaX < 0 { step(1) }
        }
        override func scrollWheel(with event: NSEvent) {
            super.scrollWheel(with: event)
        }
    }
}

/// One photo full size, in the content area with the sidebar still there, below the toolbar: the
/// thumbnail at once, the original when it has downloaded. Nav: back, when and where it was taken with its status
/// under it, and the actions; a stack shows its photos in a strip at the bottom.
struct ViewerView: View {
    let model: PhotosModel
    let key: String
    @State private var index = 0
    @State private var picks: [String: String] = [:]
    @State private var removed: Set<String> = []
    @State private var pages: [String: PageState] = [:]
    @State private var details: PhotoDetails?
    @State private var holds: [String: NeighbourHold] = [:]

    private var shownKey: String? { model.viewerPhoto(index)?.key }

    /// The photo on screen: the stack's pick when one was chosen.
    private var photo: PhotoInfo? {
        _ = model.version
        guard let app = model.app, let base = model.viewerPhoto(index) else { return nil }
        if let pick = picks[base.key], let p = app.photoByKey(key: pick) { return p }
        return base
    }

    private var members: [PhotoInfo] {
        guard let app = model.app, let base = model.viewerPhoto(index), base.stackSize > 1 else { return [] }
        return app.stackMembers(key: base.key)
    }

    var body: some View {
        VStack(spacing: 0) {
            nav
            ZStack(alignment: .bottom) {
                Theme.void
                if let photo {
                    page(photo)
                    ForEach(neighbours, id: \.key) { p in hiddenPage(p) }
                }
                if let photo, photo.stackSize > 1 { StackStrip(model: model, members: members, shown: photo.key) { picks[stackBase] = $0 } }
            }
            .clipped()
            .padding(.top, Theme.headerHeight)
        }
        .background(ViewerKeys(step: step, close: close))
        .onAppear {
            index = model.viewerIndex(of: key) ?? model.viewerIndex
        }
        .task(id: photo?.key) { await loadDetails() }
    }

    private var stackBase: String { model.viewerPhoto(index)?.key ?? "" }

    private var neighbours: [PhotoInfo] {
        return [index - 1, index + 1].compactMap { model.viewerPhoto($0) }
    }

    private func page(_ photo: PhotoInfo) -> some View {
        let state = pageState(photo.key)
        return ZStack {
            if state.withheld {
                WithheldPhoto()
            } else if photo.isVideo {
                VideoPage(app: model.app!, photo: photo, poster: state.thumb, bottomInset: photo.stackSize > 1 ? StackStrip.extent + Theme.Space.sm : 0,
                          disableHdr: model.deviceSettings.disableHdr)
                    .id(photo.key)
            } else {
                if let thumb = state.thumb {
                    TurnedThumb(image: thumb, turns: Int(photo.quarterTurns))
                }
                if let original = state.original {
                    ZoomImage(image: original, turns: Int(photo.quarterTurns), hdr: state.hdr && !model.deviceSettings.disableHdr,
                              onHold: photo.isLive ? { holding in
                                  guard let app = model.app else { return }
                                  if holding { state.live.press(app: app, key: photo.key) } else { state.live.release() }
                              } : nil)
                        .transition(.opacity)
                }
            }
            if state.live.showing {
                LiveClipSurface(player: state.live.player).background(Theme.void).allowsHitTesting(false)
            }
            if let failure = state.failure {
                Button(failure) { state.load(model: model, key: photo.key, high: true, hold: hold(for: photo.key), turns: Int(photo.quarterTurns)) }.buttonStyle(.plain).foregroundStyle(Theme.inkDim)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .task(id: "\(photo.key)/\(photo.quarterTurns)") {
            state.load(model: model, key: photo.key, high: true, hold: photo.isVideo || !model.session.prefetchAllowed ? nil : hold(for: photo.key), turns: Int(photo.quarterTurns), video: photo.isVideo)
        }
        .task(id: "\(photo.key)/\(state.original != nil)") {
            if photo.isLive, state.original != nil, model.session.prefetchAllowed, let app = model.app { state.live.prefetch(app: app, key: photo.key) }
        }
        .onDisappear { state.stop() }
    }

    private func hiddenPage(_ photo: PhotoInfo) -> some View {
        Color.clear.frame(width: 0, height: 0).task(id: photo.key) {
            guard model.session.prefetchAllowed else { return }
            let state = pageState(photo.key)
            state.load(model: model, key: photo.key, high: false, hold: nil, video: photo.isVideo)
        }
    }

    private func pageState(_ key: String) -> PageState {
        if let s = pages[key] { return s }
        let s = PageState()
        DispatchQueue.main.async { pages[key] = s }
        return s
    }

    private func hold(for key: String) -> NeighbourHold? {
        model.app?.holdNeighbours()
    }

    private func loadDetails() async {
        details = nil
        guard model.showDetails || true, let app = model.app, let key = photo?.key else { return }
        details = try? await app.details(key: key)
    }


    private func step(_ by: Int) {
        let next = index + by
        guard next >= 0, next < model.viewerCount else { return }
        pages[shownKey ?? ""]?.stop()
        index = next
        model.viewerIndex = next
        if let k = model.viewerPhoto(next)?.key { model.viewing = k }
    }

    private func close() { model.viewing = nil; model.showDetails = false }

    // MARK: nav

    private var nav: some View {
        Header(back: close, titleView: AnyView(titleBlock), plain: true, showsMenu: photo != nil && !model.session.isMirror) { actions } menu: { moreMenu }
    }

    private var titleBlock: some View {
        VStack(alignment: .leading, spacing: 1) {
            let place = details?.place
            Text([takenLabel(wallMs: photo?.wallMs), place].compactMap { $0 }.joined(separator: "  ·  ")).font(.app(size: 13)).lineLimit(1)
            let status = statusLine
            if !status.isEmpty {
                HStack(spacing: 12) {
                    ForEach(status, id: \.1) { item in
                        HStack(spacing: 4) {
                            if let symbol = item.0 { Image(systemName: symbol).font(.app(size: 11)) }
                            Text(item.1).font(.app(size: 11))
                        }
                    }
                }.foregroundStyle(Theme.inkDim)
            }
        }
    }

    private var statusLine: [(String?, String)] {
        var out: [(String?, String)] = []
        if let p = photo, let label = pages[p.key]?.live.label(isLive: p.isLive) { out.append(("livephoto", label)) }
        if let p = photo, pages[p.key]?.hdr == true, !model.deviceSettings.disableHdr { out.append((nil, "HDR")) }
        return out
    }

    @ViewBuilder
    private var actions: some View {
        if let photo {
            let editable = !model.session.isMirror
            MacIconButton(symbol: "square.and.arrow.up", label: "Share") { Task { await model.share([photo.key]) } }
            #if os(macOS)
            if !photo.isVideo {
                MacIconButton(symbol: "arrow.up.forward.app", label: "Open in Preview") { Task { await model.openInPreview([photo.key]) } }
            }
            #endif
            if editable {
                MacIconButton(symbol: photo.favourite ? "star.fill" : "star", label: photo.favourite ? "Unfavorite" : "Favorite", tint: photo.favourite ? Theme.cipher : nil) {
                    Task { await model.setFavorite([photo.key], !photo.favourite) }
                }
            }
            if !photo.isVideo && editable {
                MacIconButton(symbol: "rotate.right", label: "Rotate", disabledReason: photo.isPending ? "wait until it has finished uploading" : nil) {
                    Task { await model.rotate([photo.key]) }
                }
            }
            if editable {
                ActionMenuButton(symbol: "rectangle.stack.badge.plus", label: "Add to album", actions: { model.addToAlbumActions }) { choice in
                    Task { _ = await model.addToAlbum([photo.key], choice: choice) }
                }
            }
            MacIconButton(symbol: "info.circle", label: "Details", tint: model.showDetails ? Theme.cipher : nil) { model.showDetails.toggle() }
                .popover(isPresented: Binding(get: { model.showDetails }, set: { model.showDetails = $0 }), arrowEdge: .bottom) { DetailsCard(photo: photo, details: details) }
            let targets = editable ? model.moveTargets : []
            if !targets.isEmpty {
                ActionMenuButton(symbol: "archivebox", label: "Move to \(targets.map(\.navLabel).joined(separator: " or "))") {
                    targets.map { SheetAction(key: $0.id, label: "Move to \($0.navLabel)", symbol: $0.name == "Archived" ? "archivebox" : $0.isHidden ? "lock" : "photo") }
                } select: { id in
                    if let target = targets.first(where: { $0.id == id }) { Task { await moveAway(photo, target) } }
                }
            }
            if editable {
                MacIconButton(symbol: model.viewerAlbum == nil ? "trash" : "xmark", label: model.viewerAlbum == nil ? "Delete" : "Remove from album", tint: Theme.alert, role: .destructive) {
                    Task { if await model.deletePhotos([photo.key], fromAlbum: model.viewerAlbum) { afterRemoved(photo) } }
                }
            }
        }
    }

    @ViewBuilder
    private var moreMenu: some View {
        if let photo {
            if photo.stackSize > 1 {
                if !photo.stackPrimary {
                    Button { Task { await makeCover(photo) } } label: { Label("Make cover", systemImage: "rectangle.stack") }
                }
                Button { Task { await unstack(photo) } } label: { Label("Unstack", systemImage: "rectangle.stack.badge.minus") }
                Divider()
            }
            if BuildFlags.faceRecognition {
                Button { Task { _ = await model.people.attribute([photo.key]) } } label: { Label("Attribute to person…", systemImage: "person.crop.circle.badge.plus") }
                    .disabled(photo.isPending)
            }
        }
    }

    private func makeCover(_ photo: PhotoInfo) async {
        guard let app = model.app else { return }
        let key = photo.key
        _ = await model.runEdit("Couldn't make this the cover") { try await app.setStackCover(key: key) }
    }

    private func unstack(_ photo: PhotoInfo) async {
        guard let app = model.app else { return }
        let key = photo.key
        _ = await model.runEdit("Couldn't unstack") { try await app.unstack(key: key) }
        picks = [:]
    }

    private func moveAway(_ photo: PhotoInfo, _ target: LibraryInfo) async {
        if await model.move([photo.key], to: target) > 0 { afterRemoved(photo) }
    }

    /// Takes a photo that is gone from this library off the screen: the viewer closes if it was the
    /// last one, otherwise the next photo shows.
    private func afterRemoved(_ photo: PhotoInfo) {
        if model.viewerKeys != nil { model.viewerKeys?.removeAll { $0 == photo.key } }
        let remaining = model.viewerKeys != nil ? model.viewerCount : model.count - 1
        if remaining <= 0 { close(); return }
        index = min(index, remaining - 1)
        if let k = model.viewerPhoto(index)?.key { model.viewing = k }
    }
}

#endif

/// The details card at the top right of the photo.
struct DetailsCard: View {
    let photo: PhotoInfo
    let details: PhotoDetails?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            row("Name", details?.name ?? photo.name)
            row("Taken", takenLabel(wallMs: photo.wallMs))
            row("Size", photo.size == nil ? "—" : formatBytes(photo.size))
            if let c = coordinatesLabel(photo.latitude, photo.longitude) { row("Location", c) }
            if photo.hasMeta, let d = details {
                if let v = d.description { row("About", v) }
                if let v = d.place { row("Place", v) }
                if let v = d.camera { row("Camera", v) }
                if BuildFlags.faceRecognition, !d.people.isEmpty { row("People", d.people.joined(separator: ", ")) }
                if !d.tags.isEmpty { row("Tags", d.tags.joined(separator: ", ")) }
            }
        }
        .padding(14).frame(width: 320, alignment: .leading)
    }

    private func row(_ label: String, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 0) {
            Text(label).foregroundStyle(Theme.inkDim).frame(width: 76, alignment: .leading)
            Text(value).textSelection(.enabled)
            Spacer(minLength: 0)
        }.font(.app(size: 12, design: .monospaced))
    }
}

/// A stack's photos in a strip at the bottom: 56 pt thumbnails on a dark rounded bar, the one
/// shown marked; choosing another shows it in place of the stack's photo.
struct StackStrip: View {
    static let extent: CGFloat = 88
    let model: PhotosModel
    let members: [PhotoInfo]
    let shown: String
    let choose: (String) -> Void

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(members, id: \.key) { m in
                    Button { choose(m.key) } label: {
                        ThumbView(model: model, key: m.key, side: 56, turns: m.quarterTurns)
                            .frame(width: 56, height: 56)
                            .clipShape(RoundedRectangle(cornerRadius: 6))
                            .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(m.key == shown ? Theme.cipher : .clear, lineWidth: 2))
                    }.buttonStyle(.plain)
                }
            }.padding(8)
        }
        .frame(height: 72).fixedSize(horizontal: true, vertical: false).frame(maxWidth: 560)
        .background(RoundedRectangle(cornerRadius: 16).fill(Theme.scrim))
        .padding(.bottom, 16)
    }
}

private final class DecodeTicket: @unchecked Sendable {
    private let lock = NSLock()
    private var flag = false
    var cancelled: Bool { lock.lock(); defer { lock.unlock() }; return flag }
    func cancel() { lock.lock(); flag = true; lock.unlock() }
}

/// The viewer's picture, decoded ahead of drawing (`HdrMedia.decodeHdr`): an HDR photo (a gain map,
/// or a PQ/HLG profile) keeps its range at up to 3072 px on its long side; any other is decoded at
/// full size. The photo's own quarter turns are applied here once, not on every draw.
struct ViewerPicture: @unchecked Sendable {
    let image: PlatformImage
    let hdr: Bool
    /// Whether the picture has HDR to show, whether or not it was decoded to show it.
    let capable: Bool

    /// One decode at a time, so paging through photos queues them instead of running several large
    /// decodes at once (`HdrMedia.decodeQueue`).
    static let queue = DispatchQueue(label: "bunkerli.viewer.decode", qos: .userInitiated)

    static func decode(path: String, turns: Int, hdrAllowed: Bool) -> ViewerPicture? {
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil) else { return nil }
        let capable = isHDR(source)
        let hdr = hdrAllowed && capable
        var options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true,
        ]
        if hdr {
            options[kCGImageSourceThumbnailMaxPixelSize] = 3072
            options[kCGImageSourceDecodeRequest] = kCGImageSourceDecodeToHDR
        } else if let props = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
                  let w = props[kCGImagePropertyPixelWidth] as? Int, let h = props[kCGImagePropertyPixelHeight] as? Int {
            options[kCGImageSourceThumbnailMaxPixelSize] = max(w, h)
        }
        guard var image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return nil }
        if turns & 3 != 0, let turned = rotate(image, turns & 3, hdr: hdr) { image = turned }
        return ViewerPicture(image: PlatformImage(cgImage: image, size: CGSize(width: image.width, height: image.height)), hdr: hdr, capable: capable)
    }

    /// A photo with a gain map, or in a PQ or HLG profile, is shown at its full brightness range.
    static func isHDR(_ source: CGImageSource) -> Bool {
        if CGImageSourceCopyAuxiliaryDataInfoAtIndex(source, 0, kCGImageAuxiliaryDataTypeHDRGainMap) != nil { return true }
        if #available(macOS 15.0, iOS 18.0, *), CGImageSourceCopyAuxiliaryDataInfoAtIndex(source, 0, kCGImageAuxiliaryDataTypeISOGainMap) != nil { return true }
        guard let props = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any] else { return false }
        if let headroom = props["Headroom" as CFString] as? Double, headroom > 1 { return true }
        if let name = props[kCGImagePropertyProfileName] as? String {
            return name.contains("PQ") || name.contains("HLG") || name.contains("2100")
        }
        return false
    }

    /// Turned clockwise by `turns` quarter turns; an HDR picture is drawn in extended linear P3 at
    /// half-float so it keeps its range.
    private static func rotate(_ image: CGImage, _ turns: Int, hdr: Bool) -> CGImage? {
        let (w, h) = (image.width, image.height)
        let (ow, oh) = turns % 2 == 0 ? (w, h) : (h, w)
        let context: CGContext?
        if hdr, let space = CGColorSpace(name: CGColorSpace.extendedLinearDisplayP3) {
            context = CGContext(data: nil, width: ow, height: oh, bitsPerComponent: 16, bytesPerRow: 0, space: space,
                                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue | CGBitmapInfo.floatComponents.rawValue | CGBitmapInfo.byteOrder16Little.rawValue)
        } else {
            context = CGContext(data: nil, width: ow, height: oh, bitsPerComponent: 8, bytesPerRow: 0, space: image.colorSpace ?? CGColorSpaceCreateDeviceRGB(),
                                bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
        }
        guard let context else { return nil }
        context.translateBy(x: CGFloat(ow) / 2, y: CGFloat(oh) / 2)
        context.rotate(by: -CGFloat(turns) * .pi / 2)
        context.draw(image, in: CGRect(x: -CGFloat(w) / 2, y: -CGFloat(h) / 2, width: CGFloat(w), height: CGFloat(h)))
        return context.makeImage()
    }
}
