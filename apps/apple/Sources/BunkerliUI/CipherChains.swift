import SwiftUI

private let glyphs = Array("0123456789abcdef⊕")
private let glyphStep: CGFloat = 5.6
private let linkLength: CGFloat = 46
private let linkWidth: CGFloat = 24
private let linkPitch: CGFloat = 0.74

private struct Mark {
    let position: CGPoint
    let angle: CGFloat
}

/// A curve measured by arc length, to place things along it at even steps.
private struct Metric {
    private var points: [CGPoint] = []
    private var lengths: [CGFloat] = [0]

    init(_ points: [CGPoint]) {
        self.points = points
        for i in 1..<points.count {
            lengths.append(lengths[i - 1] + hypot(points[i].x - points[i - 1].x, points[i].y - points[i - 1].y))
        }
    }

    var length: CGFloat { lengths.last ?? 0 }

    func tangent(at d: CGFloat) -> Mark {
        var i = 1
        while i < points.count - 1 && lengths[i] < d { i += 1 }
        let a = points[i - 1], b = points[i]
        let t = (lengths[i] - lengths[i - 1]) > 0 ? (d - lengths[i - 1]) / (lengths[i] - lengths[i - 1]) : 0
        return Mark(position: CGPoint(x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t), angle: atan2(b.y - a.y, b.x - a.x))
    }

    static func quad(_ p0: CGPoint, _ p1: CGPoint, _ p2: CGPoint) -> Metric {
        Metric((0...200).map { i in
            let t = CGFloat(i) / 200, u = 1 - t
            return CGPoint(x: u * u * p0.x + 2 * u * t * p1.x + t * t * p2.x, y: u * u * p0.y + 2 * u * t * p1.y + t * t * p2.y)
        })
    }

    static func cubic(_ p0: CGPoint, _ p1: CGPoint, _ p2: CGPoint, _ p3: CGPoint) -> Metric {
        Metric((0...200).map { i in
            let t = CGFloat(i) / 200, u = 1 - t
            let a = u * u * u, b = 3 * u * u * t, c = 3 * u * t * t, d = t * t * t
            return CGPoint(x: a * p0.x + b * p1.x + c * p2.x + d * p3.x, y: a * p0.y + b * p1.y + c * p2.y + d * p3.y)
        })
    }
}

/// The outline of a stadium (a rounded bar) centred on the origin, as marks every `glyphStep`.
private func stadiumMarks(length: CGFloat, width: CGFloat) -> [Mark] {
    let r = width / 2, a = (length - width) / 2
    var points: [CGPoint] = [CGPoint(x: -a, y: -r), CGPoint(x: a, y: -r)]
    for i in 1...48 { let phi = -CGFloat.pi / 2 + CGFloat.pi * CGFloat(i) / 48; points.append(CGPoint(x: a + r * cos(phi), y: r * sin(phi))) }
    points.append(CGPoint(x: -a, y: r))
    for i in 1...48 { let phi = CGFloat.pi / 2 + CGFloat.pi * CGFloat(i) / 48; points.append(CGPoint(x: -a + r * cos(phi), y: r * sin(phi))) }
    let metric = Metric(points)
    return stride(from: 0, to: metric.length, by: glyphStep).map { metric.tangent(at: $0) }
}

private struct Link {
    let faceOn: [Mark]
    let edgeOn: [Mark]
    let glyphSize: CGFloat
    var pitch: CGFloat { linkLength * linkPitch }

    init(scale: CGFloat) {
        var face = stadiumMarks(length: linkLength * scale, width: linkWidth * scale)
        if scale >= 0.8 { face += stadiumMarks(length: linkLength * scale - 9, width: linkWidth * scale - 9) }
        faceOn = face
        edgeOn = stadiumMarks(length: linkLength * scale, width: 7 * scale)
        glyphSize = 7 * min(max(scale, 0.75), 1.0)
    }
}

private func resolvedGlyphs(_ context: GraphicsContext, color: Color, size: CGFloat) -> [GraphicsContext.ResolvedText] {
    glyphs.map { context.resolve(Text(String($0)).font(.system(size: size, design: .monospaced)).foregroundColor(color)) }
}

