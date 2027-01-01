import SwiftUI
#if os(macOS)
import AppKit

public typealias PlatformImage = NSImage
public typealias PlatformColor = NSColor
public typealias PlatformView = NSView

public extension Color {
    init(platform color: NSColor) { self.init(nsColor: color) }
}

public extension Image {
    init(platformImage image: NSImage) { self.init(nsImage: image) }
}

/// The screen's pixels per point.
@MainActor
public var screenScale: CGFloat { NSScreen.main?.backingScaleFactor ?? 2 }

/// A view's own layer that never fades in: a collection view un-hides a reused item's view, and a
/// plain `CALayer` (the view is not its delegate) answers with Core Animation's 0.25 s order-in fade.
public func stillRootLayer() -> CALayer {
    let layer = CALayer()
    layer.actions = [kCAOnOrderIn: NSNull(), kCAOnOrderOut: NSNull(), kCATransition: NSNull(), "hidden": NSNull(), "sublayers": NSNull()]
    return layer
}

#else
import UIKit

public typealias PlatformImage = UIImage
public typealias PlatformColor = UIColor
public typealias PlatformView = UIView

public extension Color {
    init(platform color: UIColor) { self.init(uiColor: color) }
}

public extension Image {
    init(platformImage image: UIImage) { self.init(uiImage: image) }
}

@MainActor
public var screenScale: CGFloat { UITraitCollection.current.displayScale > 0 ? UITraitCollection.current.displayScale : 3 }

public extension UIImage {
    /// `NSImage(cgImage:size:)`: a picture of `size` points, at the screen's scale.
    convenience init(cgImage: CGImage, size: CGSize) {
        let scale = size.width > 0 ? CGFloat(cgImage.width) / size.width : 1
        self.init(cgImage: cgImage, scale: scale, orientation: .up)
    }

    var cgImageValue: CGImage? { cgImage }
}
#endif

#if os(macOS)
public extension NSImage {
    var cgImageValue: CGImage? { cgImage(forProposedRect: nil, context: nil, hints: nil) }
}
#endif

/// Whether this is the phone app (iOS's tabs and navigation bars) rather than the Mac's sidebar.
public let isPhone: Bool = {
    #if os(iOS)
    true
    #else
    false
    #endif
}()

#if os(macOS)
public typealias PlatformFont = NSFont
#else
public typealias PlatformFont = UIFont
#endif

/// A view drawn in layers, the same on both platforms: subclasses lay out in `layoutLayers()` with
/// the origin at the top left, and set their colours in `applyColors()`, which runs again when the
/// appearance changes.
open class LayerView: PlatformView {
    public var root: CALayer {
        #if os(macOS)
        layer!
        #else
        layer
        #endif
    }

    public var displayScale: CGFloat {
        #if os(macOS)
        window?.backingScaleFactor ?? 2
        #else
        traitCollection.displayScale > 0 ? traitCollection.displayScale : 3
        #endif
    }

    public override init(frame: CGRect) {
        super.init(frame: frame)
        #if os(macOS)
        wantsLayer = true
        layer = stillRootLayer()
        #else
        registerForTraitChanges([UITraitUserInterfaceStyle.self]) { (view: LayerView, _: UITraitCollection) in view.recolor() }
        #endif
    }

    public required init?(coder: NSCoder) { fatalError() }

    open func layoutLayers() {}
    open func applyColors() {}

    /// `color` as this view's appearance shows it.
    public func cg(_ color: PlatformColor) -> CGColor {
        #if os(macOS)
        var out = color.cgColor
        effectiveAppearance.performAsCurrentDrawingAppearance { out = color.cgColor }
        return out
        #else
        color.resolvedColor(with: traitCollection).cgColor
        #endif
    }

    public func recolor() {
        #if os(macOS)
        effectiveAppearance.performAsCurrentDrawingAppearance { applyColors() }
        #else
        applyColors()
        #endif
    }

    /// What VoiceOver reads for this view.
    public func describe(_ text: String?) {
        #if os(macOS)
        setAccessibilityLabel(text)
        #else
        isAccessibilityElement = text != nil
        accessibilityLabel = text
        #endif
    }

    public func setNeedsRelayout() {
        #if os(macOS)
        needsLayout = true
        #else
        setNeedsLayout()
        #endif
    }

    #if os(macOS)
    open override var isFlipped: Bool { true }

    open override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        recolor()
    }

    open override func layout() {
        super.layout()
        layoutLayers()
    }
    #else
    open override func layoutSubviews() {
        super.layoutSubviews()
        layoutLayers()
    }
    #endif
}

