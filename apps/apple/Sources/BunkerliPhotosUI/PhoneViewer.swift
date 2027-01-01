import BunkerliUI
#if os(iOS)
import BunkerliKit
import SwiftUI
import UIKit

private let toolbarHeight: CGFloat = 52
private let tickerHeight: CGFloat = 44
private let pageWindow = 50

/// The phone's viewer (`PhotoViewerScreen` on iOS): the photos full screen, swiped between, each
/// zoomable; a tap shows or hides the controls, which overlay the photo: a top bar (back, when and
/// where it was taken, a menu of the rest), the toolbar at the bottom (Share, Add to album, Info,
/// Move, Favorite) in Liquid Glass, and above it the ticker of the photos to scrub through.
/// Dragging the photo down shrinks it away and closes the viewer (`ViewerHost`).
struct PhoneViewer: View {
    let model: PhotosModel
    let key: String
    let motion: ViewerMotion
    @State private var index: Int?
    @State private var windowCenter = 0
    @State private var chrome = true
    @State private var zoomed = false
    /// Whether the photo on show is at any scale but 1x, a pinch below it included: its thumbnail
    /// underneath is hidden meanwhile, or it would show around the smaller picture.
    @State private var scaled = false
    /// The safe area, for the photo's viewport.
    @State private var safe = EdgeInsets()
    @State private var screen = CGSize.zero
    @State private var picks: [String: String] = [:]
    @State private var details: PhotoDetails?
    @State private var scrubbing = false
    @State private var tick = UISelectionFeedbackGenerator()

    private var current: Int { index ?? model.viewerIndex }
    private var pages: PageStore { motion.pages }

    /// The photo on show: the stack's pick when one was chosen.
    private func shown(_ i: Int) -> PhotoInfo? {
        _ = model.version
        guard let app = model.app, let base = model.viewerPhoto(i) else { return nil }
        if let pick = picks[base.key], let p = app.photoByKey(key: pick) { return p }
        return base
    }

    private var photo: PhotoInfo? { shown(current) }

    private var members: [PhotoInfo] {
        guard let base = model.viewerPhoto(current), base.stackSize > 1 else { return [] }
        return pages.state(base.key).members
    }

    var body: some View {
        GeometryReader { geo in
            ZStack {
                pager(geo.size)
                    .opacity(motion.pagesHidden ? 0 : 1)
                overlays(geo)
                    .opacity(chrome ? 1 : 0)
                    .allowsHitTesting(chrome)
                    .accessibilityHidden(!chrome)
                DialogHost(model: model.session)
                ToastHost(model: model.session)
            }
            .animation(.easeOut(duration: 0.18), value: chrome)
            .onChange(of: geo.size, initial: true) {
                safe = geo.safeAreaInsets
                screen = CGSize(width: geo.size.width, height: geo.size.height + geo.safeAreaInsets.top + geo.safeAreaInsets.bottom)
            }
        }
        .statusBarHidden(!chrome)
        .persistentSystemOverlays(chrome ? .automatic : .hidden)
        .onAppear {
            let start = model.viewerIndex(of: key) ?? model.viewerIndex
            windowCenter = start
            index = start
        }
        .onChange(of: index) { _, now in
            guard let now else { return }
            zoomed = false
            scaled = false
            if abs(now - windowCenter) > pageWindow / 2 { windowCenter = now }
            if !scrubbing { settle(now) }
        }
        .onChange(of: zoomed) { _, now in model.viewerZoomed = now }
        .onChange(of: "\(photo?.key ?? "")/\(photo?.quarterTurns ?? 0)/\(chrome && !zoomed)/\(members.count > 1)", initial: true) {
            motion.shown = photo
            motion.chrome = chrome && !zoomed
            motion.strip = members.count > 1
        }
        .onChange(of: scrubbing) { _, now in
            if !now, let index { settle(index) }
        }
        .task(id: scrubbing ? nil : photo?.key) { await loadDetails() }
        .task(id: "\(scrubbing ? "" : photo?.key ?? "")/\(photo.map { $0.isVideo || pages.state($0.key).original != nil } ?? false)") {
            await preloadNeighbours()
        }
        .task(id: "\(photo?.key ?? "")/\(model.version)/\(photo?.stackSize ?? 1)") {
            guard let app = model.app, let base = model.viewerPhoto(current) else { return }
            await pages.state(base.key).loadStack(app: app, key: base.key, stacked: base.stackSize > 1)
        }
    }

