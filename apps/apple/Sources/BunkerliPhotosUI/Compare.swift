import BunkerliUI
import CoreGraphics
import ImageIO
import BunkerliKit
import SwiftUI

/// A picture read from its original: what to draw and its pixels.
struct LoadedPicture: @unchecked Sendable {
    let path: String
    let image: CGImage
    let rgba: Data
    let width: Int
    let height: Int
}

/// Reads the picture at `path` with the platform's codec (so HEIC works), orientation applied.
func decodePicture(path: String) -> LoadedPicture? {
    let url = URL(fileURLWithPath: path) as CFURL
    guard let source = CGImageSourceCreateWithURL(url, nil),
          let props = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
          let w = props[kCGImagePropertyPixelWidth] as? Int, let h = props[kCGImagePropertyPixelHeight] as? Int else { return nil }
    let options: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceThumbnailMaxPixelSize: max(w, h),
        kCGImageSourceShouldCacheImmediately: true,
    ]
    guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return nil }
    let (width, height) = (image.width, image.height)
    var data = Data(count: width * height * 4)
    let drawn = data.withUnsafeMutableBytes { buffer -> Bool in
        guard let context = CGContext(data: buffer.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                      space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return false }
        context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        return true
    }
    return drawn ? LoadedPicture(path: path, image: image, rgba: data, width: width, height: height) : nil
}

/// The original of photo `key` on this device (fetched if needed), or nil; cancelled with the task.
func originalPath(_ app: PhotosApp, key: String) async -> String? {
    var ticket: TileTicket?
    return await withTaskCancellationHandler {
        await withCheckedContinuation { (c: CheckedContinuation<String?, Never>) in
            ticket = app.requestOriginal(key: key, high: true, sink: OriginalWaiter(onStart: {}, onDone: { path, _ in c.resume(returning: path) }))
        }
    } onCancel: { ticket?.cancel() }
}

/// A picture drawn from RGBA pixels (a map the core made).
func image(rgba: Data, width: Int, height: Int) -> CGImage? {
    guard let provider = CGDataProvider(data: rgba as CFData) else { return nil }
    return CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                   bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue), provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
}

private let modes = ["Side by side", "Flip", "Difference", "Signed", "SSIM", "Spectrum", "Noise"]
private let modeTips = [
    "Show both photos next to each other, zooming together",
    "Tap the photo to switch between them",
    "Show where the photos differ",
    "Show which photo is brighter where: red for A, blue for B",
    "Show where the structure differs (structural similarity)",
    "Show how much fine detail each photo has (frequency spectrum)",
    "Show where each photo is noisy",
]
private let gainModes: Set<Int> = [2, 3, 4, 6]
private let gains = [1, 4, 16]
private let viewNames = [2: "diff", 3: "signed", 4: "ssim", 5: "spectrum", 6: "noise"]

/// Two photos of a group, drawn from their originals so compression shows: side by side with one
/// shared zoom and pan, flipped between with a tap, or as a map of where they differ, with what is
/// stored about each and how far apart they are (`ComparePhotosScreen`).
@MainActor
@Observable
final class CompareModel {
    @ObservationIgnored private weak var model: PhotosModel?
    let keys: [String]
    let names: [String]
    var a = 0
    var b = 1
    var mode = 0
    var gain = 1
    var showB = false
    var scale: CGFloat = 1
    var offset: CGSize = .zero
    private(set) var pictures: [String: LoadedPicture] = [:]
    private(set) var comparison: PictureComparison?
    private(set) var infoA: ComparedPictureInfo?
    private(set) var infoB: ComparedPictureInfo?
    private(set) var difference: ComparedDifferenceInfo?
    private(set) var fineShares: [Double]?
    private(set) var views: [String: [CGImage]] = [:]
    private(set) var tooSmall = false
    private(set) var failed = false
    @ObservationIgnored private var qualities: [String: ComparedPictureInfo] = [:]
    @ObservationIgnored private var generation = 0
    @ObservationIgnored private var loading: Task<Void, Never>?
    @ObservationIgnored private var computing: Set<String> = []

