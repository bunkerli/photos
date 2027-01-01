import BunkerliKit
import SwiftUI

/// How far the data a screen shows has caught up: `fraction` is nil while that cannot be told.
public enum CatchUp: Equatable, Sendable {
    case current
    case catchingUp(fraction: Double?)
}

extension EnvironmentValues {
    @Entry public var catchUp: CatchUp = .current
    /// Whether this screen's `Header` registers its bar: false for a screen kept under another one
    /// (the grid under the Mac's photo viewer, a tab under the phone's search results), so their
    /// actions do not mix into two ⋯ menus.
    @Entry public var headerShown = true
    /// Inside the window's toolbar: icon buttons and menus take the toolbar's own look.
    @Entry public var inToolbar = false
}

/// The sidebar row's sign that its screen is catching up: a filling ring when how far is known,
/// otherwise the spinner.
public struct CatchUpRing: View {
    public let fraction: Double?

    public init(fraction: Double?) {
        self.fraction = fraction
    }

    public var body: some View {
        Group {
            if let fraction {
                ZStack {
                    Circle().stroke(Theme.hairlineStrong, lineWidth: 2)
                    Circle().trim(from: 0, to: min(max(fraction, 0), 1))
                        .stroke(Theme.primary, style: StrokeStyle(lineWidth: 2, lineCap: .round))
                        .rotationEffect(.degrees(-90))
                        .animation(.easeOut(duration: 0.3), value: fraction)
                }
                .frame(width: 11, height: 11).frame(width: 16, height: 16)
            } else {
                ActivityRing()
            }
        }
        .help("Catching up")
        .accessibilityLabel("Catching up")
    }
}

#if os(iOS)
/// The line under the phone's header while the screen catches up: filled as far as it has got,
/// or a segment sliding across while that cannot be told. Always laid out, so nothing moves.
struct CatchUpLine: View {
    let state: CatchUp

    var body: some View {
        GeometryReader { geo in
            switch state {
            case .catchingUp(let fraction?):
                Theme.primary.frame(width: geo.size.width * min(max(fraction, 0), 1)).animation(.easeOut(duration: 0.3), value: fraction)
            case .catchingUp(nil):
                TimelineView(.animation) { context in
                    let phase = context.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.4) / 1.4
                    Theme.primary.frame(width: geo.size.width * 0.3).offset(x: geo.size.width * (1.3 * phase - 0.3))
                }
            case .current:
                Color.clear
            }
        }
        .frame(height: 2)
        .clipped()
        .opacity(state == .current ? 0 : 1)
        .animation(.easeInOut(duration: 0.25), value: state == .current)
        .allowsHitTesting(false)
        .accessibilityHidden(state == .current)
        .accessibilityLabel("Catching up")
    }
}
#endif

public struct ActivityRing: View {

    public init() {

    }

    public var body: some View { ProgressView().controlSize(.mini).scaleEffect(0.8).frame(width: 16, height: 16) }
}

/// What a header shows while something is selected (`SelectionContext`): Cancel, "N <noun>s
/// selected", Select all or none, then the header's actions are the selection's.
public struct HeaderSelection {
    public let count: Int
    public var noun = "photo"
    public let allSelected: Bool
    public let cancel: () -> Void
    public let toggleAll: () -> Void

    public init(count: Int, noun: String = "photo", allSelected: Bool, cancel: @escaping () -> Void, toggleAll: @escaping () -> Void) {
        self.count = count
        self.noun = noun
        self.allSelected = allSelected
        self.cancel = cancel
        self.toggleAll = toggleAll
    }

}

/// The one bar over every screen (`AppHeader`): back, a title (or breadcrumb, or a screen's own
/// title view), and the screen's actions on the right; with `selection`, the selection's bar instead.
/// Content scrolls under it; it stands where the title bar would be.
///
/// It is the only place a screen registers its actions, and it draws the screen's one ⋯ menu:
/// `actions` may be icons in the bar, `menu` items are only ever in the ⋯ menu, never icons. On the
/// phone `group` is menu-only too, the menu's first row.
public struct Header<Actions: View, MenuItems: View>: View {
    public var title: String = ""
    public var subtitle: String? = nil
    public var back: (() -> Void)? = nil
    public var crumbs: [String] = []
    public var onCrumb: ((Int) -> Void)? = nil
    public var titleView: AnyView? = nil
    /// iOS 26: a view in the system's large-title slot, which the bar folds into `title` on scroll.
    public var largeTitle: AnyView? = nil
    public var selection: HeaderSelection? = nil
    /// macOS: a solid bar whose title and buttons sit on it, not in floating Liquid Glass pills
    /// (the photo viewer, over a picture).
    public var plain = false
    /// Controls kept together (a grid's zoom − / +): their own capsule before the actions on the
    /// Mac, one row at the top of the ⋯ menu on the phone; not while selecting.
    public var group: AnyView? = nil
    /// False while the screen has nothing for the ⋯ menu.
    public var showsMenu = true
    @ViewBuilder public var actions: () -> Actions
    @ViewBuilder public var menu: () -> MenuItems

