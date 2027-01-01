import SwiftUI

/// A card of grouped rows with its title above (`ItemGroup`): it gives each row the side margin,
/// draws the hairline between rows, and hides itself when it has none. Wrap a row that is
/// interactive in `InteractiveItem`; rows that only hold their own buttons stay unwrapped.
public struct ItemGroup<Content: View, Accessory: View>: View {
    public let title: String
    /// Shown at the right end of the title, e.g. a size.
    public var trailing: String? = nil
    /// Shown at the right end of the title, e.g. an add button.
    @ViewBuilder public var accessory: () -> Accessory
    @ViewBuilder public var content: () -> Content

    public init(_ title: String = "", trailing: String? = nil, @ViewBuilder accessory: @escaping () -> Accessory, @ViewBuilder content: @escaping () -> Content) {
        self.title = title
        self.trailing = trailing
        self.accessory = accessory
        self.content = content
    }

    public var body: some View {
        _VariadicView.Tree(ItemGroupLayout(title: title, trailing: trailing, accessory: accessory()), content: content)
    }
}

public extension ItemGroup where Accessory == EmptyView {
    init(_ title: String = "", trailing: String? = nil, @ViewBuilder content: @escaping () -> Content) {
        self.init(title, trailing: trailing, accessory: { EmptyView() }, content: content)
    }
}

/// A small icon button for an `ItemGroup`'s title row (`GroupTitleButton`).
public struct GroupTitleButton: View {
    public let symbol: String
    public let label: String
    public let action: () -> Void

    public init(symbol: String, label: String, action: @escaping () -> Void) {
        self.symbol = symbol
        self.label = label
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            Image(systemName: symbol).font(.app(size: 14, weight: .semibold)).frame(width: 24, height: 24).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .foregroundStyle(Theme.inkDim)
        .accessibilityLabel(label)
        .help(label)
    }
}

private struct ItemGroupLayout<Accessory: View>: _VariadicView_MultiViewRoot {
    let title: String
    let trailing: String?
    let accessory: Accessory

    @ViewBuilder
    func body(children: _VariadicView.Children) -> some View {
        if !children.isEmpty {
            VStack(alignment: .leading, spacing: Theme.Space.sm) {
                if !title.isEmpty {
                    HStack(spacing: Theme.Space.sm) {
                        Text(title).lineLimit(1)
                        Spacer(minLength: 0)
                        if let trailing { Text(trailing) }
                        accessory
                    }
                    .font(Theme.Text.caption).foregroundStyle(Theme.inkFaint).padding(.leading, Theme.Space.xs)
                }
                VStack(spacing: 0) {
                    ForEach(children) { child in
                        child.padding(.horizontal, Theme.Space.lg)
                        if child.id != children.last?.id { ItemDivider() }
                    }
                }
                .background(RoundedRectangle(cornerRadius: Theme.Radius.m).fill(Theme.groupFill))
                .clipShape(RoundedRectangle(cornerRadius: Theme.Radius.m))
            }
            .padding(.bottom, Theme.Space.xxl)
        }
    }
}

/// A hairline, 95% of the card's width, between two rows (`ItemDivider`).
public struct ItemDivider: View {
    public var body: some View {
        GeometryReader { g in Rectangle().fill(Theme.hairline).frame(width: g.size.width * 0.95, height: 0.5).frame(maxWidth: .infinity) }.frame(height: 0.5)
    }
}

/// A row of an `ItemGroup` that is tappable as a whole, side margins included, and highlights
/// on hover and while pressed (`InteractiveItem`).
public struct InteractiveItem<Content: View>: View {
    public var enabled = true
    public let action: () -> Void
    @ViewBuilder public var content: () -> Content
    @State private var hover = false

    public init(enabled: Bool = true, action: @escaping () -> Void, @ViewBuilder content: @escaping () -> Content) {
        self.enabled = enabled
        self.action = action
        self.content = content
    }

    public var body: some View {
        Button { if enabled { action() } } label: { content().frame(maxWidth: .infinity, alignment: .leading) }
            .buttonStyle(RowButtonStyle(hover: hover, enabled: enabled))
            .padding(.horizontal, -Theme.Space.lg)
            .onHover { hover = $0 }
            .opacity(enabled ? 1 : 0.5)
    }
}

/// The highlight of a row pressed or under the pointer, side margins included.
private struct RowButtonStyle: ButtonStyle {
    let hover: Bool
    let enabled: Bool

    func makeBody(configuration: Configuration) -> some View {
        let pressed = configuration.isPressed && enabled
        configuration.label
            .padding(.horizontal, Theme.Space.lg)
            .background {
                (pressed ? Theme.hairlineStrong : Theme.hairline)
                    .opacity(enabled && (hover || pressed) ? 1 : 0)
                    .animation(.easeOut(duration: pressed ? 0 : 0.12), value: pressed)
                    .animation(.easeOut(duration: 0.12), value: hover)
            }
            .contentShape(Rectangle())
    }
}
