import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// A size of the system font that follows the reader's text size (Dynamic Type) on iOS: at the
/// default size it is exactly `size`, and it grows and shrinks with the text style nearest that
/// size, as `@ScaledMetric` does. The Mac has no Dynamic Type, so there it is `size`.
/// Set it with `.font(_:)` like a `Font`: `.font(.app(size: 15))`, `.font(Theme.Text.row)`.
public struct AppFont: Hashable, Sendable {
    public let size: CGFloat
    public var weight: Font.Weight = .regular
    public var design: Font.Design = .default
    public var digits = false

    public static func app(size: CGFloat, weight: Font.Weight = .regular, design: Font.Design = .default) -> AppFont {
        AppFont(size: size, weight: weight, design: design)
    }

    public func weight(_ weight: Font.Weight) -> AppFont {
        var font = self
        font.weight = weight
        return font
    }

    /// Figures of one width, for counts and sizes that change while shown.
    public func monospacedDigit() -> AppFont {
        var font = self
        font.digits = true
        return font
    }

    /// The iOS text style whose default size is nearest `size`, which this font scales with.
    public var textStyle: Font.TextStyle {
        switch size {
        case ..<11.5: .caption2
        case ..<12.5: .caption
        case ..<14: .footnote
        case ..<15.5: .subheadline
        case ..<16.5: .callout
        case ..<18.5: .body
        case ..<21: .title3
        case ..<25: .title2
        case ..<31: .title
        default: .largeTitle
        }
    }

    /// The same font for UIKit and AppKit views at the text size `type` (a SwiftUI view's
    /// `dynamicTypeSize`, handed down to the UIKit view it hosts).
    public func platformFont(_ type: DynamicTypeSize = .large) -> PlatformFont {
        #if os(macOS)
        let base = NSFont.systemFont(ofSize: size, weight: NSFont.Weight(weight))
        #else
        let base = metrics.scaledFont(for: UIFont.systemFont(ofSize: size, weight: UIFont.Weight(weight)), compatibleWith: Self.traits(type))
        #endif
        guard digits else { return base }
        return PlatformFont.monospacedDigitSystemFont(ofSize: base.pointSize, weight: PlatformFont.Weight(weight))
    }

    /// A length that goes with this font (a line's height, a row's) at the text size `type`:
    /// `value` at the default size, scaled as the font is.
    public func scaled(_ value: CGFloat, _ type: DynamicTypeSize) -> CGFloat {
        #if os(macOS)
        value
        #else
        metrics.scaledValue(for: value, compatibleWith: Self.traits(type)).rounded(.up)
        #endif
    }

    #if os(iOS)
    private var metrics: UIFontMetrics { UIFontMetrics(forTextStyle: UIFont.TextStyle(textStyle)) }

    private static func traits(_ type: DynamicTypeSize) -> UITraitCollection {
        UITraitCollection(preferredContentSizeCategory: UIContentSizeCategory(type))
    }
    #endif
}

private struct ScaledFont: ViewModifier {
    let font: AppFont
    @ScaledMetric private var size: CGFloat

    init(_ font: AppFont) {
        self.font = font
        _size = ScaledMetric(wrappedValue: font.size, relativeTo: font.textStyle)
    }

    func body(content: Content) -> some View {
        let system = Font.system(size: size, weight: font.weight, design: font.design)
        content.font(font.digits ? system.monospacedDigit() : system)
    }
}

private struct ScaledWidth: ViewModifier {
    @ScaledMetric private var width: CGFloat

    init(_ width: CGFloat, font: AppFont) {
        _width = ScaledMetric(wrappedValue: width, relativeTo: font.textStyle)
    }

    func body(content: Content) -> some View {
        content.frame(width: width)
    }
}

public extension View {
    func font(_ font: AppFont) -> some View {
        modifier(ScaledFont(font))
    }

    /// A fixed width that grows with `font`, for the column a row's symbol sits in, so a larger
    /// symbol does not run into the text beside it.
    func frame(width: CGFloat, scaledWith font: AppFont) -> some View {
        modifier(ScaledWidth(width, font: font))
    }
}

private extension PlatformFont.Weight {
    init(_ weight: Font.Weight) {
        switch weight {
        case .ultraLight: self = .ultraLight
        case .thin: self = .thin
        case .light: self = .light
        case .medium: self = .medium
        case .semibold: self = .semibold
        case .bold: self = .bold
        case .heavy: self = .heavy
        case .black: self = .black
        default: self = .regular
        }
    }
}

#if os(iOS)
private extension UIFont.TextStyle {
    init(_ style: Font.TextStyle) {
        switch style {
        case .largeTitle: self = .largeTitle
        case .title: self = .title1
        case .title2: self = .title2
        case .title3: self = .title3
        case .headline: self = .headline
        case .subheadline: self = .subheadline
        case .callout: self = .callout
        case .footnote: self = .footnote
        case .caption: self = .caption1
        case .caption2: self = .caption2
        default: self = .body
        }
    }
}
#endif
