import BunkerliUI
#if os(iOS)
import SwiftUI
import UIKit

/// A picture (or a video) that pinches up to 6x and pans while zoomed, and toggles 1x / 3x on a
/// double tap (`InteractiveViewer` of the viewer's pages). A single tap, once it is clear it was not
/// the first of two, goes to `onTap`; `onZoom` hears whether it is zoomed in, so the pager and the
/// dismiss drag stand aside meanwhile.
final class ZoomScrollView: UIScrollView, UIScrollViewDelegate, UIGestureRecognizerDelegate {
    let content: UIView
    var onTap: () -> Void = {}
    /// Told when the picture is pressed and held (true) and when it is let go (false), for a live
    /// photo's clip.
    var onHold: ((Bool) -> Void)? {
        didSet { holdPress.isEnabled = onHold != nil }
    }
    private let holdPress = UILongPressGestureRecognizer()
    var onZoom: (Bool) -> Void = { _ in }
    /// Told whether the scale is anything but 1x, including mid-pinch below it.
    var onScale: (Bool) -> Void = { _ in }
    private var zoomed = false
    private var scaled = false
    private var holdEndedAt: CFTimeInterval = 0

    init(content: UIView) {
        self.content = content
        super.init(frame: .zero)
        delegate = self
        minimumZoomScale = 1
        maximumZoomScale = 6
        showsVerticalScrollIndicator = false
        showsHorizontalScrollIndicator = false
        contentInsetAdjustmentBehavior = .never
        bouncesZoom = true
        addSubview(content)
        let double = UITapGestureRecognizer(target: self, action: #selector(doubleTapped(_:)))
        double.numberOfTapsRequired = 2
        addGestureRecognizer(double)
        let single = UITapGestureRecognizer(target: self, action: #selector(tapped))
        single.require(toFail: double)
        addGestureRecognizer(single)
        holdPress.addTarget(self, action: #selector(held(_:)))
        holdPress.minimumPressDuration = 0.3
        holdPress.allowableMovement = 24
        holdPress.cancelsTouchesInView = false
        holdPress.delegate = self
        holdPress.isEnabled = false
        addGestureRecognizer(holdPress)
    }

    @objc private func held(_ gesture: UILongPressGestureRecognizer) {
        switch gesture.state {
        case .began: holdEndedAt = .infinity; onHold?(true)
        case .ended, .cancelled, .failed: holdEndedAt = CACurrentMediaTime(); onHold?(false)
        default: break
        }
    }

    func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }

    required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        if zoomScale == 1 { content.frame = bounds }
    }

    func viewForZooming(in scrollView: UIScrollView) -> UIView? { content }

    func scrollViewDidZoom(_ scrollView: UIScrollView) {
        let now = zoomScale > 1.01
        if now != zoomed {
            zoomed = now
            onZoom(now)
        }
        let off = abs(zoomScale - 1) > 0.001
        if off != scaled {
            scaled = off
            onScale(off)
        }
    }

    func resetZoom() {
        setZoomScale(1, animated: false)
    }

    @objc private func tapped() {
        if CACurrentMediaTime() - holdEndedAt < 0.3 { return }
        onTap()
    }

    @objc private func doubleTapped(_ gesture: UITapGestureRecognizer) {
        if zoomScale > 1.01 {
            setZoomScale(1, animated: true)
            return
        }
        let point = gesture.location(in: content)
        let scale: CGFloat = 3
        let size = CGSize(width: bounds.width / scale, height: bounds.height / scale)
        zoom(to: CGRect(x: point.x - size.width / 2, y: point.y - size.height / 2, width: size.width, height: size.height), animated: true)
    }
}

/// A photo in the phone's viewer: fitted to the screen, zoomable.
struct ZoomImage: UIViewRepresentable {
    let image: UIImage
    let turns: Int
    let hdr: Bool
    var onTap: () -> Void = {}
    var onZoom: (Bool) -> Void = { _ in }
    var onScale: (Bool) -> Void = { _ in }
    var onHold: ((Bool) -> Void)?

    func makeUIView(context: Context) -> ZoomScrollView {
        let imageView = UIImageView()
        imageView.contentMode = .scaleAspectFit
        return ZoomScrollView(content: imageView)
    }

    func updateUIView(_ view: ZoomScrollView, context: Context) {
        view.onTap = onTap
        view.onZoom = onZoom
        view.onScale = onScale
        view.onHold = onHold
        guard let imageView = view.content as? UIImageView else { return }
        if imageView.image !== image {
            view.resetZoom()
            imageView.image = image
        }
        imageView.preferredImageDynamicRange = hdr ? .high : .standard
    }
}
#endif