    public init(title: String = "", subtitle: String? = nil, back: (() -> Void)? = nil, crumbs: [String] = [], onCrumb: ((Int) -> Void)? = nil, titleView: AnyView? = nil, largeTitle: AnyView? = nil, selection: HeaderSelection? = nil, plain: Bool = false, group: AnyView? = nil, showsMenu: Bool = true, @ViewBuilder actions: @escaping () -> Actions, @ViewBuilder menu: @escaping () -> MenuItems) {
        self.title = title
        self.subtitle = subtitle
        self.back = back
        self.crumbs = crumbs
        self.onCrumb = onCrumb
        self.titleView = titleView
        self.largeTitle = largeTitle
        self.selection = selection
        self.plain = plain
        self.group = group
        self.showsMenu = showsMenu
        self.actions = actions
        self.menu = menu
    }

    private var hasMenuItems: Bool { showsMenu && MenuItems.self != EmptyView.self }

    #if os(macOS)
    private var moreMenu: some View {
        Menu {
            if hasMenuItems { menu() }
        } label: { Label("More", systemImage: "ellipsis") }
            .accessibilityLabel("More")
            .menuIndicator(.hidden)
            .help("More")
    }
    #endif

    #if os(iOS)
    /// On iOS the header is the navigation bar of the screen's stack (`AppHeader._ios`): the
    /// title leading (system inline-large), the system's back button, the actions at the right in
    /// Liquid Glass, then the ⋯ menu; while something is selected, "N selected" and only the one ⋯
    /// (Cancel, Select all and the actions), with the tab bar out of the way. iOS 26 folds any other
    /// item beside it into a second, system ⋯.
    @Environment(\.headerShown) private var shown

    /// One ⋯ item whether or not something is selected, so the bar never holds the old menu
    /// beside the new one while it changes.
    private var phoneMenu: some View {
        Menu {
            if let selection {
                Button(action: selection.cancel) { Label("Cancel", systemImage: "xmark") }
                Button { selection.toggleAll() } label: { Label(selection.allSelected ? "Select none" : "Select all", systemImage: "checkmark.circle") }
                Divider()
                actions()
            } else if let group {
                ControlGroup { group }.menuActionDismissBehavior(.disabled)
            }
            if hasMenuItems { menu() }
        } label: { Label("More", systemImage: "ellipsis") }
            .accessibilityLabel("More")
    }

    public var body: some View {
        Color.clear.frame(width: 0, height: 0)
            .navigationTitle(headerText)
            .modifier(SystemTitle(largeTitle: largeTitle, inMiddle: titleView != nil, text: headerText, subtitle: selection == nil ? subtitle : nil))
            .navigationBarBackButtonHidden(selection != nil)
            .toolbar(selection == nil ? .automatic : .hidden, for: .tabBar)
            .toolbar {
                if selection != nil {
                    if largeTitle != nil { ToolbarItem(placement: .principal) { Text(headerText).font(.headline).lineLimit(1) } }
                } else {
                    if let titleView { ToolbarItem(placement: .principal) { titleView } }
                    if shown { ToolbarItemGroup(placement: .topBarTrailing) { actions() } }
                }
                if selection != nil || (shown && (group != nil || hasMenuItems)) {
                    ToolbarItem(id: "header.more", placement: .topBarTrailing) { phoneMenu }
                }
            }
            .modifier(HeaderSearch(enabled: selection == nil))
    }

    private static func selectedLabel(_ s: HeaderSelection) -> String {
        "\(s.count) \(s.noun)\(s.count == 1 ? "" : "s") selected"
    }