    // MARK: pages

    /// The pages built at all: a window around the photo on show, moved when it nears an edge, so
    /// a library of tens of thousands costs no more than a small one.
    private var pageRange: Range<Int> {
        let count = model.viewerCount
        let lo = max(0, min(windowCenter - pageWindow, count - 2 * pageWindow - 1))
        return lo..<max(lo, min(count, lo + 2 * pageWindow + 1))
    }

    private func pager(_ size: CGSize) -> some View {
        let inset = viewportInsets(chrome: chrome && !zoomed)
        return ScrollView(.horizontal) {
            LazyHStack(spacing: 0) {
                ForEach(pageRange, id: \.self) { i in
                    page(i, inset: inset).frame(width: size.width, height: size.height + safe.top + safe.bottom)
                }
            }
            .scrollTargetLayout()
        }
        .scrollTargetBehavior(.paging)
        .scrollPosition(id: $index)
        .scrollIndicators(.hidden)
        .scrollDisabled(zoomed)
        .ignoresSafeArea()
    }

    @ViewBuilder
    private func page(_ i: Int, inset: (top: CGFloat, bottom: CGFloat)) -> some View {
        if abs(i - current) <= 2, let photo = shown(i) {
            let state = pageState(photo.key)
            let isCurrent = i == current && !scrubbing
            let wanted = !scrubbing && abs(i - current) <= 1
            let thumbWanted = abs(i - current) <= (scrubbing ? 0 : 1)
            let edge = photo.isVideo ? (top: CGFloat(0), bottom: CGFloat(0)) : inset
            ZStack {
                Color.clear.contentShape(Rectangle()).onTapGesture(perform: toggleChrome)
                if state.withheld {
                    WithheldPhoto().allowsHitTesting(false)
                } else if !photo.isVideo, let thumb = state.thumb ?? residentThumbnail(hash: photo.thumb) {
                    Image(platformImage: turned(thumb, Int(photo.quarterTurns))).resizable().scaledToFit()
                        .opacity(isCurrent && scaled && state.original != nil ? 0 : 1)
                        .contentShape(Rectangle())
                        .onTapGesture(perform: toggleChrome)
                }
                if photo.isVideo {
                    VideoPage(app: model.app!, photo: photo, poster: state.thumb, bottomInset: chrome ? overlayInset : 0,
                              disableHdr: model.deviceSettings.disableHdr, onTap: toggleChrome, onZoom: { zoomed = $0 })
                        .id(photo.key)
                } else if let original = state.original {
                    ZoomImage(image: original, turns: Int(photo.quarterTurns), hdr: state.hdr && !model.deviceSettings.disableHdr,
                              onTap: toggleChrome, onZoom: { zoomed = $0 }, onScale: { scaled = $0 },
                              onHold: photo.isLive ? { holding in
                                  guard let app = model.app else { return }
                                  if holding { state.live.press(app: app, key: photo.key) } else { state.live.release() }
                              } : nil)
                        .transition(.opacity)
                }
                if state.live.showing {
                    LiveClipSurface(player: state.live.player).background(Color(platform: Theme.backgroundNS)).allowsHitTesting(false)
                }
                if let failure = state.failure {
                    Button(failure) { state.load(model: model, key: photo.key, high: true, hold: model.app?.holdNeighbours(), turns: Int(photo.quarterTurns)) }
                        .foregroundStyle(.secondary)
                }
            }
            .padding(.top, edge.top)
            .padding(.bottom, edge.bottom)
            .task(id: "\(photo.key)/\(photo.quarterTurns)/\(isCurrent)/\(wanted)/\(thumbWanted)/\(ObjectIdentifier(state).hashValue)/\(model.deviceSettings.disableHdr)") {
                guard thumbWanted, isCurrent || model.session.prefetchAllowed else { return }
                await state.perform(model: model, key: photo.key, high: isCurrent, hold: isCurrent && !photo.isVideo && model.session.prefetchAllowed ? model.app?.holdNeighbours() : nil,
                                    turns: Int(photo.quarterTurns), video: photo.isVideo, thumbOnly: !wanted)
                if isCurrent, photo.isLive, model.session.prefetchAllowed, !Task.isCancelled, let app = model.app { state.live.prefetch(app: app, key: photo.key) }
            }
        } else {
            Color.clear
        }
    }

