import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// The design system's tokens (design-system.md §2 and §4), following the system appearance and
/// the system font. The background tones are the system's own, as on the Flutter apps.
public enum Theme {
    /// `light` or `dark` as the appearance being drawn asks, resolved under that appearance, so a
    /// dynamic color given here (`raisedNS` inside `groupFill`) does not take whichever one is
    /// current at the time.
    private static func dynamic(light: PlatformColor, dark: PlatformColor) -> PlatformColor {
        #if os(macOS)
        NSColor(name: nil) { appearance in
            let color = appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? dark : light
            var resolved = color
            appearance.performAsCurrentDrawingAppearance { resolved = color.usingColorSpace(.sRGB) ?? color }
            return resolved
        }
        #else
        UIColor { $0.userInterfaceStyle == .dark ? dark : light }
        #endif
    }

    private static func rgb(_ hex: UInt32, _ alpha: CGFloat = 1) -> PlatformColor {
        PlatformColor(red: CGFloat((hex >> 16) & 0xFF) / 255, green: CGFloat((hex >> 8) & 0xFF) / 255, blue: CGFloat(hex & 0xFF) / 255, alpha: alpha)
    }

    #if os(macOS)
    public static let backgroundNS = NSColor.windowBackgroundColor
    public static let tertiaryLabelNS = NSColor.tertiaryLabelColor
    public static let secondaryLabelNS = NSColor.secondaryLabelColor
    public static let labelNS = NSColor.labelColor
    /// Blended when drawn: the window background read at launch can be the light one.
    private static let raisedDark = NSColor(name: nil) { appearance in
        var color = NSColor.windowBackgroundColor
        appearance.performAsCurrentDrawingAppearance {
            let base = NSColor.windowBackgroundColor.usingColorSpace(.sRGB) ?? .windowBackgroundColor
            color = base.blended(withFraction: 0.08, of: .white) ?? base
        }
        return color
    }
    #else
    public static let backgroundNS = UIColor.systemBackground
    public static let tertiaryLabelNS = UIColor.tertiaryLabel
    public static let secondaryLabelNS = UIColor.secondaryLabel
    public static let labelNS = UIColor.label
    private static let raisedDark = UIColor.secondarySystemBackground
    #endif

    /// `color` taken `fraction` of the way to `other` (`NSColor.blended`).
    public static func blend(_ color: PlatformColor, _ fraction: CGFloat, _ other: PlatformColor) -> PlatformColor {
        #if os(macOS)
        return color.blended(withFraction: fraction, of: other) ?? color
        #else
        var (r1, g1, b1, a1) = (CGFloat(0), CGFloat(0), CGFloat(0), CGFloat(0))
        var (r2, g2, b2, a2) = (CGFloat(0), CGFloat(0), CGFloat(0), CGFloat(0))
        color.getRed(&r1, green: &g1, blue: &b1, alpha: &a1)
        other.getRed(&r2, green: &g2, blue: &b2, alpha: &a2)
        let mix = { (a: CGFloat, b: CGFloat) in a + (b - a) * fraction }
        return UIColor(red: mix(r1, r2), green: mix(g1, g2), blue: mix(b1, b2), alpha: mix(a1, a2))
        #endif
    }

    public static let primaryNS = dynamic(light: rgb(0x2350DC), dark: rgb(0x2F5BEA))
    public static let cipherNS = dynamic(light: rgb(0x2F6CE8), dark: rgb(0x7EB0FF))
    public static let hairlineNS = dynamic(light: rgb(0x14161F, 0.12), dark: rgb(0xF3F5FA, 0.12))
    public static let hairlineStrongNS = dynamic(light: rgb(0x14161F, 0.22), dark: rgb(0xF3F5FA, 0.22))
    public static let alertNS = dynamic(light: rgb(0xC1504D), dark: rgb(0xE8A0A0))
    public static let raisedNS = dynamic(light: .white, dark: raisedDark)

