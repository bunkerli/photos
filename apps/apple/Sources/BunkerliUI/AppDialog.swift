import SwiftUI

/// A dialog on screen: its content, how Esc or a click outside closes it unanswered (nothing, for
/// one only its own button closes), and how a newer dialog closes it.
public struct PresentedDialog: Identifiable {
    public let id = UUID()
    public let content: AnyView
    public let dismiss: () -> Void
    public var close: () -> Void = {}
}

private final class Once<T> {
    var continuation: CheckedContinuation<T?, Never>?
}

public extension SessionModel {
    /// Shows `build`'s dialog centred over the window (`showAppDialog`) and answers what it
    /// finished with, or nil when it was dismissed. A new dialog dismisses the one open.
    func present<T, V: View>(dismissible: Bool = true, @ViewBuilder _ build: (@escaping (T?) -> Void) -> V) async -> T? {
        dialog?.close()
        let once = Once<T>()
        let finish: (T?) -> Void = { [weak self] value in
            guard let c = once.continuation else { return }
            once.continuation = nil
            self?.dialog = nil
            c.resume(returning: value)
        }
        let content = AnyView(build(finish))
        return await withCheckedContinuation { c in
            once.continuation = c
            dialog = PresentedDialog(content: content, dismiss: { if dismissible { finish(nil) } }, close: { finish(nil) })
        }
    }

    func dismissDialog() { dialog?.dismiss() }

    /// A yes/no question (`showConfirmDialog`); dismissing it counts as no.
    func confirm(title: String, message: String, confirmLabel: String, destructive: Bool = false, cancelLabel: String? = "Cancel") async -> Bool {
        await present { (done: @escaping (Bool?) -> Void) in
            AlertCard(title: title, message: message) {
                if let cancelLabel { AlertButton(label: cancelLabel, color: Theme.inkDim) { done(nil) } }
                AlertButton(label: confirmLabel, color: destructive ? Theme.alert : Theme.cipher) { done(true) }
            }
        } ?? false
    }

    /// One text field (`showTextPromptDialog`): the trimmed text, or nil when cancelled or empty.
    func prompt(title: String, confirmLabel: String, text: String = "") async -> String? {
        await present { done in TextPromptDialog(title: title, confirmLabel: confirmLabel, initial: text, done: done) }
    }

    /// A question with a few answers and an optional "do this for all" tick (`showChoiceDialog`):
    /// the answer's key and whether the tick was on, or nil when dismissed.
    func choose(title: String, message: String, choices: [(key: String, label: String, destructive: Bool)], applyAllLabel: String? = nil) async -> (key: String, all: Bool)? {
        await present { (done: @escaping ((key: String, all: Bool)?) -> Void) in
            ChoiceDialog(title: title, message: message, choices: choices, applyAllLabel: applyAllLabel, done: done)
        }
    }

    /// A list of actions with no button to hang a menu from (`showActionDialog`).
    func chooseAction(_ actions: [SheetAction]) async -> String? {
        await present { (done: @escaping (String?) -> Void) in
            AppDialog {
                ForEach(actions) { action in
                    if action.separatorBefore { PanelDivider() }
                    PanelRow(label: action.label, symbol: action.symbol, color: action.color, bold: action.selected) { done(action.key) }
                }
            }
        }
    }
}

private struct ChoiceDialog: View {
    let title: String
    let message: String
    let choices: [(key: String, label: String, destructive: Bool)]
    let applyAllLabel: String?
    let done: ((key: String, all: Bool)?) -> Void
    @State private var all = false

    var body: some View {
        AlertCard(title: title, message: message) {
            if let applyAllLabel {
                PanelToggle(label: applyAllLabel, symbol: all ? "checkmark.square" : "square", on: all) { all.toggle() }
                    .padding(.horizontal, -Theme.Space.lg)
            }
        } actions: {
            ForEach(Array(choices.enumerated()), id: \.offset) { _, choice in
                AlertButton(label: choice.label, color: choice.destructive ? Theme.alert : Theme.cipher) { done((choice.key, all)) }
            }
        }
    }
}

