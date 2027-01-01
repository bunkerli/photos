import BunkerliUI
#if os(iOS)
import BunkerliKit
import SwiftUI
import UIKit

/// Opens the photo viewer over the app as iOS Photos does: the photo grows out of its grid tile to
/// its place in the viewer while the viewer's background and controls fade in over the grid's, and
/// a drag down lifts the photo off, following the finger and shrinking while the background fades
/// to show the grid, its tile left blank; let go, it lands in its tile (or, flicked back up, returns).
/// The grid behind stands still throughout.
struct ViewerCover: ViewModifier {
    @Bindable var model: PhotosModel

    func body(content: Content) -> some View {
        content
            .onChange(of: model.viewing != nil) { ViewerPresenter.shared.sync(model) }
            .onAppear { ViewerPresenter.shared.sync(model) }
    }
}

/// What the viewer's pages tell its transitions: the photo on show, how it is laid out, and its
/// pictures. The pages hide while the transition's copy of the photo is on screen.
@MainActor @Observable
final class ViewerMotion {
    var pagesHidden = false
    @ObservationIgnored var shown: PhotoInfo?
    @ObservationIgnored var chrome = true
    @ObservationIgnored var strip = false
    let pages: PageStore

    init(pages: PageStore) {
        self.pages = pages
    }
}

/// The photo while it moves between its tile and the viewer: cropped to the frame it is given, so it
/// opens out of the square tile to its whole shape and back.
private final class MovingPhoto: UIView {
    init(image: UIImage, hdr: Bool) {
        super.init(frame: .zero)
        clipsToBounds = true
        isUserInteractionEnabled = false
        let imageView = UIImageView(image: image)
        imageView.contentMode = .scaleAspectFill
        imageView.preferredImageDynamicRange = hdr ? .high : .standard
        imageView.frame = bounds
        imageView.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        addSubview(imageView)
    }

    required init?(coder: NSCoder) { fatalError() }
}

/// The picture a thumbnail shows once its quarter turns are applied.
func turned(_ image: UIImage, _ turns: Int) -> UIImage {
    guard turns & 3 != 0, let cg = image.cgImage else { return image }
    let orientation: [UIImage.Orientation] = [.up, .right, .down, .left]
    return UIImage(cgImage: cg, scale: image.scale, orientation: orientation[turns & 3])
}

private final class FullScreenPresentation: UIPresentationController {
    override var shouldRemovePresentersView: Bool { false }

    override func containerViewWillLayoutSubviews() {
        super.containerViewWillLayoutSubviews()
        presentedView?.frame = frameOfPresentedViewInContainerView
    }
}

/// The viewer's controller: the background, the viewer (SwiftUI) over it, and the moving photo on
/// top while a transition runs.
private final class ViewerHost: UIViewController, UIViewControllerTransitioningDelegate, UIViewControllerAnimatedTransitioning, UIGestureRecognizerDelegate {
    unowned let model: PhotosModel
    let key: String
    let motion: ViewerMotion
    private let backdrop = UIView()
    private let content: UIHostingController<PhoneViewer>
    private var moving: MovingPhoto?
    private var lifted = CGRect.zero
    private var grip = CGPoint.zero
    private weak var tile: TileItem?
    private var animator: UIViewPropertyAnimator?

    init(model: PhotosModel, key: String) {
        self.model = model
        self.key = key
        let motion = ViewerMotion(pages: model.pages)
        self.motion = motion
        content = UIHostingController(rootView: PhoneViewer(model: model, key: key, motion: motion))
        super.init(nibName: nil, bundle: nil)
        modalPresentationStyle = .custom
        modalPresentationCapturesStatusBarAppearance = true
        transitioningDelegate = self
    }

    @MainActor required dynamic init?(coder aDecoder: NSCoder) { fatalError() }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .clear
        backdrop.backgroundColor = Theme.backgroundNS
        backdrop.frame = view.bounds
        backdrop.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(backdrop)
        addChild(content)
        content.view.backgroundColor = .clear
        content.view.frame = view.bounds
        content.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        view.addSubview(content.view)
        content.didMove(toParent: self)
        let drag = UIPanGestureRecognizer(target: self, action: #selector(dragged(_:)))
        drag.delegate = self
        view.addGestureRecognizer(drag)
    }

