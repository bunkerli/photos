import BunkerliUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif
import CoreText
import ImageIO
import MapKit
import BunkerliKit
import SwiftUI

/// A marker on the map: one photo or a cluster of them, drawn as a round thumbnail with a count
/// (`shared/BunkerliMap.swift`).
final class ClusterAnnotation: NSObject, MKAnnotation {
    let key: String
    let count: Int
    var imagePath: String?
    dynamic var coordinate: CLLocationCoordinate2D

    init(key: String, coordinate: CLLocationCoordinate2D, count: Int, imagePath: String?) {
        self.key = key
        self.coordinate = coordinate
        self.count = count
        self.imagePath = imagePath
    }
}

struct MapMarker {
    let key: String
    let latitude: Double
    let longitude: Double
    let count: Int
    let imagePath: String?
}

struct MapRegionUpdate {
    let bounds: GeoBoundsInfo
    let zoom: Double
}

enum MarkerImages {
    nonisolated(unsafe) private static var cache: [String: PlatformImage] = [:]
    private static let lock = NSLock()
    static let diameter: CGFloat = 52

    static func image(path: String?, count: Int) -> PlatformImage {
        let key = "\(path ?? "-")#\(count)"
        lock.lock()
        let cached = cache[key]
        lock.unlock()
        if let cached { return cached }
        let made = render(path: path, count: count)
        lock.lock()
        if cache.count > 800 { cache.removeAll() }
        cache[key] = made
        lock.unlock()
        return made
    }

    static func prepare(_ items: [(path: String?, count: Int)]) {
        DispatchQueue.global(qos: .userInitiated).async {
            for item in items { _ = image(path: item.path, count: item.count) }
        }
    }

    private static func render(path: String?, count: Int) -> PlatformImage {
        let scale: CGFloat = 2
        let badge: CGFloat = count > 1 ? 10 : 0
        let side = diameter + badge
        let pixels = Int(side * scale)
        guard let context = CGContext(data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return PlatformImage() }
        context.scaleBy(x: scale, y: scale)
        let disc = CGRect(x: 0, y: 0, width: diameter, height: diameter)
        context.saveGState()
        context.addEllipse(in: disc.insetBy(dx: 2, dy: 2))
        context.clip()
        context.setFillColor(CGColor(red: 0.02, green: 0.02, blue: 0.024, alpha: 1))
        context.fill(disc)
        if let path, let picture = thumbnail(path: path) {
            let width = CGFloat(picture.width), height = CGFloat(picture.height)
            let factor = max(diameter / width, diameter / height)
            context.draw(picture, in: CGRect(x: (diameter - width * factor) / 2, y: (diameter - height * factor) / 2, width: width * factor, height: height * factor))
        }
        context.restoreGState()
        context.setStrokeColor(CGColor(red: 0.965, green: 0.961, blue: 0.949, alpha: 1))
        context.setLineWidth(2)
        context.strokeEllipse(in: disc.insetBy(dx: 1.5, dy: 1.5))
        if count > 1 {
            let text = count >= 1000 ? "\(count / 1000)k" : "\(count)"
            let font = CTFontCreateWithName("Helvetica-Bold" as CFString, 12, nil)
            let ink = CGColor(red: 0.043, green: 0.043, blue: 0.047, alpha: 1)
            let attributed = CFAttributedStringCreate(nil, text as CFString, [kCTFontAttributeName: font, kCTForegroundColorAttributeName: ink] as CFDictionary)!
            let line = CTLineCreateWithAttributedString(attributed)
            let bounds = CTLineGetBoundsWithOptions(line, [])
            let width = max(20, bounds.width + 10)
            let pill = CGRect(x: side - width, y: side - 20, width: width, height: 20)
            context.setFillColor(CGColor(red: 0.561, green: 0.89, blue: 0.816, alpha: 1))
            context.addPath(CGPath(roundedRect: pill, cornerWidth: 10, cornerHeight: 10, transform: nil))
            context.fillPath()
            context.textPosition = CGPoint(x: pill.midX - bounds.width / 2 - bounds.origin.x, y: pill.midY - bounds.height / 2 - bounds.origin.y)
            CTLineDraw(line, context)
        }
        guard let cg = context.makeImage() else { return PlatformImage() }
        return PlatformImage(cgImage: cg, size: CGSize(width: side, height: side))
    }

