import Cocoa
import FlutterMacOS

class MainFlutterWindow: NSWindow {
  private var appearanceObservation: NSKeyValueObservation?
  private var frameBeforeLogin: NSRect?
  private var minimumSizeBeforeLogin: NSSize?

  override func awakeFromNib() {
    Snapshot.logToFileIfAsked()
    let windowFrame = self.frame
    let flutterViewController = FlutterViewController()
    let sidebarViewController = SidebarGlassViewController(flutterViewController)
    self.contentViewController = sidebarViewController
    self.setFrame(windowFrame, display: true)
    self.titlebarAppearsTransparent = true
    self.titleVisibility = .hidden
    self.styleMask.insert(.fullSizeContentView)
    // An empty unified toolbar makes the title bar 52 pt, the height of the Flutter header row, so
    // AppKit itself centres the traffic lights in it, as in the system's own apps. Clicks there
    // still reach the Flutter view.
    let toolbar = NSToolbar(identifier: "main")
    toolbar.showsBaselineSeparator = false
    self.toolbar = toolbar
    self.toolbarStyle = .unified

    RegisterGeneratedPlugins(registry: flutterViewController)

    let windowChannel = FlutterMethodChannel(
      name: "bunkerli/window",
      binaryMessenger: flutterViewController.engine.binaryMessenger
    )
    windowChannel.setMethodCallHandler { [weak self] call, result in
      guard let self else { return result(nil) }
      switch call.method {
      case "startDrag":
        if let event = NSApp.currentEvent { self.performDrag(with: event) }
        result(nil)
      case "sidebarWidth":
        sidebarViewController.sidebarWidth = CGFloat((call.arguments as? Double) ?? 0)
        result(nil)
      case "loginSize":
        guard let args = call.arguments as? [String: Any],
          let width = args["width"] as? Double,
          let height = args["height"] as? Double
        else { return result(nil) }
        self.sizeLoginWindow(width: width, height: height)
        result(nil)
      case "endLogin":
        if let frame = self.frameBeforeLogin, let minimum = self.minimumSizeBeforeLogin {
          self.minSize = minimum
          self.setFrame(frame, display: true)
          self.frameBeforeLogin = nil
          self.minimumSizeBeforeLogin = nil
        }
        result(nil)
      case "isDark":
        result(self.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua)
      case "backgroundColors":
        result([
          "light": Self.argb(.windowBackgroundColor, in: .aqua),
          "dark": Self.argb(.windowBackgroundColor, in: .darkAqua),
        ].compactMapValues { $0 })
      default:
        result(FlutterMethodNotImplemented)
      }
    }
    appearanceObservation = observe(\.effectiveAppearance, options: [.new]) { window, _ in
      let dark = window.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
      windowChannel.invokeMethod("appearanceChanged", arguments: dark)
    }

    super.awakeFromNib()
    Snapshot.scheduleIfAsked(self)
  }

  private func sizeLoginWindow(width: Double, height: Double) {
    guard let content = contentViewController?.view else { return }
    let size = NSSize(
      width: ceil(width + frame.width - content.bounds.width),
      height: ceil(height + frame.height - content.bounds.height)
    )
    let enteringLogin = frameBeforeLogin == nil
    if enteringLogin {
      frameBeforeLogin = frame
      minimumSizeBeforeLogin = minSize
    }
    minSize = size
    let targetSize = enteringLogin ? size : NSSize(
      width: max(frame.width, size.width), height: max(frame.height, size.height)
    )
    let targetFrame = NSRect(
      x: frame.midX - targetSize.width / 2,
      y: frame.midY - targetSize.height / 2,
      width: targetSize.width, height: targetSize.height
    )
    setFrame(targetFrame, display: true)
  }

  private static func argb(_ color: NSColor, in appearance: NSAppearance.Name) -> Int? {
    var value: Int?
    NSAppearance(named: appearance)?.performAsCurrentDrawingAppearance {
      guard let c = color.usingColorSpace(.sRGB) else { return }
      value = [c.alphaComponent, c.redComponent, c.greenComponent, c.blueComponent]
        .reduce(0) { $0 << 8 | Int(($1 * 255).rounded()) }
    }
    return value
  }
}