    override var childForStatusBarHidden: UIViewController? { content }
    override var childForStatusBarStyle: UIViewController? { content }
    override var childForHomeIndicatorAutoHidden: UIViewController? { content }
    override var childForScreenEdgesDeferringSystemGestures: UIViewController? { content }

    override func viewDidDisappear(_ animated: Bool) {
        super.viewDidDisappear(animated)
        if isBeingDismissed || presentingViewController == nil { ViewerPresenter.shared.disappeared(self) }
    }

    // MARK: geometry

    /// Where the viewer's page fits a picture of `size` (`PhoneViewer`'s layout).
    private func fitted(_ size: CGSize, video: Bool, chrome: Bool, strip: Bool) -> CGRect {
        let safe = view.window?.safeAreaInsets ?? view.safeAreaInsets
        let inset = video ? (top: CGFloat(0), bottom: CGFloat(0))
            : PhoneViewer.insets(chrome: chrome, safeTop: safe.top, safeBottom: safe.bottom, ticker: model.viewerCount > 1, strip: strip)
        let area = CGRect(x: 0, y: inset.top, width: view.bounds.width, height: view.bounds.height - inset.top - inset.bottom)
        guard size.width > 0, size.height > 0 else { return area }
        let scale = min(area.width / size.width, area.height / size.height)
        let w = size.width * scale, h = size.height * scale
        return CGRect(x: area.midX - w / 2, y: area.midY - h / 2, width: w, height: h)
    }

    private func frame(of tile: TileItem) -> CGRect { tile.convert(tile.bounds, to: view) }

    /// The system's default spring (`UISpringTimingParameters()`, as UIKit's own transitions use),
    /// carrying on at the drag's velocity.
    private static func spring(velocity: CGPoint = .zero, from: CGRect = .zero, to: CGRect = .zero) -> UISpringTimingParameters {
        func relative(_ v: CGFloat, _ distance: CGFloat) -> CGFloat { abs(distance) < 1 ? 0 : max(-30, min(30, v / distance)) }
        let initial = CGVector(dx: relative(velocity.x, to.midX - from.midX), dy: relative(velocity.y, to.midY - from.midY))
        return UISpringTimingParameters(mass: 1, stiffness: 600, damping: 49, initialVelocity: initial)
    }

    // MARK: opening

    func transitionDuration(using transitionContext: (any UIViewControllerContextTransitioning)?) -> TimeInterval { 0.25 }

    func animationController(forPresented presented: UIViewController, presenting: UIViewController, source: UIViewController) -> (any UIViewControllerAnimatedTransitioning)? { self }

    func animationController(forDismissed dismissed: UIViewController) -> (any UIViewControllerAnimatedTransitioning)? { nil }

    func presentationController(forPresented presented: UIViewController, presenting: UIViewController?, source: UIViewController) -> UIPresentationController? {
        FullScreenPresentation(presentedViewController: presented, presenting: presenting)
    }

    /// The photo grows out of its tile to where the viewer shows it; the background and the viewer's
    /// controls fade in over the grid's in place. Without a tile or a picture, the viewer fades in.
    func animateTransition(using context: any UIViewControllerContextTransitioning) {
        view.frame = context.finalFrame(for: self)
        context.containerView.addSubview(view)
        view.layoutIfNeeded()
        backdrop.alpha = 0
        content.view.alpha = 0
        let index = model.viewerIndex(of: key) ?? model.viewerIndex
        let photo = model.viewerPhoto(index)
        let source = TileSources.opening(key)
        guard !Motion.reduced, let photo, let source, let thumb = residentThumbnail(hash: photo.thumb) else {
            UIView.animate(withDuration: 0.25, delay: 0, options: .curveEaseOut) {
                self.backdrop.alpha = 1
                self.content.view.alpha = 1
            } completion: { _ in context.completeTransition(true) }
            return
        }
        let image = turned(thumb, Int(photo.quarterTurns))
        let strip = photo.stackSize > 1 && (model.app?.stackMembers(key: photo.key).count ?? 0) > 1
        let target = fitted(image.size, video: photo.isVideo, chrome: true, strip: strip)
        let moving = MovingPhoto(image: image, hdr: false)
        moving.frame = frame(of: source)
        view.addSubview(moving)
        self.moving = moving
        tile = source
        source.tileView.alpha = 0
        motion.pagesHidden = true
        let animator = UIViewPropertyAnimator(duration: 0, timingParameters: Self.spring())
        animator.addAnimations {
            moving.frame = target
            self.backdrop.alpha = 1
            self.content.view.alpha = 1
        }
        animator.addCompletion { [weak self] _ in
            self?.settle()
            context.completeTransition(true)
        }
        animator.startAnimation()
    }