/// One choice in a menu or action dialog (`SheetAction`).
public struct SheetAction: Identifiable {
    public let key: String
    public let label: String
    public let symbol: String
    public var destructive = false
    /// The current choice in a list of choices: drawn in the accent colour.
    public var selected = false
    /// Starts a new group: a divider above it.
    public var separatorBefore = false
    /// The choices of a submenu, in a menu a right click opens (`ContextMenu`); its own key is then never chosen.
    public var children: [SheetAction] = []

    public init(key: String, label: String, symbol: String, destructive: Bool = false, selected: Bool = false, separatorBefore: Bool = false) {
        self.key = key
        self.label = label
        self.symbol = symbol
        self.destructive = destructive
        self.selected = selected
        self.separatorBefore = separatorBefore
    }

    public var id: String { key }
    public var color: Color? { destructive ? Theme.alert : selected ? Theme.cipher : nil }
}

/// Draws the open dialog over a dimmed window.
public struct DialogHost: View {
    public let model: SessionModel

    public init(model: SessionModel) {
        self.model = model
    }

    public var body: some View {
        ZStack {
            if let dialog = model.dialog {
                Color.black.opacity(0.2).ignoresSafeArea().onTapGesture { dialog.dismiss() }
                    .transition(AnyTransition.opacity.combined(with: .leavesTouches))
                dialog.content
                    .padding(Theme.Space.xxl)
                    .id(dialog.id)
                    .accessibilityElement(children: .contain)
                    .accessibilityAddTraits(.isModal)
                    .accessibilityAction(.escape) { dialog.dismiss() }
                    .transition(Motion.transition(.scale(scale: 0.92).combined(with: .opacity)).combined(with: .leavesTouches))
            }
        }
        .animation(.spring(response: 0.32, dampingFraction: 0.82), value: model.dialog?.id)
    }
}

private struct HitTesting: ViewModifier {
    let on: Bool
    func body(content: Content) -> some View { content.allowsHitTesting(on) }
}

extension AnyTransition {
    /// A view on its way out lets touches through at once, so a tap made while a closed dialog
    /// fades reaches the screen under it.
    static var leavesTouches: AnyTransition { .modifier(active: HitTesting(on: false), identity: HitTesting(on: true)) }
}

/// The card of a dialog (`AppDialog`): Liquid Glass (a material before iOS / macOS 26). Build
/// it from `DialogTitle`, `DialogPadding`, `DialogButtons`, `AppTextField` and the panel rows.
public struct AppDialog<Content: View>: View {
    public var width: CGFloat = 340
    @ViewBuilder public var content: () -> Content

    public init(width: CGFloat = 340, @ViewBuilder content: @escaping () -> Content) {
        self.width = width
        self.content = content
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 0, content: content)
            .padding(.vertical, Theme.Space.md).padding(.horizontal, Theme.Space.xs)
            .frame(maxWidth: width)
            .dialogCard()
    }
}

public extension View {
    func dialogCard() -> some View {
        modifier(GlassDialogCard())
    }
}

private struct GlassDialogCard: ViewModifier {
    private let shape = RoundedRectangle(cornerRadius: 30, style: .continuous)

    func body(content: Content) -> some View {
        if #available(iOS 26.0, macOS 26.0, *) {
            content.glassEffect(.regular, in: shape)
                .shadow(color: .black.opacity(0.18), radius: 24, y: 12)
        } else {
            content.background(.regularMaterial, in: shape)
                .overlay(shape.strokeBorder(Theme.hairline))
                .shadow(color: .black.opacity(0.2), radius: 16, y: 10)
        }
    }
}

/// The heading line of an `AppDialog`.
public struct DialogTitle: View {
    public let text: String
    public init(_ text: String) { self.text = text }

    public var body: some View {
        Text(text).font(Theme.Text.heading)
            .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.sm)
    }
}

/// The room a non-row child of an `AppDialog` keeps, the same as the panel rows.
public struct DialogPadding<Content: View>: View {
    @ViewBuilder public var content: () -> Content