    init(model: PhotosModel, keys: [String], names: [String]) {
        self.model = model
        self.keys = keys
        self.names = names
    }

    var viewKey: String? { viewNames[mode].map { name in ["diff", "signed", "ssim", "noise"].contains(name) ? "\(name):\(gain)" : name } }

    func start() { load() }

    /// The screen went: stop loading.
    func stop() {
        generation += 1
        loading?.cancel()
    }

    func resetZoom() {
        scale = 1
        offset = .zero
    }

    func pick(a: Int? = nil, b: Int? = nil) {
        var (na, nb) = (a ?? self.a, b ?? self.b)
        if na == nb {
            if a != nil { nb = self.a } else { na = self.b }
        }
        self.a = na
        self.b = nb
        resetZoom()
        load()
    }

    func setGain(_ index: Int) {
        gain = gains[index]
        ensureView()
    }

    func setMode(_ index: Int) {
        mode = index
        ensureView()
    }

    private func originalFile(_ app: PhotosApp, _ key: String) async -> String? {
        if let held = pictures[key]?.path { return held }
        return await originalPath(app, key: key)
    }

    private func load() {
        generation += 1
        let run = generation
        loading?.cancel()
        failed = false
        comparison = nil
        difference = nil
        fineShares = nil
        tooSmall = false
        views = [:]
        computing = []
        guard let app = model?.app else { return }
        let (ka, kb) = (keys[a], keys[b])
        loading = Task {
            for key in [ka, kb] where pictures[key] == nil {
                guard let path = await originalFile(app, key), !Task.isCancelled, run == generation else { if run == generation { failed = true }; return }
                guard let decoded = await Task.detached(priority: .userInitiated, operation: { decodePicture(path: path) }).value else { if run == generation { failed = true }; return }
                guard run == generation else { return }
                pictures[key] = decoded
            }
            guard let pa = pictures[ka], let pb = pictures[kb], run == generation else { return }
            do {
                let compared = try await PictureComparison(aPath: pa.path, aRgba: pa.rgba, aWidth: UInt32(pa.width), aHeight: UInt32(pa.height),
                                                           bPath: pb.path, bRgba: pb.rgba, bWidth: UInt32(pb.width), bHeight: UInt32(pb.height))
                let made = (compared, compared.pictureA(), compared.pictureB(), await compared.difference())
                guard run == generation else { return }
                comparison = made.0
                infoA = made.1
                infoB = made.2
                difference = made.3
                ensureView()
            } catch {
                guard run == generation else { return }
                Log.error("compare: \(PhotosModel.describe(error))")
                failed = true
            }
        }
    }

    /// Works out the picture the current mode shows, once per pair and gain.
    func ensureView() {
        guard let key = viewKey, let comparison, let name = viewNames[mode], views[key] == nil, computing.insert(key).inserted else { return }
        let (run, gain) = (generation, self.gain)
        Task {
            let maps = await comparison.view(mode: name, gain: UInt32(gain))
            computing.remove(key)
            guard run == generation else { return }
            let images = maps.compactMap { image(rgba: $0.rgba, width: Int($0.width), height: Int($0.height)) }
            if maps.isEmpty { tooSmall = true }
            views[key] = images
            if name == "spectrum" { fineShares = comparison.fineShares() }
        }
    }
}

struct CompareScreen: View {
    let model: PhotosModel
    @State private var compare: CompareModel

    init(model: PhotosModel, keys: [String]) {
        self.model = model
        let names = keys.map { model.app?.photoByKey(key: $0)?.name ?? $0 }
        _compare = State(initialValue: CompareModel(model: model, keys: keys, names: names))
    }