    private static func thumbnail(path: String) -> CGImage? {
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil) else { return nil }
        let options: [CFString: Any] = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: 160]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    }
}

/// What the map view is told to do from outside (`BunkerliMapController`).
@MainActor
final class MapHandle {
    fileprivate weak var view: MKMapView?
    fileprivate var markers: [MapMarker]?

    func setMarkers(_ markers: [MapMarker]) {
        self.markers = markers
        (view?.delegate as? MapCoordinator)?.apply(markers)
    }

    func zoomAt(latitude: Double, longitude: Double, factor: Double = 4) {
        guard let view else { return }
        let span = view.region.span
        view.setRegion(MKCoordinateRegion(center: CLLocationCoordinate2D(latitude: latitude, longitude: longitude), span: MKCoordinateSpan(latitudeDelta: max(span.latitudeDelta / factor, 0.0005), longitudeDelta: max(span.longitudeDelta / factor, 0.0005))), animated: true)
    }
}

@MainActor
final class MapCoordinator: NSObject, MKMapViewDelegate {
    var onRegion: (MapRegionUpdate) -> Void
    var onTap: (String) -> Void
    private var annotations: [String: ClusterAnnotation] = [:]
    private var lastMovingReport = Date.distantPast
    weak var mapView: MKMapView?

    init(onRegion: @escaping (MapRegionUpdate) -> Void, onTap: @escaping (String) -> Void) {
        self.onRegion = onRegion
        self.onTap = onTap
    }

    func apply(_ items: [MapMarker]) {
        guard let mapView else { return }
        let wanted = Dictionary(items.map { ($0.key, $0) }, uniquingKeysWith: { a, _ in a })
        for (key, annotation) in annotations where wanted[key] == nil {
            mapView.removeAnnotation(annotation)
            annotations[key] = nil
        }
        for (key, item) in wanted {
            if let existing = annotations[key] {
                if existing.imagePath != item.imagePath {
                    existing.imagePath = item.imagePath
                    mapView.view(for: existing)?.image = MarkerImages.image(path: item.imagePath, count: item.count)
                }
                continue
            }
            let annotation = ClusterAnnotation(key: key, coordinate: CLLocationCoordinate2D(latitude: item.latitude, longitude: item.longitude), count: item.count, imagePath: item.imagePath)
            annotations[key] = annotation
            mapView.addAnnotation(annotation)
        }
        MarkerImages.prepare(wanted.values.map { (path: $0.imagePath, count: $0.count) })
    }

    func fit(_ box: GeoBoundsInfo, animated: Bool) {
        guard let mapView else { return }
        var lonSpan = box.east - box.west
        if lonSpan < 0 { lonSpan += 360 }
        let region = MKCoordinateRegion(
            center: CLLocationCoordinate2D(latitude: (box.south + box.north) / 2, longitude: box.west + lonSpan / 2),
            span: MKCoordinateSpan(latitudeDelta: min(max((box.north - box.south) * 1.3, 0.01), 180), longitudeDelta: min(max(lonSpan * 1.3, 0.01), 360))
        )
        mapView.setRegion(region, animated: animated)
    }

    nonisolated func mapView(_ mapView: MKMapView, viewFor annotation: MKAnnotation) -> MKAnnotationView? {
        guard let cluster = annotation as? ClusterAnnotation else { return nil }
        let view = mapView.dequeueReusableAnnotationView(withIdentifier: "cluster") ?? MKAnnotationView(annotation: cluster, reuseIdentifier: "cluster")
        view.annotation = cluster
        view.canShowCallout = false
        view.image = MarkerImages.image(path: cluster.imagePath, count: cluster.count)
        let label = cluster.count == 1 ? "1 photo" : "\(cluster.count) photos"
        #if os(iOS)
        view.isAccessibilityElement = true
        view.accessibilityIdentifier = "map.cluster"
        view.accessibilityLabel = label
        view.accessibilityTraits = .button
        #else
        view.setAccessibilityElement(true)
        view.setAccessibilityIdentifier("map.cluster")
        view.setAccessibilityLabel(label)
        view.setAccessibilityRole(.button)
        #endif
        return view
    }

    nonisolated func mapView(_ mapView: MKMapView, didSelect view: MKAnnotationView) {
        guard let cluster = view.annotation as? ClusterAnnotation else { return }
        MainActor.assumeIsolated { onTap(cluster.key) }
        mapView.deselectAnnotation(cluster, animated: false)
    }