    public init(@ViewBuilder content: @escaping () -> Content) {
        self.content = content
    }

    public var body: some View {
        content().padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.sm)
    }
}

/// Cancel at the left and the primary action at the right, each half the width; the action is
/// disabled while `confirm` is nil.
public struct DialogButtons: View {
    public let confirmLabel: String
    public let confirm: (() -> Void)?
    public var cancelLabel = "Cancel"
    public let cancel: () -> Void

    public init(confirmLabel: String, confirm: (() -> Void)?, cancelLabel: String = "Cancel", cancel: @escaping () -> Void) {
        self.confirmLabel = confirmLabel
        self.confirm = confirm
        self.cancelLabel = cancelLabel
        self.cancel = cancel
    }

    public var body: some View {
        DialogPadding {
            HStack(spacing: Theme.Space.sm) {
                PillButton(label: cancelLabel, kind: .secondary, fullWidth: true, action: cancel)
                PillButton(label: confirmLabel, enabled: confirm != nil, fullWidth: true) { confirm?() }
            }
        }
    }
}

/// The app's text field (`AppTextField`).
public struct AppTextField: View {
    @Binding public var text: String
    public var placeholder = ""
    public var autofocus = false
    /// Hides what is typed (a secret key).
    public var secret = false
    /// For identifiers and keys: no autocorrection and no capitalisation.
    public var plain = false

    public init(text: Binding<String>, placeholder: String = "", autofocus: Bool = false, secret: Bool = false, plain: Bool = false, submit: @escaping () -> Void = {}, blur: @escaping () -> Void = {}) {
        self.submit = submit
        self.blur = blur
        self._text = text
        self.placeholder = placeholder
        self.autofocus = autofocus
        self.secret = secret
        self.plain = plain
    }

    public var submit: () -> Void = {}
    public var blur: () -> Void = {}
    @FocusState private var focused: Bool

    @ViewBuilder
    private var field: some View {
        if secret {
            #if os(iOS)
            // A key or PIN is not a password for this app: the system must not offer to save it.
            SecureField("", text: $text, prompt: Text(placeholder)).textContentType(.oneTimeCode)
            #else
            SecureField("", text: $text, prompt: Text(placeholder))
            #endif
        } else {
            TextField("", text: $text, prompt: Text(placeholder))
        }
    }

    public var body: some View {
        field
            .textFieldStyle(.plain).font(Theme.Text.row).focused($focused)
            .modifier(PlainText(plain: plain))
            .padding(.horizontal, Theme.Space.md).padding(.vertical, 10).frame(minHeight: 40)
            .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(Theme.raised))
            .overlay(RoundedRectangle(cornerRadius: Theme.Radius.s).strokeBorder(Theme.hairline))
            .onSubmit(submit)
            .onChange(of: focused) { _, now in if !now { blur() } }
            .onAppear { if autofocus { focused = true } }
    }
}

/// A whole number in a text field with up and down arrows beside it (`NumberField`). What is
/// typed is saved on Return or when the field loses focus; each arrow saves at once. With
/// `zeroPlaceholder`, 0 shows as that placeholder and an empty field means 0.
public struct NumberField: View {
    public let value: Int64
    public let range: ClosedRange<Int64>
    public let label: String
    public var zeroPlaceholder: String? = nil
    public let set: (Int64) -> Void
    @State private var text = ""

    public init(value: Int64, range: ClosedRange<Int64>, label: String, zeroPlaceholder: String? = nil, set: @escaping (Int64) -> Void) {
        self.value = value
        self.range = range
        self.label = label
        self.zeroPlaceholder = zeroPlaceholder
        self.set = set
    }

    private func shown(_ n: Int64) -> String { n == 0 && zeroPlaceholder != nil ? "" : "\(n)" }

    private var typed: Int64? {
        let trimmed = text.trimmingCharacters(in: .whitespaces)
        if trimmed.isEmpty, zeroPlaceholder != nil { return 0 }
        return Int64(trimmed)
    }