/// The system's own sidebar under the Flutter view: a real `NSSplitViewController` with a sidebar
/// item and nothing in it, so AppKit draws exactly what its own apps have (on macOS 27, glass over
/// the sidebar's full height showing the desktop picture, and its divider). It is only drawn: the
/// Flutter view on top is clear there, paints the sidebar's contents and everything right of it,
/// and resizes the sidebar itself (`MacSidebar` sets [sidebarWidth]; 0 collapses it).
final class SidebarGlassViewController: NSViewController {
  let flutterViewController: FlutterViewController
  private let split = NSSplitViewController()
  private let sidebarItem: NSSplitViewItem

  var sidebarWidth: CGFloat = 0 {
    didSet { layoutSidebar() }
  }

  init(_ flutterViewController: FlutterViewController) {
    self.flutterViewController = flutterViewController
    sidebarItem = NSSplitViewItem(sidebarWithViewController: NSViewController.empty())
    sidebarItem.canCollapse = true
    sidebarItem.canCollapseFromWindowResize = false
    sidebarItem.minimumThickness = 0
    sidebarItem.isCollapsed = true
    split.addSplitViewItem(sidebarItem)
    split.addSplitViewItem(NSSplitViewItem(viewController: NSViewController.empty()))
    super.init(nibName: nil, bundle: nil)
  }

  required init?(coder: NSCoder) { fatalError() }

  override func loadView() {
    view = NSView()
  }

  override func viewDidLoad() {
    super.viewDidLoad()
    addChild(split)
    addChild(flutterViewController)
    let forwarder = FlutterEventForwardingView(flutterViewController)
    for subview in [split.view, forwarder, flutterViewController.view] {
      subview.frame = view.bounds
      subview.autoresizingMask = [.width, .height]
      view.addSubview(subview)
    }
    flutterViewController.backgroundColor = .clear
    layoutSidebar()
  }

  private func layoutSidebar() {
    guard isViewLoaded else { return }
    sidebarItem.isCollapsed = sidebarWidth <= 0
    if sidebarWidth > 0 { split.splitView.setPosition(sidebarWidth, ofDividerAt: 0) }
  }
}

/// Lies between the Flutter view and the split view under it and hands Flutter's view controller
/// every mouse, scroll and trackpad event. Since macOS 27 an event a view doesn't handle goes on to
/// the view behind it rather than up the responder chain, so without this Flutter's views pass
/// clicks straight through to the split view and its view controller, which turns them into
/// Flutter events, never gets them.
private final class FlutterEventForwardingView: NSView {
  private weak var target: FlutterViewController?

  init(_ target: FlutterViewController) {
    self.target = target
    super.init(frame: .zero)
  }

  required init?(coder: NSCoder) { fatalError() }

  override func mouseDown(with event: NSEvent) { target?.mouseDown(with: event) }
  override func mouseUp(with event: NSEvent) { target?.mouseUp(with: event) }
  override func mouseDragged(with event: NSEvent) { target?.mouseDragged(with: event) }
  override func rightMouseDown(with event: NSEvent) { target?.rightMouseDown(with: event) }
  override func rightMouseUp(with event: NSEvent) { target?.rightMouseUp(with: event) }
  override func rightMouseDragged(with event: NSEvent) { target?.rightMouseDragged(with: event) }
  override func otherMouseDown(with event: NSEvent) { target?.otherMouseDown(with: event) }
  override func otherMouseUp(with event: NSEvent) { target?.otherMouseUp(with: event) }
  override func otherMouseDragged(with event: NSEvent) { target?.otherMouseDragged(with: event) }
  override func scrollWheel(with event: NSEvent) { target?.scrollWheel(with: event) }
  override func magnify(with event: NSEvent) { target?.magnify(with: event) }
  override func rotate(with event: NSEvent) { target?.rotate(with: event) }
  override func swipe(with event: NSEvent) { target?.swipe(with: event) }
  override func touchesBegan(with event: NSEvent) { target?.touchesBegan(with: event) }
}