    nonisolated func mapViewDidChangeVisibleRegion(_ mapView: MKMapView) {
        MainActor.assumeIsolated {
            let now = Date()
            if now.timeIntervalSince(lastMovingReport) < 0.12 { return }
            lastMovingReport = now
            report(mapView)
        }
    }

    nonisolated func mapView(_ mapView: MKMapView, regionDidChangeAnimated animated: Bool) {
        MainActor.assumeIsolated {
            lastMovingReport = Date()
            report(mapView)
        }
    }

    private func report(_ mapView: MKMapView) {
        let rect = mapView.visibleMapRect
        let region = MKCoordinateRegion(rect)
        var west = region.center.longitude - region.span.longitudeDelta / 2
        var east = region.center.longitude + region.span.longitudeDelta / 2
        if west < -180 { west += 360 }
        if east > 180 { east -= 360 }
        let width = Double(max(mapView.bounds.width, 1))
        let zoom = log2(MKMapSize.world.width / max(rect.size.width, 1) * width / 256.0)
        onRegion(MapRegionUpdate(bounds: GeoBoundsInfo(south: max(region.center.latitude - region.span.latitudeDelta / 2, -90), west: west, north: min(region.center.latitude + region.span.latitudeDelta / 2, 90), east: east), zoom: zoom))
    }
}

@MainActor
struct BunkerliMapView {
    let initial: GeoBoundsInfo?
    let handle: MapHandle
    let onRegion: (MapRegionUpdate) -> Void
    let onTap: (String) -> Void

    func makeCoordinator() -> MapCoordinator { MapCoordinator(onRegion: onRegion, onTap: onTap) }

    fileprivate func make(_ coordinator: MapCoordinator) -> MKMapView {
        let view = MKMapView()
        view.pointOfInterestFilter = .excludingAll
        view.isPitchEnabled = false
        view.isRotateEnabled = false
        view.preferredConfiguration = MKStandardMapConfiguration(elevationStyle: .flat, emphasisStyle: .default)
        view.delegate = coordinator
        coordinator.mapView = view
        handle.view = view
        if let initial { coordinator.fit(initial, animated: false) }
        if let markers = handle.markers { coordinator.apply(markers) }
        return view
    }

    fileprivate func update(_ coordinator: MapCoordinator) {
        coordinator.onRegion = onRegion
        coordinator.onTap = onTap
    }
}

#if os(macOS)
extension BunkerliMapView: NSViewRepresentable {
    func makeNSView(context: Context) -> MKMapView { make(context.coordinator) }
    func updateNSView(_ view: MKMapView, context: Context) { update(context.coordinator) }
}
#else
extension BunkerliMapView: UIViewRepresentable {
    func makeUIView(context: Context) -> MKMapView { make(context.coordinator) }
    func updateUIView(_ view: MKMapView, context: Context) { update(context.coordinator) }
}
#endif

/// The Map tab: the library's located photos as clusters on Apple Maps (`PhotoMap`).
struct PhotoMapScreen: View {
    let model: PhotosModel
    var fullBleed = false
    @State private var accepted: Bool?
    @State private var handle = MapHandle()
    @State private var region: MapRegionUpdate?
    @State private var strip: [PhotoInfo] = []
    @State private var clusters: [String: GeoClusterInfo] = [:]
    @State private var images: [String: String] = [:]
    @State private var generation = 0
    @State private var safe: GeoBoundsInfo?
    @State private var pushedLevel: Int32?
    @State private var stripTask: Task<Void, Never>?
    @State private var indexing = false
    /// Nil until counted.
    @State private var located: UInt64?
    @State private var unindexed: UInt64 = 0
    @State private var extent: GeoBoundsInfo?

    private var marker: URL? { model.app.map { URL(fileURLWithPath: $0.core().localDataDir()).deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("map_notice_accepted") } }

    var body: some View {
        ZStack(alignment: .top) {
            if accepted == nil { Color.clear }
            else if accepted == false { notice }
            else { map }
        }
        .task {
            accepted = DevArgs.all.contains("--accept-map") || (marker.map { FileManager.default.fileExists(atPath: $0.path) } ?? false)
        }
        .task(id: model.version) {
            await recount()
            if region != nil, !Task.isCancelled { await refresh(force: true) }
        }
    }