    private func pageState(_ key: String) -> PageState { pages.state(key) }

    /// A tap on the photo closes the share sheet if one is up, as it leaves the photo tappable.
    private func toggleChrome() {
        if ShareSheet.dismiss() { return }
        chrome.toggle()
    }

    /// How far a page's own overlays (a video's controls) keep clear of the toolbar and ticker.
    private var overlayInset: CGFloat {
        toolbarHeight + Theme.Space.md + (model.viewerCount > 1 ? tickerHeight + Theme.Space.sm : 0) + (members.count > 1 ? StackStrip.extent : 0)
    }

    // MARK: viewport

    /// What the photo's viewport leaves to the bars: while the controls show, the photo is fitted
    /// between the bottom of the top bar and the top of the scrubber (iOS Photos); without them it
    /// has the whole screen.
    private func viewportInsets(chrome: Bool) -> (top: CGFloat, bottom: CGFloat) {
        Self.insets(chrome: chrome, safeTop: safe.top, safeBottom: safe.bottom, ticker: model.viewerCount > 1, strip: members.count > 1)
    }

    /// Without the controls the area grows about the centre it had with them, as far as the nearer
    /// edge of the screen, so a photo does not move when they are hidden.
    static func insets(chrome: Bool, safeTop: CGFloat, safeBottom: CGFloat, ticker: Bool, strip: Bool) -> (top: CGFloat, bottom: CGFloat) {
        let top = safeTop + 52
        let bottom = safeBottom + 64 + (ticker ? tickerHeight : 0) + (strip ? StackStrip.extent : 0)
        guard chrome else { return (max(top - bottom, 0), max(bottom - top, 0)) }
        return (top, bottom)
    }

    /// Back: the photo goes back into its tile.
    private func close() {
        ViewerPresenter.shared.dismiss(model)
    }

    // MARK: controls

    @ViewBuilder
    private func overlays(_ geo: GeometryProxy) -> some View {
        if let photo {
            VStack(spacing: 0) {
                topBar(photo)
                tags(photo)
                Spacer()
                if members.count > 1 {
                    StackStrip(model: model, members: members, shown: photo.key) { picks[model.viewerPhoto(current)?.key ?? ""] = $0 }
                        .padding(.horizontal, Theme.Space.lg)
                }
                if model.viewerCount > 1 { ticker(geo.size.width) }
                toolbar(photo)
                    .padding(.horizontal, Theme.Space.lg)
                    .padding(.top, Theme.Space.md)
                    .padding(.bottom, max(geo.safeAreaInsets.bottom - 12, Theme.Space.sm) - geo.safeAreaInsets.bottom + Theme.Space.sm)
            }
        }
    }

    private func topBar(_ photo: PhotoInfo) -> some View {
        HStack(spacing: Theme.Space.md) {
            GlassCircle(symbol: "chevron.left", label: "Back", size: 44, action: close)
            Spacer(minLength: 0)
            VStack(spacing: 2) {
                Text(takenLabel(wallMs: photo.wallMs)).font(.app(size: 15, weight: .semibold)).lineLimit(1)
                if let place = details?.place { Text(place).font(.app(size: 12)).foregroundStyle(.secondary).lineLimit(1) }
            }
            .foregroundStyle(.primary)
            Spacer(minLength: 0)
            moreMenu(photo)
        }
        .padding(.horizontal, Theme.Space.lg)
        .padding(.top, Theme.Space.xs)
    }

    private func tags(_ photo: PhotoInfo) -> some View {
        ViewerTags(model: model, photo: photo, state: pages.state(photo.key))
    }

    /// The actions that do not fit the toolbar, in a menu at the right of the top bar.
    private func moreMenu(_ photo: PhotoInfo) -> some View {
        Menu {
            if photo.stackSize > 1 {
                if !photo.stackPrimary {
                    Button { Task { await makeCover(photo) } } label: { Label("Make cover", systemImage: "rectangle.stack") }
                }
                Button { Task { await unstack(photo) } } label: { Label("Unstack", systemImage: "rectangle.stack.badge.minus") }
                Divider()
            }
            if !photo.isVideo {
                Button { Task { await model.rotate([photo.key]) } } label: { Label("Rotate", systemImage: "rotate.right") }
                    .disabled(photo.isPending)
            }
            if BuildFlags.faceRecognition {
                Button { Task { _ = await model.people.attribute([photo.key]) } } label: { Label("Attribute to person…", systemImage: "person.crop.circle.badge.plus") }
                    .disabled(photo.isPending)
            }
            Divider()
            Button(role: .destructive) { Task { await remove(photo) } } label: {
                Label(model.viewerAlbum == nil ? "Delete" : "Remove from album", systemImage: model.viewerAlbum == nil ? "trash" : "xmark")
            }
        } label: {
            GlassCircleLabel(symbol: "ellipsis", size: 44)
        }
        .accessibilityLabel("More actions")
    }