    public static let sunkenNS = dynamic(light: PlatformColor.black.withAlphaComponent(0.05), dark: PlatformColor.black.withAlphaComponent(0.2))
    public static let scrimNS = PlatformColor.black.withAlphaComponent(0.6)
    public static let onScrimNS = rgb(0xF3F5FA)
    public static let primary = Color(platform: primaryNS)
    public static let cipher = Color(platform: cipherNS)
    public static let cipherDim = Color(platform: cipherNS.withAlphaComponent(0.14))
    public static let hairline = Color(platform: hairlineNS)
    public static let hairlineStrong = Color(platform: hairlineStrongNS)
    public static let alert = Color(platform: alertNS)
    public static let raised = Color(platform: raisedNS)
    public static let void = Color(platform: backgroundNS)
    public static let inkDim = Color.secondary
    public static let inkFaint = Color(platform: tertiaryLabelNS)
    public static let scrim = Color.black.opacity(0.6)
    public static let onScrim = Color(platform: onScrimNS)
    public static let onScrimHairline = Color(platform: onScrimNS.withAlphaComponent(0.22))
    public static let sunken = Color(platform: sunkenNS)
    /// A card of grouped rows (`ItemGroup`): raised in dark mode, sunken in light.
    public static let groupFill = Color(platform: dynamic(light: sunkenNS, dark: raisedNS))

    /// `AppSpacing`.
    public enum Space {
        public static let xs: CGFloat = 4
        public static let sm: CGFloat = 8
        public static let md: CGFloat = 12
        public static let lg: CGFloat = 16
        public static let xl: CGFloat = 20
        public static let xxl: CGFloat = 24
        public static let xxxl: CGFloat = 32
    }

    /// The type roles of `AppText` (design-system.md §3), in the system font, following the
    /// reader's text size on iOS (`AppFont`).
    public enum Text {
        public static let heading = AppFont.app(size: 21, weight: .medium)
        public static let screenTitle = AppFont.app(size: 17)
        public static let body = AppFont.app(size: 15.5)
        public static let row = AppFont.app(size: 14.5)
        public static let control = AppFont.app(size: 13)
        public static let caption = AppFont.app(size: 12)
        public static let data = AppFont.app(size: 12.5).monospacedDigit()
    }

    public enum Radius {
        public static let s: CGFloat = 8
        public static let m: CGFloat = 14
        public static let l: CGFloat = 22
    }

    public static let headerHeight: CGFloat = 52
    public static let sidebarWidth: CGFloat = 220
}

/// The header's icon button: a 32 px rounded square with a hairline fill, no border (design
/// system "Mac icon button").
public struct MacIconButton: View {
    public let symbol: String
    public let label: String
    public var tint: Color? = nil
    public var disabledReason: String? = nil
    /// `.destructive` for an action that deletes: a menu on iOS draws it in red, as tint alone
    /// does not reach menu items.
    public var role: ButtonRole? = nil

    public init(symbol: String, label: String, tint: Color? = nil, disabledReason: String? = nil, role: ButtonRole? = nil, action: @escaping () -> Void = {}) {
        self.action = action
        self.symbol = symbol
        self.label = label
        self.tint = tint
        self.disabledReason = disabledReason
        self.role = role
    }

    public var action: () -> Void = {}
    @State private var hover = false

    public var body: some View {
        #if os(iOS)
        Button(role: role, action: action) { Label(label, systemImage: symbol) }
            .tint(tint)
            .disabled(disabledReason != nil)
            .accessibilityLabel(label)
        #else
        if inToolbar {
            Button(role: role, action: action) {
                Label { Text(label) } icon: { Image(systemName: symbol).foregroundStyle(tint ?? .primary) }
            }
            .disabled(disabledReason != nil)
            .help(disabledReason.map { "\(label): \($0)" } ?? label)
            .accessibilityLabel(label)
        } else {
            square
        }
        #endif
    }

    #if os(macOS)
    @Environment(\.inToolbar) private var inToolbar

    /// Outside the toolbar: the 32 pt rounded square with a hairline fill.
    private var square: some View {
        Button(role: role, action: action) {
            Image(systemName: symbol)
                .font(.app(size: 14, weight: .regular))
                .foregroundStyle(tint ?? .primary)
                .frame(width: 32, height: 32)
                .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(hover && disabledReason == nil ? Theme.hairlineStrong : Theme.hairline))
                .opacity(disabledReason == nil ? 1 : 0.4)
                .contentShape(RoundedRectangle(cornerRadius: Theme.Radius.s))
        }
        .buttonStyle(.plain)
        .disabled(disabledReason != nil)
        .onHover { hover = $0 }
        .help(disabledReason.map { "\(label): \($0)" } ?? label)
        .accessibilityLabel(label)
    }
    #endif
}

/// Nothing to show yet for a part of the app that is not built.
public struct NotBuilt: View {
    public let symbol: String
    public let title: String

    public init(symbol: String, title: String) {
        self.symbol = symbol
        self.title = title
    }