    private func recount() async {
        guard let app = model.app else { return }
        let read = (await app.geoLocated(), await app.unindexedLocations(), await app.geoExtent())
        if !Task.isCancelled { (located, unindexed, extent) = read }
    }

    private var map: some View {
        VStack(spacing: 0) {
            ZStack(alignment: .top) {
                if located == nil {
                    Color.clear
                } else if located == 0 {
                    MessageState(symbol: "mappin", text: "No locations yet")
                } else {
                    BunkerliMapView(initial: extent, handle: handle, onRegion: { update in region = update; Task { await refresh() } }, onTap: { tapped($0) })
                        .ignoresSafeArea(edges: fullBleed ? .all : [])
                }
                if unindexed > 0 { indexBanner.padding(.horizontal, 16).padding(.top, 8) }
            }
            if let located, located > 0, !fullBleed { stripView }
        }
    }

    private static let stripSide: CGFloat = 36

    private var stripView: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            LazyHStack(spacing: 4) {
                ForEach(strip, id: \.key) { photo in
                    ThumbView(model: model, key: photo.key, side: Self.stripSide, turns: photo.quarterTurns)
                        .frame(width: Self.stripSide, height: Self.stripSide).clipShape(RoundedRectangle(cornerRadius: Theme.Radius.s))
                        .onTapGesture { open(strip, photo) }
                }
            }.padding(.horizontal, 16)
        }
        .frame(height: Self.stripSide).padding(.vertical, 8)
    }

    private var indexBanner: some View {
        HStack {
            Text(indexing ? "Reading locations…" : "\(unindexed) photos haven't been checked for a location").font(.app(size: 14))
            Spacer()
            if !indexing {
                Button("Index locations") { Task { await index() } }.buttonStyle(.plain).foregroundStyle(Theme.cipher).font(.app(size: 14))
            }
        }
        .padding(14).frame(maxWidth: 480, alignment: .leading)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.m).fill(Theme.raised))
        .overlay(RoundedRectangle(cornerRadius: Theme.Radius.m).strokeBorder(Theme.hairlineStrong))
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var notice: some View {
        VStack(spacing: 14) {
            Image(systemName: "checkmark.shield").font(.app(size: 28)).foregroundStyle(Theme.cipher)
            Text("The map uses Apple Maps").font(.app(size: 17, weight: .medium))
            Text("To draw the map, Apple's map service can tell which area you are viewing. It can't see where your photos are: their positions are drawn on this device only, from data that stays encrypted everywhere else.")
                .multilineTextAlignment(.center).foregroundStyle(Theme.inkDim).font(.app(size: 14))
            PillButton(label: "Show the map") { accept() }
        }
        .frame(maxWidth: 420).padding(32).frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func accept() {
        if let marker { try? Data().write(to: marker) }
        accepted = true
    }

    private func open(_ photos: [PhotoInfo], _ photo: PhotoInfo) {
        model.openPhoto(index: photos.firstIndex(where: { $0.key == photo.key }) ?? 0, key: photo.key, keys: photos.map(\.key))
    }

    private func tapped(_ key: String) {
        guard let cluster = clusters[key], let region, let app = model.app else { return }
        if cluster.count == 1 { open([cluster.cover], cluster.cover); return }
        if region.zoom >= 17 {
            let reach = 0.0004
            let box = GeoBoundsInfo(south: cluster.latitude - reach, west: cluster.longitude - reach, north: cluster.latitude + reach, east: cluster.longitude + reach)
            Task {
                let here = await app.geoPhotosIn(view: box, limit: 500)
                if let first = here.first { open(here, first) }
            }
            return
        }
        handle.zoomAt(latitude: cluster.latitude, longitude: cluster.longitude)
    }

    private func index() async {
        guard let app = model.app else { return }
        indexing = true
        defer { indexing = false }
        do {
            let found = try await app.indexLocations()
            model.toast(found == 0 ? "Done: none of those photos has a location." : "Found locations for \(found) photos.")
            await recount()
        } catch { model.toast("Couldn't index locations: \(PhotosModel.describe(error))") }
    }

    private func grown(_ b: GeoBoundsInfo, _ f: Double) -> GeoBoundsInfo { expanded(b, f) }

    private func refresh(force: Bool = false) async {
        guard let app = model.app, let region else { return }
        let visible = region.bounds
        let level = app.geoLevelFor(zoom: region.zoom)
        stripTask?.cancel()
        if !fullBleed {
            stripTask = Task {
                try? await Task.sleep(for: .milliseconds(500))
                if Task.isCancelled { return }
                let found = await app.geoPhotosIn(view: visible, limit: 60)
                if Task.isCancelled { return }
                let same = found.count == strip.count && found.first?.key == strip.first?.key && found.last?.key == strip.last?.key
                if !same { strip = found }
            }
        }
        if !force, level == pushedLevel, let safe, containsBounds(safe, visible) { return }
        generation += 1
        let mine = generation
        pushedLevel = level
        safe = expanded(visible, 0.25)
        let found = await app.geoClusters(view: expanded(visible, 0.5), zoom: region.zoom, limit: 400)
        guard mine == generation else { return }
        func keyOf(_ c: GeoClusterInfo) -> String { "\(c.cover.key)#\(c.count)" }
        clusters = Dictionary(found.map { (keyOf($0), $0) }, uniquingKeysWith: { a, _ in a })
        func markers() -> [MapMarker] { found.map { MapMarker(key: keyOf($0), latitude: $0.latitude, longitude: $0.longitude, count: Int($0.count), imagePath: images[$0.cover.key]) } }
        handle.setMarkers(markers())
        func contains(_ c: GeoClusterInfo) -> Bool { boundsContains(visible, c.latitude, c.longitude) }
        func load(_ group: [GeoClusterInfo]) async -> Bool {
            var any = false
            await withTaskGroup(of: (String, String?).self) { tasks in
                for c in group where images[c.cover.key] == nil {
                    tasks.addTask {
                        let path = await Self.thumbnailPath(app: app, key: c.cover.key)
                        return (c.cover.key, path)
                    }
                }
                for await (key, path) in tasks { if let path { images[key] = path; any = true } }
            }
            return any
        }
        if await load(found.filter(contains)), mine == generation { handle.setMarkers(markers()) }
        if await load(found.filter { !contains($0) }), mine == generation { handle.setMarkers(markers()) }
    }

    private static func thumbnailPath(app: PhotosApp, key: String) async -> String? {
        await withCheckedContinuation { continuation in
            let sink = PathSink { continuation.resume(returning: $0) }
            _ = app.requestThumbnailForKey(key: key, sink: sink)
        }
    }
}