    public var body: some View {
        HStack(spacing: Theme.Space.xs) {
            AppTextField(text: $text, placeholder: zeroPlaceholder ?? "0", submit: commit, blur: commit)
                .frame(width: zeroPlaceholder == nil ? 64 : 92)
                .accessibilityLabel(label)
            VStack(spacing: 0) {
                arrow("chevron.up", "Increase \(label.lowercased())", by: 1)
                arrow("chevron.down", "Decrease \(label.lowercased())", by: -1)
            }
        }
        .onAppear { text = shown(value) }
        .onChange(of: value) { _, now in text = shown(now) }
    }

    private func arrow(_ symbol: String, _ help: String, by step: Int64) -> some View {
        Button {
            let next = min(max((typed ?? value) + step, range.lowerBound), range.upperBound)
            text = shown(next)
            if next != value { set(next) }
        } label: {
            Image(systemName: symbol).font(.app(size: 10, weight: .semibold)).frame(width: 22, height: 18).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .foregroundStyle(Theme.inkDim)
        .accessibilityLabel(help)
        .help(help)
    }

    private func commit() {
        guard let n = typed, range.contains(n) else {
            text = shown(value)
            return
        }
        text = shown(n)
        if n != value { set(n) }
    }
}

public struct TextPromptDialog: View {
    public let title: String
    public let confirmLabel: String
    public let initial: String
    public let done: (String?) -> Void
    @State private var text = ""

    public var body: some View {
        AppDialog {
            DialogTitle(title)
            DialogPadding { AppTextField(text: $text, placeholder: "Name", autofocus: true, submit: confirm) }
            DialogButtons(confirmLabel: confirmLabel, confirm: confirm) { done(nil) }
        }
        .onAppear { text = initial }
    }

    private func confirm() {
        let value = text.trimmingCharacters(in: .whitespaces)
        done(value.isEmpty ? nil : value)
    }
}

/// A 44 pt row of a panel or action dialog: icon, label, and what trails it.
public struct PanelRow<Trailing: View>: View {
    public let label: String
    public let symbol: String
    public var color: Color? = nil
    public var bold = false
    public let action: () -> Void
    @ViewBuilder public var trailing: () -> Trailing
    @State private var hover = false

    public init(label: String, symbol: String, color: Color? = nil, bold: Bool = false, action: @escaping () -> Void, @ViewBuilder trailing: @escaping () -> Trailing) {
        self.label = label
        self.symbol = symbol
        self.color = color
        self.bold = bold
        self.action = action
        self.trailing = trailing
    }

    public var body: some View {
        Button(action: action) {
            HStack(spacing: Theme.Space.md) {
                Image(systemName: symbol).font(.app(size: 15)).frame(width: 18, scaledWith: .app(size: 15)).foregroundStyle(color ?? Theme.inkDim)
                Text(label).font(bold ? Theme.Text.row.weight(.medium) : Theme.Text.row).foregroundStyle(color ?? .primary)
                Spacer(minLength: 0)
                trailing()
            }
            .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.md).frame(minHeight: 44)
            .background(hover ? Theme.hairline : .clear)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
        .accessibilityLabel(label)
    }
}

public extension PanelRow where Trailing == EmptyView {
    init(label: String, symbol: String, color: Color? = nil, bold: Bool = false, action: @escaping () -> Void) {
        self.init(label: label, symbol: symbol, color: color, bold: bold, action: action) { EmptyView() }
    }
}

/// An on/off row that flips in place (`PanelToggle`).
public struct PanelToggle: View {
    public let label: String
    public let symbol: String
    public let on: Bool
    public let toggle: () -> Void

    public init(label: String, symbol: String, on: Bool, toggle: @escaping () -> Void) {
        self.label = label
        self.symbol = symbol
        self.on = on
        self.toggle = toggle
    }

    public var body: some View {
        PanelRow(label: label, symbol: symbol, color: on ? Theme.cipher : nil, action: toggle) {
            if on { Image(systemName: "checkmark").font(.app(size: 13, weight: .semibold)).foregroundStyle(Theme.cipher) }
        }
        .accessibilityAddTraits(on ? .isSelected : [])
    }
}

public struct PanelDivider: View {
    public init() {}