    /// The pages show the photo again and the moving copy over them fades away.
    private func settle() {
        tile?.tileView.alpha = 1
        tile = nil
        motion.pagesHidden = false
        guard let moving else { return }
        self.moving = nil
        UIView.animate(withDuration: 0.12, delay: 0.02, options: .curveEaseOut) { moving.alpha = 0 } completion: { _ in moving.removeFromSuperview() }
    }

    // MARK: closing

    /// Takes the photo on show off its page, where the page shows it, into the moving copy; the grid
    /// behind turns to its tile and blanks it, and the viewer's controls fade.
    private func lift() -> Bool {
        guard moving == nil, let shown = motion.shown else { return false }
        let state = motion.pages.state(shown.key)
        let original = shown.isVideo ? nil : state.original
        guard let image = original ?? (state.thumb ?? residentThumbnail(hash: shown.thumb)).map({ turned($0, Int(shown.quarterTurns)) }) else { return false }
        let hdr = original != nil && state.hdr && !model.deviceSettings.disableHdr
        lifted = fitted(image.size, video: shown.isVideo, chrome: motion.chrome, strip: motion.strip)
        let moving = MovingPhoto(image: image, hdr: hdr)
        moving.frame = lifted
        view.addSubview(moving)
        self.moving = moving
        motion.pagesHidden = true
        tile = TileSources.closing(model.viewing)
        tile?.tileView.alpha = 0
        UIView.animate(withDuration: 0.18, delay: 0, options: [.curveEaseOut, .beginFromCurrentState]) { self.content.view.alpha = 0 }
        return true
    }

    /// The photo lands in its tile (or, with none on screen, shrinks away) as the background fades to
    /// the grid; the viewer is gone when it settles.
    func close(velocity: CGPoint = .zero, done: @escaping () -> Void) {
        if moving == nil, Motion.reduced || !lift() {
            UIView.animate(withDuration: 0.25, delay: 0, options: .curveEaseOut) {
                self.backdrop.alpha = 0
                self.content.view.alpha = 0
            } completion: { _ in done() }
            return
        }
        guard let moving else { return }
        let from = moving.frame
        let landing = tile.map(frame(of:))
        let target = landing ?? from.insetBy(dx: from.width / 4, dy: from.height / 4)
        let animator = UIViewPropertyAnimator(duration: 0, timingParameters: Self.spring(velocity: velocity, from: from, to: target))
        animator.addAnimations {
            moving.frame = target
            if landing == nil { moving.alpha = 0 }
            self.backdrop.alpha = 0
            self.content.view.alpha = 0
        }
        animator.addCompletion { [weak self] _ in
            self?.tile?.tileView.alpha = 1
            done()
        }
        self.animator = animator
        animator.startAnimation()
    }

    /// Flicked back up: the photo returns to its page and the viewer to how it was.
    private func restore(velocity: CGPoint) {
        guard let moving else { return }
        let animator = UIViewPropertyAnimator(duration: 0, timingParameters: Self.spring(velocity: velocity, from: moving.frame, to: lifted))
        animator.addAnimations {
            moving.frame = self.lifted
            self.backdrop.alpha = 1
            self.content.view.alpha = 1
        }
        animator.addCompletion { [weak self] _ in
            self?.settle()
            ViewerPresenter.shared.dragEnded()
        }
        self.animator = animator
        animator.startAnimation()
    }