private func paint(_ context: GraphicsContext, link: Link, glyphs: [GraphicsContext.ResolvedText], faceOn: Bool, at: CGPoint, angle: CGFloat, seed: Int) {
    var c = context
    c.translateBy(x: at.x, y: at.y)
    c.rotate(by: .radians(angle))
    var s = seed
    for mark in faceOn ? link.faceOn : link.edgeOn {
        s = (s &* 1103515245 &+ 12345) & 0x7fffffff
        let glyph = glyphs[(s >> 16) % glyphs.count]
        var m = c
        m.translateBy(x: mark.position.x, y: mark.position.y)
        m.rotate(by: .radians(mark.angle))
        m.draw(glyph, at: .zero, anchor: .center)
    }
}

/// Chains whose links are outlines of ciphertext glyphs, as the Flutter login screen draws them.
public struct CipherChainsBackground: View {
    public let color: Color

    public init(color: Color) {
        self.color = color
    }

    public var body: some View {
        Canvas { context, size in
            let w = size.width, h = size.height
            let chains: [(Metric, CGFloat, Double)] = [
                (.quad(CGPoint(x: -40, y: h * 0.09), CGPoint(x: w * 0.5, y: h * 0.21), CGPoint(x: w + 40, y: h * 0.05)), 1.0, 0.5),
                (.quad(CGPoint(x: -40, y: h * 0.87), CGPoint(x: w * 0.5, y: h * 1.05), CGPoint(x: w + 40, y: h * 0.91)), 1.0, 0.5),
                (.cubic(CGPoint(x: w * 0.07, y: -40), CGPoint(x: 0, y: h * 0.2), CGPoint(x: w * 0.1, y: h * 0.4), CGPoint(x: w * 0.03, y: h * 0.66)), 0.8, 0.3),
                (.cubic(CGPoint(x: w * 0.96, y: h * 0.32), CGPoint(x: w * 1.02, y: h * 0.55), CGPoint(x: w * 0.92, y: h * 0.75), CGPoint(x: w * 0.98, y: h + 40)), 0.8, 0.3),
            ]
            var seed = 11
            for (metric, scale, alpha) in chains {
                let link = Link(scale: scale)
                let resolved = resolvedGlyphs(context, color: color.opacity(alpha), size: link.glyphSize)
                var index = 0
                var d: CGFloat = 0
                while d < metric.length {
                    let t = metric.tangent(at: d)
                    paint(context, link: link, glyphs: resolved, faceOn: index % 2 == 0, at: t.position, angle: t.angle, seed: seed)
                    seed += 97
                    index += 1
                    d += link.pitch
                }
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

/// A closed ring of chain links around `content`, `diameter` across.
public struct CipherChainRing<Content: View>: View {
    public let color: Color
    public let diameter: CGFloat
    @ViewBuilder public var content: () -> Content

    public init(color: Color, diameter: CGFloat, @ViewBuilder content: @escaping () -> Content) {
        self.color = color
        self.diameter = diameter
        self.content = content
    }

    public var body: some View {
        ZStack {
            Canvas { context, size in
                let links = 12
                let radius = size.width / 2 - linkWidth * 0.4
                let pitch = 2 * CGFloat.pi * radius / CGFloat(links)
                let link = Link(scale: pitch / (linkLength * linkPitch))
                let resolved = resolvedGlyphs(context, color: color, size: link.glyphSize)
                let center = CGPoint(x: size.width / 2, y: size.height / 2)
                for i in 0..<links {
                    let theta = 2 * CGFloat.pi * CGFloat(i) / CGFloat(links)
                    paint(context, link: link, glyphs: resolved, faceOn: i % 2 == 0,
                          at: CGPoint(x: center.x + cos(theta) * radius, y: center.y + sin(theta) * radius),
                          angle: theta + .pi / 2, seed: i * 131 + 5)
                }
            }
            .frame(width: diameter, height: diameter)
            .accessibilityHidden(true)
            content()
        }
        .frame(width: diameter, height: diameter)
    }
}
