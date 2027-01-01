import SwiftUI

/// Which arrangement a window uses: the sidebar beside one stack (`desktop`) or the phone's tabs
/// (`mobile`).
public enum LayoutMode: Equatable {
    case desktop, mobile

    /// The Mac is always desktop. On iOS only an iPad window that is regular both ways and wider
    /// than it is tall is desktop; a phone (the Duo too, folded or not) is always mobile, as are an
    /// iPad held upright and a narrow iPad split.
    @MainActor
    public static func of(size: CGSize, horizontal: UserInterfaceSizeClass?, vertical: UserInterfaceSizeClass?) -> LayoutMode {
        #if os(macOS)
        .desktop
        #else
        UIDevice.current.userInterfaceIdiom == .pad && horizontal == .regular && vertical == .regular && size.width > size.height ? .desktop : .mobile
        #endif
    }
}

/// Shows `content` for the window's `LayoutMode`, switching as the window turns, folds or resizes.
public struct AdaptiveLayout<Content: View>: View {
    @ViewBuilder let content: (LayoutMode) -> Content
    #if os(iOS)
    @Environment(\.horizontalSizeClass) private var horizontal
    @Environment(\.verticalSizeClass) private var vertical
    #endif

    public init(@ViewBuilder content: @escaping (LayoutMode) -> Content) {
        self.content = content
    }

    public var body: some View {
        #if os(macOS)
        content(.desktop)
        #else
        GeometryReader { geo in
            content(LayoutMode.of(size: geo.size, horizontal: horizontal, vertical: vertical))
        }
        .ignoresSafeArea(.keyboard)
        #endif
    }
}