    private var headerText: String { selection.map(Self.selectedLabel) ?? (crumbs.last ?? title) }

    /// The bar's title, drawn and truncated by the system. iOS 26: at the leading edge
    /// (`inlineLarge`, and the browser role keeps it there once the content scrolls under the bar
    /// and it shrinks to the inline title), with the subtitle under it, or the screen's own large-title view; a
    /// `titleView` in the middle slot keeps the plain inline title out of the way. Earlier iOS:
    /// the centred inline title, with the subtitle under it in the middle slot.
    private struct SystemTitle: ViewModifier {
        let largeTitle: AnyView?
        let inMiddle: Bool
        let text: String
        let subtitle: String?

        func body(content: Content) -> some View {
            if #available(iOS 26.0, *) {
                if let largeTitle {
                    content
                        .toolbarTitleDisplayMode(.inlineLarge)
                        .toolbarRole(.browser)
                        .toolbar { ToolbarItem(placement: .largeTitle) { largeTitle } }
                } else if inMiddle {
                    content.toolbarTitleDisplayMode(.inline)
                } else if let subtitle {
                    content.toolbarTitleDisplayMode(.inlineLarge).toolbarRole(.browser).navigationSubtitle(subtitle)
                } else {
                    content.toolbarTitleDisplayMode(.inlineLarge).toolbarRole(.browser)
                }
            } else if let subtitle, !inMiddle {
                content
                    .toolbarTitleDisplayMode(.inline)
                    .toolbar {
                        ToolbarItem(placement: .principal) {
                            VStack(spacing: 0) {
                                Text(text).font(.headline).lineLimit(1)
                                Text(subtitle).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                            }
                        }
                    }
            } else {
                content.toolbarTitleDisplayMode(.inline)
            }
        }
    }

    #else
    /// On macOS the header is the window's toolbar over the screen: the back button and the
    /// breadcrumb's ancestors at the leading edge, the system title (the last crumb) and
    /// subtitle, a `titleView` in the middle, and the actions at the trailing edge, all drawn by
    /// the system in Liquid Glass; while something is selected, Cancel, "N selected", Select all
    /// or none and the selection's actions.
    @Environment(\.headerShown) private var shown

    public var body: some View {
        if shown {
            Color.clear.frame(width: 0, height: 0)
                .navigationTitle(headerText)
                .navigationSubtitle(selection == nil ? subtitle ?? "" : "")
                .toolbar { PlainItems(plain: plain) { toolbarItems } }
                .modifier(SolidBar(solid: plain))
                .environment(\.inToolbar, true)
        } else {
            Color.clear.frame(width: 0, height: 0)
        }
    }

    private var headerText: String {
        if let selection { return "\(selection.count) \(selection.noun)\(selection.count == 1 ? "" : "s") selected" }
        return crumbs.last ?? title
    }

    @ToolbarContentBuilder
    private var toolbarItems: some ToolbarContent {
        if let selection {
            ToolbarItem(placement: .navigation) { MacIconButton(symbol: "xmark", label: "Cancel", action: selection.cancel) }
            ToolbarItemGroup(placement: .primaryAction) {
                MacIconButton(symbol: selection.allSelected ? "checkmark.circle.fill" : "checkmark.circle", label: selection.allSelected ? "Select none" : "Select all", action: selection.toggleAll)
                actions()
                if hasMenuItems { moreMenu }
            }
        } else {
            if let back { ToolbarItem(placement: .navigation) { MacIconButton(symbol: "chevron.left", label: "Back", action: back) } }
            if crumbs.count > 1 { BareItem(placement: .navigation) { ancestors } }
            if let titleView { ToolbarItem(placement: .principal) { titleView } }
            if let group {
                ToolbarItem(placement: .primaryAction) { group }
                GroupSpacer(placement: .primaryAction)
            }
            ToolbarItemGroup(placement: .primaryAction) {
                actions()
                if hasMenuItems { moreMenu }
            }
        }
    }

    /// The breadcrumb up to the folder on show, each a link to go back there; the folder itself
    /// is the title after them.
    private var ancestors: some View {
        HStack(spacing: 6) {
            ForEach(Array(crumbs.dropLast().enumerated()), id: \.offset) { i, name in
                Button { onCrumb?(i) } label: { Text(name).lineLimit(1) }
                    .buttonStyle(.plain).foregroundStyle(.secondary).help("Go to \(name)").handCursor()
                Image(systemName: "chevron.right").font(.app(size: 11, weight: .medium)).foregroundStyle(.tertiary)
            }
        }
        .padding(.horizontal, Theme.Space.sm)
    }
    #endif
}

