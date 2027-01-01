#if os(iOS)
import SwiftUI

/// The search field a screen offers its header: what is typed, whether it is open, and its prompt.
public struct SearchFieldBinding {
    public var query: Binding<String>
    public var active: Binding<Bool>
    public var prompt: String

    public init(query: Binding<String>, active: Binding<Bool>, prompt: String) {
        self.query = query
        self.active = active
        self.prompt = prompt
    }
}

extension EnvironmentValues {
    @Entry public var searchField: SearchFieldBinding? = nil
}

/// The header's own search button, ahead of its actions; pressing it presents the system search
/// field, which closes back to the button.
public struct HeaderSearch: ViewModifier {
    let enabled: Bool
    @Environment(\.searchField) private var field

    public init(enabled: Bool) { self.enabled = enabled }

    /// Applied the same way whether or not search is offered: branching here would rebuild the
    /// header under a new identity when a selection starts, leaving its old ⋯ beside the new one.
    public func body(content: Content) -> some View {
        let field = enabled ? field : nil
        content
            .modifier(PresentedSearch(field: field))
            .toolbar {
                if let field {
                    ToolbarItem(placement: .topBarTrailing) {
                        Button { field.active.wrappedValue = true } label: { Label("Search", systemImage: "magnifyingglass") }
                    }
                }
            }
    }
}

private struct PresentedSearch: ViewModifier {
    let field: SearchFieldBinding?

    func body(content: Content) -> some View {
        if let field, field.active.wrappedValue {
            content.searchable(text: field.query, isPresented: field.active, placement: .navigationBarDrawer(displayMode: .always), prompt: field.prompt)
        } else {
            content
        }
    }
}
#endif