private final class PathSink: TileSink, @unchecked Sendable {
    private let done: @Sendable (String?) -> Void
    private let once = NSLock()
    private var finished = false
    init(_ done: @escaping @Sendable (String?) -> Void) { self.done = done }
    private func finish(_ path: String?) {
        once.lock(); defer { once.unlock() }
        if finished { return }
        finished = true
        done(path)
    }
    func loaded(hash: String, path: String) { finish(path) }
    func deferred() { finish(nil) }
    func failed(hash: String, message: String) { finish(nil) }
}

func boundsWraps(_ b: GeoBoundsInfo) -> Bool { b.west > b.east }

func boundsContains(_ b: GeoBoundsInfo, _ lat: Double, _ lon: Double) -> Bool {
    if lat < b.south || lat > b.north { return false }
    return boundsWraps(b) ? (lon >= b.west || lon <= b.east) : (lon >= b.west && lon <= b.east)
}

func containsBounds(_ b: GeoBoundsInfo, _ other: GeoBoundsInfo) -> Bool {
    if boundsWraps(b) || boundsWraps(other) { return false }
    return b.south <= other.south && b.north >= other.north && b.west <= other.west && b.east >= other.east
}

func expanded(_ b: GeoBoundsInfo, _ fraction: Double) -> GeoBoundsInfo {
    let lonSpan = boundsWraps(b) ? b.east - b.west + 360 : b.east - b.west
    let lat = (b.north - b.south) * fraction
    let lon = lonSpan * fraction
    let s = min(max(b.south - lat, -85), 85)
    let n = min(max(b.north + lat, -85), 85)
    if lonSpan + 2 * lon >= 360 { return GeoBoundsInfo(south: s, west: -180, north: n, east: 180) }
    var w = b.west - lon
    var e = b.east + lon
    if w < -180 { w += 360 }
    if e > 180 { e -= 360 }
    return GeoBoundsInfo(south: s, west: w, north: n, east: e)
}