    public var body: some View {
        Rectangle().fill(Theme.hairline).frame(height: 0.5).padding(.vertical, Theme.Space.xs)
    }
}

/// One choice of `PanelSegments`: text, an icon, or both.
public struct PanelSegment: Hashable {
    public var label: String? = nil
    public var symbol: String? = nil
    public var description: String { label ?? symbol ?? "" }
}

/// A titled row of mutually exclusive choices that change in place (`PanelSegments`).
public struct PanelSegments: View {
    public let title: String
    public let options: [PanelSegment]
    public let selected: Int
    public let change: (Int) -> Void

    public var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.xs) {
            Text(title).font(Theme.Text.caption).foregroundStyle(Theme.inkFaint)
            HStack(spacing: 0) {
                ForEach(Array(options.enumerated()), id: \.offset) { i, option in
                    let on = i == selected
                    Button { change(i) } label: {
                        HStack(spacing: Theme.Space.xs) {
                            if let symbol = option.symbol { Image(systemName: symbol).font(.app(size: 13)) }
                            if let label = option.label { Text(label).font(Theme.Text.caption).lineLimit(1) }
                        }
                        .foregroundStyle(on ? Theme.cipher : Theme.inkDim)
                        .padding(.vertical, Theme.Space.xs)
                        .frame(maxWidth: .infinity, minHeight: 28)
                        .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(on ? Theme.cipherDim : .clear))
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .help(option.description)
                    .accessibilityLabel(option.description)
                    .accessibilityAddTraits(on ? .isSelected : [])
                }
            }
            .padding(2)
            .background(RoundedRectangle(cornerRadius: Theme.Radius.s + 2).fill(Theme.hairline))
            .animation(.easeOut(duration: 0.15), value: selected)
        }
        .padding(.horizontal, Theme.Space.lg).padding(.vertical, Theme.Space.sm)
    }
}

/// A flat segmented control: one soft container, the chosen segment tinted, no outlines. As wide
/// as its labels, or with `fill` as wide as its room in equal parts.
public struct FlatSegments: View {
    public let labels: [String]
    public let index: Int
    public var tips: [String]? = nil
    public var fill = false
    public let onChange: (Int) -> Void

    public init(labels: [String], index: Int, tips: [String]? = nil, fill: Bool = false, onChange: @escaping (Int) -> Void) {
        self.labels = labels
        self.index = index
        self.tips = tips
        self.fill = fill
        self.onChange = onChange
    }

    public var body: some View {
        HStack(spacing: 0) {
            ForEach(Array(labels.enumerated()), id: \.offset) { i, label in
                let selected = i == index
                Text(label).font(Theme.Text.row).lineLimit(1)
                    .foregroundStyle(selected ? Theme.cipher : Theme.inkDim)
                    .padding(.horizontal, fill ? Theme.Space.xs : Theme.Space.md).padding(.vertical, Theme.Space.xs)
                    .frame(maxWidth: fill ? .infinity : nil, minHeight: fill ? 34 : 28)
                    .background(RoundedRectangle(cornerRadius: Theme.Radius.s - 2).fill(selected ? Theme.cipherDim : .clear))
                    .contentShape(Rectangle())
                    .onTapGesture { onChange(i) }
                    .help(tips?[i] ?? label)
                    .accessibilityLabel(tips?[i] ?? label)
                    .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
            }
        }
        .padding(2)
        .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(Theme.hairline))
    }
}

/// A question with its answers as text buttons at the bottom right (`showConfirmDialog`,
/// `showChoiceDialog` and the cover chooser, which the Flutter app draws as an `AlertDialog`).
public struct AlertCard<Body: View, Actions: View>: View {
    public let title: String
    public var message: String? = nil
    public var width: CGFloat = 400
    @ViewBuilder public var content: () -> Body
    @ViewBuilder public var actions: () -> Actions