    // MARK: drag

    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        !model.viewerZoomed && model.dialog == nil && moving == nil
    }

    func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
        guard let drag = gestureRecognizer as? UIPanGestureRecognizer else { return false }
        let v = drag.velocity(in: view)
        return v.y > 0 && abs(v.y) > abs(v.x) && !model.viewerZoomed && ViewerPresenter.shared.canDrag(self)
    }

    /// The pages' scroll views (the pager, a picture's zoom) wait for the drag down to fail, so they
    /// never move under it.
    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
        other is UIPanGestureRecognizer && other.view is UIScrollView && other.view?.isDescendant(of: content.view) == true
    }

    @objc private func dragged(_ drag: UIPanGestureRecognizer) {
        let t = drag.translation(in: view)
        switch drag.state {
        case .began:
            guard ViewerPresenter.shared.dragBegan(self) else { return cancel(drag) }
            guard lift() else {
                ViewerPresenter.shared.dragEnded()
                return cancel(drag)
            }
            let at = drag.location(in: view)
            let start = CGPoint(x: at.x - t.x, y: at.y - t.y)
            grip = CGPoint(x: (start.x - lifted.minX) / max(lifted.width, 1), y: (start.y - lifted.minY) / max(lifted.height, 1))
            follow(drag)
        case .changed:
            follow(drag)
        case .ended, .cancelled, .failed:
            guard moving != nil else { return }
            let v = drag.velocity(in: view)
            if drag.state == .ended, t.y > 0, v.y > -250 {
                ViewerPresenter.shared.dragClosed(self, velocity: v)
            } else {
                restore(velocity: v)
            }
        default:
            break
        }
    }

    private func cancel(_ drag: UIPanGestureRecognizer) {
        drag.isEnabled = false
        drag.isEnabled = true
    }

    /// The photo stays under the finger at the point it was picked up by, shrinking as it goes down,
    /// while the background fades.
    private func follow(_ drag: UIPanGestureRecognizer) {
        guard let moving else { return }
        let at = drag.location(in: view)
        let progress = max(0, drag.translation(in: view).y) / max(view.bounds.height, 1)
        let scale = 1 - min(progress, 1) * 0.5
        let size = CGSize(width: lifted.width * scale, height: lifted.height * scale)
        moving.frame = CGRect(x: at.x - grip.x * size.width, y: at.y - grip.y * size.height, width: size.width, height: size.height)
        backdrop.alpha = max(0, 1 - progress * 3)
    }
}

/// Keeps the viewer on screen exactly while the model has a photo open, one transition at a time: a
/// change that comes while a transition or a drag is running is looked at again when it ends.
@MainActor
final class ViewerPresenter {
    static let shared = ViewerPresenter()
    private weak var host: ViewerHost?
    private weak var model: PhotosModel?
    private var busy = false

    func sync(_ model: PhotosModel) {
        self.model = model
        guard !busy else { return }
        let showing = host?.presentingViewController != nil && host?.isBeingDismissed == false
        if model.viewing != nil, !showing {
            present(model)
        } else if model.viewing == nil, showing {
            dismiss(model)
        }
    }

    /// Closes the viewer, the photo going back into the tile of the photo on show; the model keeps
    /// that photo until the viewer is gone, which is how the tile is found.
    func dismiss(_ model: PhotosModel) {
        self.model = model
        guard !busy, let host, host.presentingViewController != nil, !host.isBeingDismissed else { return }
        busy = true
        host.close { [weak host] in host?.dismiss(animated: false) }
    }

    fileprivate func canDrag(_ viewer: ViewerHost) -> Bool { !busy && viewer === host }

    fileprivate func dragBegan(_ viewer: ViewerHost) -> Bool {
        guard canDrag(viewer) else { return false }
        busy = true
        return true
    }

    fileprivate func dragClosed(_ viewer: ViewerHost, velocity: CGPoint) {
        viewer.close(velocity: velocity) { [weak viewer] in viewer?.dismiss(animated: false) }
    }

    fileprivate func dragEnded() {
        busy = false
        if let model { sync(model) }
    }

    fileprivate func disappeared(_ viewer: ViewerHost) {
        guard viewer === host else { return }
        host = nil
        busy = false
        model?.viewerZoomed = false
        model?.viewing = nil
        model?.showDetails = false
        if let model { sync(model) }
    }

    private func present(_ model: PhotosModel) {
        guard host?.presentingViewController == nil, let key = model.viewing, let top = Self.topViewController() else { return }
        let viewer = ViewerHost(model: model, key: key)
        host = viewer
        busy = true
        top.present(viewer, animated: true) { [weak self] in self?.settled() }
    }

    private func settled() {
        busy = false
        if let model { sync(model) }
    }

    private static func topViewController() -> UIViewController? {
        var top = UIApplication.shared.connectedScenes
            .compactMap { ($0 as? UIWindowScene)?.keyWindow }
            .first?.rootViewController
        while let presented = top?.presentedViewController, !presented.isBeingDismissed { top = presented }
        return top
    }
}
#endif