    var body: some View {
        Screen(floating: false) {
            Header(title: "Compare", back: { model.pop() }) {
                MacIconButton(symbol: "arrow.counterclockwise", label: "Reset zoom") { compare.resetZoom() }
            }
        } content: {
            VStack(spacing: 0) {
                controls
                if compare.mode >= 2 { legend }
                if compare.keys.count > 2 { picker }
                viewer.frame(maxHeight: .infinity)
                facts
            }
            .frame(maxWidth: .infinity)
        }
        .onAppear { compare.start() }
        .onDisappear { compare.stop() }
        .escape(model) { model.pop(); return true }
    }

    private var controls: some View {
        HStack(alignment: .center, spacing: Theme.Space.md) {
            ScrollView(.horizontal, showsIndicators: false) {
                FlatSegments(labels: modes, index: compare.mode, tips: modeTips) { compare.setMode($0) }
            }
            if gainModes.contains(compare.mode) {
                FlatSegments(labels: gains.map { "\($0)×" }, index: gains.firstIndex(of: compare.gain) ?? 0, tips: gains.map { "Make differences \($0) times stronger" }) { compare.setGain($0) }
            }
        }
        .frame(minHeight: 32)
        .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.sm)
    }

    private var picker: some View {
        HStack(spacing: Theme.Space.md) {
            choice("A", compare.a) { compare.pick(a: $0) }
            choice("B", compare.b) { compare.pick(b: $0) }
        }
        .padding(.horizontal, Theme.Space.lg).padding(.bottom, Theme.Space.sm)
    }

    private func choice(_ label: String, _ current: Int, _ pick: @escaping (Int) -> Void) -> some View {
        HStack(spacing: Theme.Space.sm) {
            Text(label).font(Theme.Text.data).foregroundStyle(Theme.inkFaint)
            ScrollView(.horizontal, showsIndicators: false) {
                FlatSegments(labels: compare.keys.indices.map { "\($0 + 1)" }, index: current, tips: compare.names, onChange: pick)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    // MARK: key

    private func number(_ value: Double, _ places: Int = 1) -> String {
        value == value.rounded() ? String(Int(value)) : String(format: "%.\(places)f", value)
    }

    private func color(_ c: [UInt8]) -> Color { Color(red: Double(c[0]) / 255, green: Double(c[1]) / 255, blue: Double(c[2]) / 255) }

    private var legend: some View {
        let gain = Double(compare.gain)
        let heat = heatStops.map(color)
        let last = heatStops.count - 1
        let colors: [Color]
        let labels: [String]
        let caption: String
        switch compare.mode {
        case 3:
            colors = [color(signedNegative[2]), color(signedNegative[1]), .black, color(signedPositive[1]), color(signedPositive[2])]
            labels = ["B +\(number(64 / gain))", "", "0", "", "A +\(number(64 / gain))"]
            caption = "Brightness levels, of 255, by which A (red) or B (blue) is brighter"
        case 4:
            colors = heat
            labels = (0...last).map { String(format: "%.3f", Double($0) * 16 / gain / 255) + ($0 == last ? "+" : "") }
            caption = "1 − SSIM per 8×8 window: 0 is the same structure"
        case 5:
            colors = heat
            labels = ["less", "", "", "", "more"]
            caption = "Detail by scale: coarse in the middle, fine at the edges; both on one scale"
        case 6:
            colors = heat
            labels = (0...last).map { number(Double($0) / gain, 2) + ($0 == last ? "+" : "") }
            caption = "Estimated noise (σ, in levels of 255) per 16×16 block"
        default:
            colors = heat
            labels = (0...last).map { number(Double($0) * 16 / gain) + ($0 == last ? "+" : "") }
            caption = "Brightness levels changed, out of 255"
        }
        return VStack(alignment: .leading, spacing: 2) {
            LinearGradient(colors: colors, startPoint: .leading, endPoint: .trailing).frame(height: 8).clipShape(RoundedRectangle(cornerRadius: 2))
            HStack { ForEach(Array(labels.enumerated()), id: \.offset) { i, label in
                Text(label).font(Theme.Text.data).foregroundStyle(Theme.inkFaint)
                if i < labels.count - 1 { Spacer(minLength: 0) }
            } }
            Text(caption).font(Theme.Text.data).foregroundStyle(Theme.inkFaint)
        }
        .padding(.horizontal, Theme.Space.lg).padding(.bottom, Theme.Space.sm)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Colour key: \(caption), from \(labels.first ?? "") to \(labels.last ?? "")")
    }

    // MARK: viewer

    @ViewBuilder
    private var viewer: some View {
        let pa = compare.pictures[compare.keys[compare.a]], pb = compare.pictures[compare.keys[compare.b]]
        if compare.failed {
            MessageState(text: "Couldn't load the photos")
        } else if let pa, let pb, compare.difference != nil {
            switch compare.mode {
            case 0:
                HStack(spacing: 0) {
                    pane(pa.image, "A · \(compare.names[compare.a])")
                    Rectangle().fill(Theme.hairline).frame(width: 0.5)
                    pane(pb.image, "B · \(compare.names[compare.b])")
                }
            case 1:
                pane(compare.showB ? pb.image : pa.image, compare.showB ? "B · \(compare.names[compare.b])" : "A · \(compare.names[compare.a])")
                    .contentShape(Rectangle())
                    .onTapGesture { compare.showB.toggle() }
            default:
                derived
            }
        } else {
            ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    @ViewBuilder
    private var derived: some View {
        if let key = compare.viewKey, let images = compare.views[key] {
            if images.count == 2 {
                HStack(spacing: 0) {
                    pane(images[0], "A · \(compare.names[compare.a])")
                    Rectangle().fill(Theme.hairline).frame(width: 0.5)
                    pane(images[1], "B · \(compare.names[compare.b])")
                }
            } else if let first = images.first {
                pane(first, modes[compare.mode])
            } else {
                MessageState(text: compare.mode == 4 ? "The photos are too small for this view" : "Nothing to show")
            }
        } else {
            ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    private func pane(_ image: CGImage, _ label: String) -> some View {
        ZoomPane(image: image, scale: Binding(get: { compare.scale }, set: { compare.scale = $0 }), offset: Binding(get: { compare.offset }, set: { compare.offset = $0 }))
            .overlay(alignment: .topLeading) {
                Text(label).font(Theme.Text.data).foregroundStyle(Theme.onScrim)
                    .padding(.horizontal, Theme.Space.sm).padding(.vertical, 2)
                    .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(Theme.scrim))
                    .padding(Theme.Space.sm).allowsHitTesting(false)
            }
    }

    // MARK: facts

    @ViewBuilder
    private var facts: some View {
        if let infoA = compare.infoA, let infoB = compare.infoB {
            ScrollView {
                ItemGroup("Compared") {
                    factRow("A", compare.names[compare.a], infoA)
                    factRow("B", compare.names[compare.b], infoB)
                    noiseRow(infoA, infoB)
                    if let difference = compare.difference { differenceRow(difference) }
                }
                .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.sm)
            }
            .frame(maxHeight: 230)
        }
    }

    private func factRow(_ label: String, _ name: String, _ p: ComparedPictureInfo) -> some View {
        var facts = ["\(p.width) × \(p.height)", formatBytes(Int64(p.fileBytes)), String(format: "%.2f bits per pixel", p.bitsPerPixel)]
        if let quality = p.jpegQuality { facts.append("JPEG quality about \(quality)") }
        let measured = ["noise " + String(format: "%.2f", p.noise), "blockiness " + String(format: "%.3f", p.blockiness), "detail " + String(format: "%.0f", p.detail)]
        return VStack(alignment: .leading, spacing: 0) {
            Text("\(label) · \(name)").font(Theme.Text.row).lineLimit(1)
            Text(facts.joined(separator: " · ")).font(Theme.Text.data).foregroundStyle(Theme.inkFaint)
            Text(measured.joined(separator: " · ")).font(Theme.Text.data).foregroundStyle(Theme.inkFaint)
        }
        .padding(.vertical, Theme.Space.sm)
    }

    private func noiseRow(_ a: ComparedPictureInfo, _ b: ComparedPictureInfo) -> some View {
        func which(_ x: Double, _ y: Double, _ what: String) -> String {
            let ratio = x > y ? x / y : y / x
            if y <= 0 || x <= 0 || ratio < 1.05 { return "About the same \(what)" }
            return "\(x > y ? "A" : "B") has more \(what) (" + String(format: "%.2f", x) + " against " + String(format: "%.2f", y) + ")"
        }
        var facts = [which(a.noise, b.noise, "noise"), which(a.blockiness - 1, b.blockiness - 1, "visible block grid")]
        if let fine = compare.fineShares { facts.append("Energy in the finest detail: A " + String(format: "%.1f", fine[0] * 100) + "%, B " + String(format: "%.1f", fine[1] * 100) + "%") }
        return VStack(alignment: .leading, spacing: 0) {
            Text("Noisier").font(Theme.Text.row)
            ForEach(facts, id: \.self) { Text($0).font(Theme.Text.data).foregroundStyle(Theme.inkFaint) }
        }
        .padding(.vertical, Theme.Space.sm)
    }

    private func differenceRow(_ d: ComparedDifferenceInfo) -> some View {
        var facts = [
            "Average difference " + String(format: "%.2f", d.meanDifference) + " of 255",
            String(format: "%.1f", d.changedShare * 100) + "% of pixels differ by more than \(d.changedThreshold)",
            d.psnr.isInfinite ? "identical" : "PSNR " + String(format: "%.1f", d.psnr) + " dB",
        ]
        if let ssim = d.ssimMean { facts.append("SSIM " + String(format: "%.4f", ssim)) }
        if d.resampled { facts.append("B was resized to match A") }
        return VStack(alignment: .leading, spacing: 0) {
            Text("Difference").font(Theme.Text.row)
            Text(facts.joined(separator: " · ")).font(Theme.Text.data).foregroundStyle(Theme.inkFaint)
        }
        .padding(.vertical, Theme.Space.sm)
    }
}

private let heatStops: [[UInt8]] = [[0, 0, 0], [20, 30, 200], [190, 40, 190], [250, 140, 30], [255, 240, 80]]
private let signedPositive: [[UInt8]] = [[0, 0, 0], [230, 40, 40], [255, 215, 90]]
private let signedNegative: [[UInt8]] = [[0, 0, 0], [40, 90, 235], [90, 225, 255]]

/// A picture that zooms (pinch, up to 16x) and pans together with its sibling pane: the scale and
/// offset are shared.
private struct ZoomPane: View {
    let image: CGImage
    @Binding var scale: CGFloat
    @Binding var offset: CGSize
    @State private var startScale: CGFloat?
    @State private var startOffset: CGSize?

    var body: some View {
        GeometryReader { box in
            Image(decorative: image, scale: 1)
                .resizable().interpolation(.medium).aspectRatio(contentMode: .fit)
                .frame(width: box.size.width, height: box.size.height)
                .scaleEffect(scale)
                .offset(offset)
                .clipped()
                .contentShape(Rectangle())
                .gesture(
                    MagnifyGesture()
                        .onChanged { value in
                            let base = startScale ?? scale
                            startScale = base
                            scale = min(max(base * value.magnification, 1), 16)
                            offset = clamp(offset, in: box.size)
                        }
                        .onEnded { _ in startScale = nil }
                )
                .simultaneousGesture(
                    DragGesture()
                        .onChanged { value in
                            guard scale > 1 else { return }
                            let base = startOffset ?? offset
                            startOffset = base
                            offset = clamp(CGSize(width: base.width + value.translation.width, height: base.height + value.translation.height), in: box.size)
                        }
                        .onEnded { _ in startOffset = nil }
                )
        }
        .clipped()
    }

    private func clamp(_ offset: CGSize, in size: CGSize) -> CGSize {
        let limit = CGSize(width: size.width * (scale - 1) / 2, height: size.height * (scale - 1) / 2)
        return CGSize(width: min(max(offset.width, -limit.width), limit.width), height: min(max(offset.height, -limit.height), limit.height))
    }
}