    public init(title: String, message: String? = nil, width: CGFloat = 400, @ViewBuilder content: @escaping () -> Body, @ViewBuilder actions: @escaping () -> Actions) {
        self.title = title
        self.message = message
        self.width = width
        self.content = content
        self.actions = actions
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: Theme.Space.lg) {
            Text(title).font(Theme.Text.heading)
            if let message {
                Text(message).font(Theme.Text.body).foregroundStyle(Theme.inkDim).fixedSize(horizontal: false, vertical: true)
            }
            content()
            HStack(spacing: Theme.Space.sm) {
                Spacer()
                actions()
            }
        }
        .padding(Theme.Space.xxl)
        .frame(maxWidth: width)
        .dialogCard()
    }
}

public extension AlertCard where Body == EmptyView {
    init(title: String, message: String? = nil, width: CGFloat = 400, @ViewBuilder actions: @escaping () -> Actions) {
        self.init(title: title, message: message, width: width, content: { EmptyView() }, actions: actions)
    }
}

public struct AlertButton: View {
    public let label: String
    public let color: Color
    public let action: () -> Void
    @State private var hover = false

    public init(label: String, color: Color, action: @escaping () -> Void) {
        self.label = label
        self.color = color
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            Text(label).font(Theme.Text.row.weight(.medium)).foregroundStyle(color)
                .padding(.horizontal, Theme.Space.md).padding(.vertical, Theme.Space.sm).frame(minHeight: 36)
                .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(hover ? color.opacity(0.12) : .clear))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
    }
}

/// A message at the bottom of the window, as the Flutter snack bar shows one.
public struct Toast: Identifiable, Equatable {
    public let id = UUID()
    public let text: String
    public var action: ToastAction? = nil

    public static func == (a: Toast, b: Toast) -> Bool { a.id == b.id }
}

/// The one button a toast may carry (Undo).
public struct ToastAction {
    public let label: String
    public let run: @MainActor () -> Void

    public init(label: String, run: @escaping @MainActor () -> Void) {
        self.label = label
        self.run = run
    }
}

public struct ToastHost: View {
    public let model: SessionModel

    public init(model: SessionModel) {
        self.model = model
    }

    public var body: some View {
        VStack {
            Spacer()
            if let toast = model.toast {
                HStack(spacing: 16) {
                    Text(toast.text)
                        .font(.app(size: 13)).foregroundStyle(.white)
                    if let action = toast.action {
                        // Padded out to the toast's own edges, so a press beside the word counts.
                        Button {
                            model.toast = nil
                            action.run()
                        } label: {
                            Text(action.label).padding(11).contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .padding(-11)
                        .font(.app(size: 13, weight: .semibold)).foregroundStyle(Theme.cipher)
                    }
                }
                .padding(.horizontal, 16).padding(.vertical, 11)
                .background(RoundedRectangle(cornerRadius: Theme.Radius.s).fill(Color(white: 0.16)))
                .padding(.bottom, 24)
                .transition(.opacity)
                .allowsHitTesting(toast.action != nil)
                .id(toast.id)
            }
        }
        .animation(.easeOut(duration: 0.15), value: model.toast)
    }
}

public extension View {
    /// The session's toasts over this view, inside its safe area. The phone's tabs each carry
    /// their own, so a toast clears the tab bar wherever the system puts it (bottom, or the side
    /// on an iPhone Duo held sideways) and drops down when the bar hides.
    func toasts(_ model: SessionModel) -> some View {
        overlay { ToastHost(model: model) }
    }

    /// `toasts` on iOS only, where the window-wide host would sit over the tab bar.
    @ViewBuilder
    func phoneToasts(_ model: SessionModel) -> some View {
        #if os(iOS)
        toasts(model)
        #else
        self
        #endif
    }
}

private struct PlainText: ViewModifier {
    let plain: Bool

    func body(content: Content) -> some View {
        if plain {
            #if os(iOS)
            content.autocorrectionDisabled().textInputAutocapitalization(.never)
            #else
            content.autocorrectionDisabled()
            #endif
        } else {
            content
        }
    }
}