    public var body: some View {
        VStack(spacing: 10) {
            Image(systemName: symbol).font(.app(size: 30, weight: .light)).foregroundStyle(Theme.inkFaint)
            Text(title).font(.title3)
            Text("Not in the prototype yet").foregroundStyle(Theme.inkDim).font(.callout)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// A header icon button that opens a menu out of itself (`ActionMenuButton`), drawn like
/// `MacIconButton`: the menu lists `actions`, read when it opens, and reports the key chosen.
public struct ActionMenuButton: View {
    public let symbol: String
    public let label: String
    public var disabledReason: String? = nil
    public let actions: () -> [SheetAction]
    public let select: (String) -> Void
    @State private var hover = false

    public init(symbol: String, label: String, disabledReason: String? = nil, actions: @escaping () -> [SheetAction], select: @escaping (String) -> Void) {
        self.symbol = symbol
        self.label = label
        self.disabledReason = disabledReason
        self.actions = actions
        self.select = select
    }

    /// A list with an item selected is a choice: its items carry the system's checkmark.
    @ViewBuilder
    private var items: some View {
        let list = actions()
        let choice = list.contains(where: \.selected)
        ForEach(list) { action in
            if action.separatorBefore { Divider() }
            if choice {
                Toggle(isOn: Binding(get: { action.selected }, set: { _ in select(action.key) })) { Label(action.label, systemImage: action.symbol) }
            } else {
                Button(role: action.destructive ? .destructive : nil) { select(action.key) } label: { Label(action.label, systemImage: action.symbol) }
            }
        }
    }

    public var body: some View {
        #if os(iOS)
        Menu { items } label: { Label(label, systemImage: symbol) }
            .disabled(disabledReason != nil)
            .accessibilityLabel(label)
        #else
        if inToolbar {
            Menu { items } label: { Label(label, systemImage: symbol) }
                .menuIndicator(.hidden)
                .disabled(disabledReason != nil)
                .help(disabledReason.map { "\(label): \($0)" } ?? label)
                .accessibilityLabel(label)
        } else {
            square
        }
        #endif
    }

    #if os(macOS)
    @Environment(\.inToolbar) private var inToolbar

    /// Outside the toolbar: drawn like `MacIconButton`'s square.
    private var square: some View {
        Menu { items } label: {
            Image(systemName: symbol)
                .font(.app(size: 14, weight: .regular))
                .frame(width: 32, height: 32)
                .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(hover && disabledReason == nil ? Theme.hairlineStrong : Theme.hairline))
                .opacity(disabledReason == nil ? 1 : 0.4)
                .contentShape(RoundedRectangle(cornerRadius: Theme.Radius.s))
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
        .fixedSize()
        .disabled(disabledReason != nil)
        .onHover { hover = $0 }
        .help(disabledReason.map { "\(label): \($0)" } ?? label)
        .accessibilityLabel(label)
    }
    #endif
}

public enum PillKind { case primary, secondary, tertiary, destructive }

/// A small rounded button with no outline (design-system.md §7): filled blue for the main action,
/// text-only in the accent colour for the other.
public struct PillButton: View {
    public let label: String
    public var kind: PillKind = .primary
    public var enabled = true
    public var fullWidth = false
    public var action: () -> Void
    @State private var hover = false

    public init(label: String, kind: PillKind = .primary, enabled: Bool = true, fullWidth: Bool = false, action: @escaping () -> Void) {
        self.label = label
        self.kind = kind
        self.enabled = enabled
        self.fullWidth = fullWidth
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            Text(label)
                .font(.app(size: 13.5, weight: .medium))
                .foregroundStyle(foreground)
                .padding(.horizontal, 16).padding(.vertical, Theme.Space.sm).frame(maxWidth: fullWidth ? .infinity : nil).frame(minHeight: 36)
                .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(background))
                .contentShape(RoundedRectangle(cornerRadius: Theme.Radius.s))
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
        .onHover { hover = $0 }
    }

    private var foreground: Color {
        switch kind {
        case .primary: enabled ? .white : Color.primary.opacity(0.35)
        case .tertiary: enabled ? Theme.cipher : Color.primary.opacity(0.35)
        case .secondary: enabled ? Color.primary : Color.primary.opacity(0.35)
        case .destructive: enabled ? Theme.alert : Color.primary.opacity(0.35)
        }
    }

    private var background: Color {
        switch kind {
        case .primary: enabled ? (hover ? Theme.primary.opacity(0.85) : Theme.primary) : Theme.hairline
        case .tertiary: hover && enabled ? Theme.cipherDim : .clear
        case .secondary: hover && enabled ? Theme.hairlineStrong : Theme.hairline
        case .destructive: Theme.alert.opacity(hover && enabled ? 0.24 : 0.14)
        }
    }
}