private extension NSViewController {
  static func empty() -> NSViewController {
    let controller = NSViewController()
    controller.view = NSView()
    return controller
  }
}

/// The screenshot tests' capture, as apps/apple's `Snapshot.swift`: with `--snapshot-on-signal <dir>`
/// in `BUNKERLI_DEV` the app stays in the background and writes the window to <dir>/<n>.png (n = 1, 2, …)
/// each time the process gets SIGUSR1; `--snapshot-size <w>x<h>` first sets the window's content to
/// that size and writes it at 1x without the frame's shadow, in the light appearance
/// (`tests/ui/screenshots/platforms/flutter_macos.mjs`).
enum Snapshot {
  private static var signalSource: DispatchSourceSignal?
  private static var activation: NSObjectProtocol?

  /// `--log-file <path>`: the app's and the core's log (stdout and stderr) go to that file, as the
  /// screenshot harness asks of each launch.
  static func logToFileIfAsked() {
    let a = (ProcessInfo.processInfo.environment["BUNKERLI_DEV"] ?? "").split(separator: " ").map(String.init)
    guard let i = a.firstIndex(of: "--log-file"), a.count > i + 1 else { return }
    let path = a[i + 1]
    try? FileManager.default.createDirectory(atPath: (path as NSString).deletingLastPathComponent, withIntermediateDirectories: true)
    freopen(path, "a", stderr)
    freopen(path, "a", stdout)
  }

  static func scheduleIfAsked(_ window: NSWindow) {
    let a = (ProcessInfo.processInfo.environment["BUNKERLI_DEV"] ?? "").split(separator: " ").map(String.init)
    guard let i = a.firstIndex(of: "--snapshot-on-signal"), a.count > i + 1 else { return }
    let dir = a[i + 1]
    let size: NSSize? = a.firstIndex(of: "--snapshot-size").flatMap { j in
      let wh = a.count > j + 1 ? a[j + 1].split(separator: "x").compactMap { Double($0) } : []
      return wh.count == 2 ? NSSize(width: wh[0], height: wh[1]) : nil
    }
    stayInBackground()
    NSApp.appearance = NSAppearance(named: .aqua)
    if let size { DispatchQueue.main.asyncAfter(deadline: .now() + 1) { place(window, size) } }
    signal(SIGUSR1, SIG_IGN)
    var taken = 0
    let source = DispatchSource.makeSignalSource(signal: SIGUSR1, queue: .main)
    source.setEventHandler {
      if let size { place(window, size) }
      taken += 1
      let path = URL(fileURLWithPath: dir).appendingPathComponent("\(taken).png")
      DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
        let id = CGWindowID(window.windowNumber)
        guard let cg = CGWindowListCreateImage(.null, .optionIncludingWindow, id, size == nil ? [.bestResolution] : [.nominalResolution, .boundsIgnoreFraming]),
              let png = NSBitmapImageRep(cgImage: cg).representation(using: .png, properties: [:]) else { return }
        let partial = path.appendingPathExtension("partial")
        try? png.write(to: partial)
        try? FileManager.default.moveItem(at: partial, to: path)
      }
    }
    source.resume()
    signalSource = source
  }

  /// The run never takes the focus, the Dock or the menu bar, and gives the focus straight back if
  /// anything activates the app.
  private static func stayInBackground() {
    NSApplication.shared.setActivationPolicy(.accessory)
    activation = NotificationCenter.default.addObserver(forName: NSApplication.didBecomeActiveNotification, object: nil, queue: .main) { _ in
      NSApp.deactivate()
    }
  }

  private static func place(_ window: NSWindow, _ size: NSSize) {
    window.setContentSize(size)
    window.setFrameTopLeftPoint(NSPoint(x: 40, y: (window.screen?.visibleFrame.maxY ?? 1000) - 40))
  }
}