/// One line of text in a `LayerView`.
#if os(macOS)
public final class TileLabel: NSTextField {
    public init() {
        super.init(frame: .zero)
        isEditable = false
        isSelectable = false
        isBordered = false
        drawsBackground = false
        lineBreakMode = .byTruncatingTail
    }

    public required init?(coder: NSCoder) { fatalError() }

    public var text: String {
        get { stringValue }
        set { stringValue = newValue }
    }

    public var align: NSTextAlignment {
        get { alignment }
        set { alignment = newValue }
    }
}
#else
public final class TileLabel: UILabel {
    public init() {
        super.init(frame: .zero)
        lineBreakMode = .byTruncatingTail
    }

    public required init?(coder: NSCoder) { fatalError() }

    public var align: NSTextAlignment {
        get { textAlignment }
        set { textAlignment = newValue }
    }

    public var stringValue: String {
        get { text ?? "" }
        set { text = newValue }
    }
}
#endif

/// An SF Symbol tinted with a colour that follows the appearance, for a layer's contents.
@MainActor
public func tintedSymbol(_ name: String, pointSize: CGFloat, weight: Font.Weight = .regular, color: PlatformColor, in view: LayerView) -> CGImage? {
    #if os(macOS)
    var image: CGImage?
    view.effectiveAppearance.performAsCurrentDrawingAppearance {
        let resolved = NSColor(cgColor: color.cgColor) ?? color
        image = symbolImage(name, pointSize: pointSize, weight: weight, tint: resolved)
    }
    return image
    #else
    symbolImage(name, pointSize: pointSize, weight: weight, tint: color.resolvedColor(with: view.traitCollection))
    #endif
}

#if os(macOS)
public typealias PlatformEdgeInsets = NSEdgeInsets
#else
public typealias PlatformEdgeInsets = UIEdgeInsets
#endif

/// The height of the screen the app is on.
@MainActor
public var screenHeight: CGFloat {
    #if os(macOS)
    NSScreen.main?.visibleFrame.height ?? 800
    #else
    (UIApplication.shared.connectedScenes.first as? UIWindowScene)?.screen.bounds.height ?? 800
    #endif
}

/// Puts `text` on the system pasteboard.
@MainActor
public func copyToPasteboard(_ text: String) {
    #if os(macOS)
    NSPasteboard.general.clearContents()
    NSPasteboard.general.setString(text, forType: .string)
    #else
    UIPasteboard.general.string = text
    #endif
}

/// A picture drawn with Core Graphics at `scale`, origin top left, for layers on either platform.
public func drawnImage(size: CGSize, scale: CGFloat = 3, _ draw: (CGContext) -> Void) -> CGImage? {
    let width = Int(ceil(size.width * scale)), height = Int(ceil(size.height * scale))
    guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
    context.translateBy(x: 0, y: CGFloat(height))
    context.scaleBy(x: scale, y: -scale)
    draw(context)
    return context.makeImage()
}

/// The pixels per point of every `symbolImage`; a layer showing one unscaled sets this as its `contentsScale`.
public let symbolScale: CGFloat = 3

/// An SF Symbol in `tint`, as a picture of exactly its point size times `scale` pixels.
public func symbolImage(_ name: String, pointSize: CGFloat, weight: Font.Weight = .regular, tint: PlatformColor, scale: CGFloat = symbolScale) -> CGImage? {
    #if os(macOS)
    let nsWeight: NSFont.Weight = weight == .medium ? .medium : weight == .semibold ? .semibold : weight == .light ? .light : .regular
    guard let glyph = NSImage(systemSymbolName: name, accessibilityDescription: nil)?.withSymbolConfiguration(.init(pointSize: pointSize, weight: nsWeight)) else { return nil }
    let width = Int(ceil(glyph.size.width * scale)), height = Int(ceil(glyph.size.height * scale))
    guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
    context.scaleBy(x: scale, y: scale)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
    let rect = CGRect(origin: .zero, size: glyph.size)
    glyph.draw(in: rect)
    tint.set()
    rect.fill(using: .sourceAtop)
    NSGraphicsContext.restoreGraphicsState()
    return context.makeImage()
    #else
    let uiWeight: UIImage.SymbolWeight = weight == .medium ? .medium : weight == .semibold ? .semibold : weight == .light ? .light : .regular
    guard let glyph = UIImage(systemName: name, withConfiguration: UIImage.SymbolConfiguration(pointSize: pointSize, weight: uiWeight))?.withTintColor(tint, renderingMode: .alwaysOriginal) else { return nil }
    let format = UIGraphicsImageRendererFormat()
    format.scale = scale
    return UIGraphicsImageRenderer(size: glyph.size, format: format).image { _ in glyph.draw(at: .zero) }.cgImage
    #endif
}