extension Header where MenuItems == EmptyView {
    public init(title: String = "", subtitle: String? = nil, back: (() -> Void)? = nil, crumbs: [String] = [], onCrumb: ((Int) -> Void)? = nil, titleView: AnyView? = nil, largeTitle: AnyView? = nil, selection: HeaderSelection? = nil, plain: Bool = false, group: AnyView? = nil, @ViewBuilder actions: @escaping () -> Actions) {
        self.init(title: title, subtitle: subtitle, back: back, crumbs: crumbs, onCrumb: onCrumb, titleView: titleView, largeTitle: largeTitle, selection: selection, plain: plain, group: group, actions: actions, menu: { EmptyView() })
    }
}

/// The one layout of a screen (`AppScreen`): the body fills the content area and scrolls under
/// the header, whose room is left at the top of any scroll view in it; with `floating` false
/// (`HeaderSticky.none`) the header sits above the body instead (the map).
public struct Screen<Bar: View, Content: View>: View {
    public var floating = true
    @ViewBuilder public var header: () -> Bar
    @ViewBuilder public var content: () -> Content

    public init(floating: Bool = true, @ViewBuilder header: @escaping () -> Bar, @ViewBuilder content: @escaping () -> Content) {
        self.floating = floating
        self.header = header
        self.content = content
    }

    @Environment(\.catchUp) private var catchUp

    public var body: some View {
        #if os(iOS)
        ZStack(alignment: .top) {
            content().frame(maxWidth: .infinity, maxHeight: .infinity)
            header()
        }
        .overlay(alignment: .top) { CatchUpLine(state: catchUp) }
        #else
        if floating {
            ZStack(alignment: .top) {
                content().frame(maxWidth: .infinity, maxHeight: .infinity)
                header()
            }
            .underHeader()
        } else {
            ZStack(alignment: .top) {
                ZStack { content() }.frame(maxWidth: .infinity, maxHeight: .infinity).padding(.top, Theme.headerHeight)
                header()
            }
        }
        #endif
    }
}

/// A data screen while this device fetches the vault for the very first time (`FirstCatchUp`):
/// "Catching up" under the screen's header in place of an empty screen. Being behind later
/// shows the screen as it is.
public struct FirstCatchUp<Content: View>: View {
    public let session: SessionModel
    public let title: String
    @ViewBuilder public var content: () -> Content

    public init(session: SessionModel, title: String, @ViewBuilder content: @escaping () -> Content) {
        self.session = session
        self.title = title
        self.content = content
    }

    public var body: some View {
        if session.firstCatchUp {
            Screen(floating: false) { Header(title: title) { EmptyView() } } content: {
                LoadingState(title: "Catching up", detail: session.online ? "Getting your vault onto this device" : "Waiting for a connection")
            }
        } else {
            content()
        }
    }
}

/// A screen whose data is still being made, centred: a bar filled as far as it has got, or a
/// spinner while that cannot be told.
public struct LoadingState: View {
    public let title: String
    public var detail: String? = nil
    public var fraction: Double? = nil

    public init(title: String, detail: String? = nil, fraction: Double? = nil) {
        self.title = title
        self.detail = detail
        self.fraction = fraction
    }