    private func toolbar(_ photo: PhotoInfo) -> some View {
        HStack {
            GlassCircle(symbol: "square.and.arrow.up", label: "Share", size: toolbarHeight) { Task { await model.share([photo.key]) } }
            Spacer()
            GlassGroup {
                Menu {
                    ForEach(model.addToAlbumActions) { action in
                        Button { Task { _ = await model.addToAlbum([photo.key], choice: action.key) } } label: { Label(action.label, systemImage: action.symbol) }
                    }
                } label: { GroupIcon(symbol: "rectangle.stack.badge.plus") }
                    .accessibilityLabel("Add to album")
                Button { Task { await showInfo(photo) } } label: { GroupIcon(symbol: "info.circle") }
                    .accessibilityLabel("Info")
                let targets = model.moveTargets
                Menu {
                    ForEach(targets, id: \.id) { target in
                        Button { Task { if await model.move([photo.key], to: target) > 0 { afterRemoved(photo) } } } label: {
                            Label("Move to \(target.navLabel)", systemImage: librarySymbol(target))
                        }
                    }
                } label: { GroupIcon(symbol: "archivebox") }
                    .disabled(targets.isEmpty)
                    .accessibilityLabel("Move")
            }
            .tint(.primary)
            Spacer()
            GlassCircle(symbol: photo.favourite ? "star.fill" : "star", label: photo.favourite ? "Unfavorite" : "Favorite", size: toolbarHeight,
                        tint: photo.favourite ? Theme.cipher : nil) {
                Task { await model.setFavorite([photo.key], !photo.favourite) }
            }
        }
    }

    /// iOS Photos' ticker: small thumbnails with the photo on show at the centre, taller than the
    /// rest; dragging it scrubs through the photos and a tap jumps to one.
    private func ticker(_ width: CGFloat) -> some View {
        PhotoTicker(model: model, count: model.viewerCount, version: model.version, current: current,
                    onScrub: { i in
                        guard i != index else { return }
                        tick.selectionChanged()
                        var transaction = Transaction()
                        transaction.disablesAnimations = true
                        withTransaction(transaction) { index = i }
                    },
                    onScrubbing: { scrubbing = $0 },
                    onSelect: { jump(to: $0) })
            .frame(height: tickerHeight)
    }

    /// Once the photo on show has loaded, the one after it and the one before it load too, so a swipe
    /// shows them at once.
    private func preloadNeighbours() async {
        guard !scrubbing, model.session.prefetchAllowed, let photo, photo.isVideo || pages.state(photo.key).original != nil else { return }
        for offset in [1, -1] {
            guard !Task.isCancelled, let neighbour = shown(current + offset) else { continue }
            await pages.state(neighbour.key).perform(model: model, key: neighbour.key, high: true, hold: nil,
                                                     turns: Int(neighbour.quarterTurns), video: neighbour.isVideo)
        }
    }

    /// The page on show stopped moving: the rest of the app learns which photo it is, and the
    /// ticker centres it.
    private func settle(_ now: Int) {
        model.viewerIndex = now
        if let key = model.viewerPhoto(now)?.key, key != model.viewing { model.viewing = key }
    }

    private func jump(to i: Int) {
        var transaction = Transaction()
        transaction.disablesAnimations = true
        withTransaction(transaction) { index = i }
    }

    // MARK: actions

    private func loadDetails() async {
        details = nil
        guard let app = model.app, let key = photo?.key else { return }
        details = try? await app.details(key: key)
    }