    public var body: some View {
        VStack(spacing: 10) {
            if let fraction {
                ProgressView(value: min(max(fraction, 0), 1)).progressViewStyle(.linear).tint(Theme.primary).frame(width: 160)
                    .animation(.easeOut(duration: 0.3), value: fraction)
            } else {
                ProgressView().controlSize(.small)
            }
            Text(title).font(.title3)
            if let detail { Text(detail).foregroundStyle(Theme.inkDim).font(.callout) }
        }
        .accessibilityElement(children: .combine)
        .padding(24).frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// A line about work under way, in a capsule floating over the bottom of a screen.
public struct WorkCapsule: View {
    public let text: String

    public init(text: String) {
        self.text = text
    }

    public var body: some View {
        HStack(spacing: 8) { ProgressView().controlSize(.small); Text(text).font(.app(size: 12.5)) }
            .padding(.horizontal, 14).padding(.vertical, 9).background(.regularMaterial, in: Capsule())
            .overlay(Capsule().strokeBorder(Theme.hairlineStrong))
            .accessibilityElement(children: .combine)
    }
}

/// A screen with nothing to show (`MessageState`): a faint symbol and a line, centred.
public struct MessageState: View {
    public var symbol: String? = nil
    public let text: String

    public init(symbol: String? = nil, text: String) {
        self.symbol = symbol
        self.text = text
    }

    public var body: some View {
        VStack(spacing: 10) {
            if let symbol { Image(systemName: symbol).font(.app(size: 30, weight: .light)).foregroundStyle(Theme.inkFaint) }
            Text(text).font(.title3)
        }
        .padding(24).frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

public extension View {
    /// A grid on the phone runs under the navigation bar and the tab bar, which float over it with
    /// the system's scroll-edge effect (iOS 26); its own insets keep the first and last rows clear
    /// of them.
    @ViewBuilder
    func edgeToEdge() -> some View {
        #if os(iOS)
        ignoresSafeArea()
        #else
        self
        #endif
    }

    /// The margin of a page of grouped rows (`settingsBoxPadding`): 24 pt on every side, full width.
    func pageBox() -> some View {
        padding(24).frame(maxWidth: .infinity, alignment: .leading)
    }

    /// For a screen whose scroll views run under its `Header`: content starts below the header and
    /// the scroll bar runs from the header's bottom edge, as on every screen.
    @ViewBuilder
    func underHeader() -> some View {
        #if os(iOS)
        self
        #else
        contentMargins(.top, Theme.headerHeight, for: .scrollContent)
            .contentMargins(.top, Theme.headerHeight, for: .scrollIndicators)
        #endif
    }
}

/// The gap that keeps `Header.group` in its own Liquid Glass capsule (iOS and macOS 26).
private struct GroupSpacer: ToolbarContent {
    let placement: ToolbarItemPlacement

    var body: some ToolbarContent {
        if #available(iOS 26.0, macOS 26.0, *) {
            ToolbarSpacer(.fixed, placement: placement)
        } else {
            ToolbarItem(placement: placement) { EmptyView() }
        }
    }
}

#if os(macOS)
/// A plain header's items (`Header.plain`): without the shared glass background (macOS 26).
private struct PlainItems<Content: ToolbarContent>: ToolbarContent {
    let plain: Bool
    @ToolbarContentBuilder let content: () -> Content

    var body: some ToolbarContent {
        if #available(macOS 26.0, *), plain {
            content().sharedBackgroundVisibility(.hidden)
        } else {
            content()
        }
    }
}

/// One toolbar item without the shared glass background (macOS 26): text such as the breadcrumb,
/// not a control.
private struct BareItem<Content: View>: ToolbarContent {
    let placement: ToolbarItemPlacement
    @ViewBuilder let content: () -> Content

    var body: some ToolbarContent {
        if #available(macOS 26.0, *) {
            ToolbarItem(placement: placement, content: content).sharedBackgroundVisibility(.hidden)
        } else {
            ToolbarItem(placement: placement, content: content)
        }
    }
}

/// A plain header's bar: the toolbar's background stays drawn instead of letting the content show
/// through.
private struct SolidBar: ViewModifier {
    let solid: Bool

    func body(content: Content) -> some View {
        if #available(macOS 15.0, *), solid {
            content.toolbarBackgroundVisibility(.visible, for: .windowToolbar)
        } else {
            content
        }
    }
}
#endif

/// A back chevron clickable over its whole 32 pt square, for a dialog's own navigation (the
/// folder picker); a screen's back button is the toolbar's.
public struct BackButton: View {
    public let action: () -> Void
    @State private var hover = false

    public init(action: @escaping () -> Void) { self.action = action }

    public var body: some View {
        Button(action: action) {
            Image(systemName: "chevron.left").font(.app(size: 14, weight: .medium))
                .frame(width: 32, height: 32)
                .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(hover ? Theme.hairline : .clear))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain).onHover { hover = $0 }.help("Back").accessibilityLabel("Back")
    }
}

#if os(macOS)
extension View {
    /// The pointing hand while the pointer is over this view, as over a link.
    public func handCursor() -> some View {
        onHover { inside in if inside { NSCursor.pointingHand.push() } else { NSCursor.pop() } }
    }
}

#endif