    /// Info (`_showInfo`): what the photo's record and sidecar say, in a dialog over the photo.
    private func showInfo(_ photo: PhotoInfo) async {
        let details = details
        _ = await model.present { (done: @escaping (Bool?) -> Void) in
            AppDialog(width: 420) {
                DetailsCard(photo: photo, details: details)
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

    private func remove(_ photo: PhotoInfo) async {
        if await model.deletePhotos([photo.key], fromAlbum: model.viewerAlbum) { afterRemoved(photo) }
    }

    /// Takes a photo that is gone from this library off the screen: the viewer closes if it was the
    /// last one, otherwise the next photo shows.
    private func afterRemoved(_ photo: PhotoInfo) {
        if model.viewerKeys != nil { model.viewerKeys?.removeAll { $0 == photo.key } }
        let remaining = model.viewerKeys != nil ? model.viewerCount : model.count - 1
        if remaining <= 0 { close(); return }
        index = min(current, remaining - 1)
    }
}

/// A round Liquid Glass button of the viewer's controls (`GlassButton`).
struct GlassCircle: View {
    let symbol: String
    let label: String
    var size: CGFloat = 44
    var tint: Color? = nil
    var enabled = true
    let action: () -> Void

    var body: some View {
        Button(action: action) { GlassCircleLabel(symbol: symbol, size: size, tint: tint) }
            .buttonStyle(.plain)
            .disabled(!enabled)
            .opacity(enabled ? 1 : 0.45)
            .accessibilityLabel(label)
    }
}

struct GlassCircleLabel: View {
    let symbol: String
    var size: CGFloat = 44
    var tint: Color? = nil

    var body: some View {
        Image(systemName: symbol)
            .font(.system(size: 19, weight: .medium))
            .foregroundStyle(tint ?? .primary)
            .frame(width: size, height: size)
            .modifier(GlassCircleBackground())
            .contentShape(Circle())
    }
}

private struct GlassCircleBackground: ViewModifier {
    func body(content: Content) -> some View {
        if #available(iOS 26.0, *) {
            content.glassEffect(.regular.interactive(), in: Circle())
        } else {
            content.background(Circle().fill(.ultraThinMaterial))
        }
    }
}

/// Buttons sharing one Liquid Glass pill (`GlassButtonGroup`).
struct GlassGroup<Content: View>: View {
    @ViewBuilder var content: () -> Content

    var body: some View {
        let row = HStack(spacing: 0) { content() }.frame(height: toolbarHeight)
        if #available(iOS 26.0, *) {
            row.padding(.horizontal, 4).glassEffect(.regular.interactive(), in: Capsule())
        } else {
            row.padding(.horizontal, 4).background(Capsule().fill(.ultraThinMaterial))
        }
    }
}

private struct GroupIcon: View {
    let symbol: String
    var body: some View {
        Image(systemName: symbol).font(.system(size: 19, weight: .medium)).foregroundStyle(.primary)
            .frame(width: toolbarHeight, height: toolbarHeight).contentShape(Rectangle())
    }
}

/// The live and HDR tags of the photo on show. Its own view, so it reads the page's state itself
/// and follows it as the clip and the picture arrive.
private struct ViewerTags: View {
    let model: PhotosModel
    let photo: PhotoInfo
    let state: PageState

    var body: some View {
        HStack {
            if let label = state.live.label(isLive: photo.isLive) {
                Button {
                    guard let app = model.app else { return }
                    state.live.load(app: app, key: photo.key)
                } label: { StatusTag(symbol: "livephoto", label: label) }
                    .buttonStyle(.plain)
                    .allowsHitTesting(state.live.needsTap)
            }
            Spacer()
            if state.hdr {
                let off = model.deviceSettings.disableHdr
                Button { model.updateDeviceSettings { $0.disableHdr.toggle() } } label: { StatusTag(symbol: nil, label: "HDR", disabled: off) }
                    .buttonStyle(.plain)
                    .accessibilityLabel(off ? "HDR off" : "HDR on")
            }
        }
        .padding(.horizontal, Theme.Space.sm)
        .padding(.top, Theme.Space.sm)
    }
}

/// A small label over the top of the photo (`ViewerStatusTag`): Live, HDR.
struct StatusTag: View {
    let symbol: String?
    let label: String
    var disabled = false

    var body: some View {
        HStack(spacing: 4) {
            if let symbol { Image(systemName: symbol).font(.app(size: 11, weight: .semibold)) }
            Text(label).font(.app(size: 11, weight: .semibold)).strikethrough(disabled)
        }
        .foregroundStyle(.white.opacity(disabled ? 0.45 : 1))
        .padding(.horizontal, 8).padding(.vertical, 4)
        .background(Capsule().fill(Theme.scrim))
    }
}
#endif
