import BunkerliUI
import CoreImage
import Foundation
import ImageIO
import OnnxRuntimeBindings
import Vision

import BunkerliKit

/// Finds faces in a picture and describes each one as a vector, so the people feature never sends
/// a pixel anywhere (the Flutter apps' `FaceAnalyzer.swift`, answering the core's
/// `FaceAnalyzerHost` instead of the `bunkerli/faces` channel).
///
/// Detection is Apple's Vision face landmarks request. Each face is then aligned (the standard
/// five-point ArcFace alignment from Vision's eye, nose and mouth landmarks, to a 112 x 112 crop)
/// and turned into a vector by an *embedder*, an ONNX face-recognition network run with ONNX
/// Runtime:
///
/// - the model the Dart side chose with `configure`: a file downloaded to the device (the
///   InsightFace models, whose licence forbids shipping them in the app), or
/// - SFace (`face_recognition_sface_2021dec.onnx`, Apache-2.0), which is in the app bundle and is
///   used when nothing else is chosen, or
/// - Vision's image feature print, only if the bundled model cannot be loaded. It says two images
///   look alike, not whose face it is.
///
/// The embedder's name is returned with every result and stored with the vectors: vectors from
/// different embedders are never compared.
enum FaceAnalyzer {
  struct Failure: Error, CustomStringConvertible {
    let description: String
  }

  private protocol Embedder {
    var model: String { get }
    /// The aligned crop this embedder wants for [face].
    func crop(of image: CGImage, face: VNFaceObservation) -> CGImage?
    func embed(_ crop: CGImage) throws -> [Float]
  }

  private final class OnnxEmbedder: Embedder {
    private static let side = 112
    private static let environment = try? ORTEnv(loggingLevel: .warning)
    /// ArcFace's reference positions of the eyes, nose tip and mouth corners in the 112 x 112
    /// crop (origin top left), left to right as they appear in the picture.
    private static let template: [CGPoint] = [
      CGPoint(x: 38.2946, y: 51.6963), CGPoint(x: 73.5318, y: 51.5014),
      CGPoint(x: 56.0252, y: 71.7366), CGPoint(x: 41.5493, y: 92.3655),
      CGPoint(x: 70.7299, y: 92.2041),
    ]

    let model: String
    private let session: ORTSession
    private let input: String
    private let output: String
    private let mean: Float
    private let scale: Float

    init(id: String, path: String, mean: Double, scale: Double) throws {
      guard let environment = Self.environment else {
        throw Failure(description: "ONNX Runtime did not start")
      }
      let session = try ORTSession(
        env: environment, modelPath: path, sessionOptions: try ORTSessionOptions())
      guard let input = try session.inputNames().first, let output = try session.outputNames().first
      else { throw Failure(description: "the face model has no input or output") }
      self.session = session
      self.input = input
      self.output = output
      self.model = "onnx-\(id)"
      self.mean = Float(mean)
      self.scale = Float(scale)
    }

    func crop(of image: CGImage, face: VNFaceObservation) -> CGImage? {
      let width = CGFloat(image.width)
      let height = CGFloat(image.height)
      let box = face.boundingBox
      let rect = CGRect(
        x: box.minX * width, y: box.minY * height, width: box.width * width,
        height: box.height * height)

      func points(_ region: VNFaceLandmarkRegion2D?) -> [CGPoint] {
        (region?.normalizedPoints ?? []).map {
          CGPoint(x: rect.minX + $0.x * rect.width, y: rect.minY + $0.y * rect.height)
        }
      }
      func center(_ region: VNFaceLandmarkRegion2D?) -> CGPoint? {
        let p = points(region)
        guard !p.isEmpty else { return nil }
        return CGPoint(
          x: p.reduce(0) { $0 + $1.x } / CGFloat(p.count),
          y: p.reduce(0) { $0 + $1.y } / CGFloat(p.count))
      }

      guard let a = center(face.landmarks?.leftEye), let b = center(face.landmarks?.rightEye)
      else { return nil }
      let (left, right) = a.x <= b.x ? (a, b) : (b, a)
      var source = [left, right]
      var target = [Self.template[0], Self.template[1]]
      if let nose = center(face.landmarks?.nose) {
        source.append(nose)
        target.append(Self.template[2])
      }
      let lips = points(face.landmarks?.outerLips)
      if let l = lips.min(by: { $0.x < $1.x }), let r = lips.max(by: { $0.x < $1.x }) {
        source.append(contentsOf: [l, r])
        target.append(contentsOf: [Self.template[3], Self.template[4]])
      }
      // Vision and Core Image are origin bottom left; the template is origin top left.
      let side = CGFloat(Self.side)
      target = target.map { CGPoint(x: $0.x, y: side - $0.y) }
      guard let transform = similarity(from: source, to: target) else { return nil }

      let area = CGRect(x: 0, y: 0, width: side, height: side)
      let aligned = CIImage(cgImage: image).clampedToExtent().transformed(by: transform)
        .cropped(to: area)
      return FaceAnalyzer.context.createCGImage(aligned, from: area)
    }

    /// The rotation, uniform scale and shift that carry [source] closest to [target] (least
    /// squares).
    private func similarity(from source: [CGPoint], to target: [CGPoint]) -> CGAffineTransform? {
      let n = CGFloat(source.count)
      let ms = CGPoint(x: source.reduce(0) { $0 + $1.x } / n, y: source.reduce(0) { $0 + $1.y } / n)
      let mt = CGPoint(x: target.reduce(0) { $0 + $1.x } / n, y: target.reduce(0) { $0 + $1.y } / n)
      var dot: CGFloat = 0
      var cross: CGFloat = 0
      var norm: CGFloat = 0
      for (s, t) in zip(source, target) {
        let sx = s.x - ms.x
        let sy = s.y - ms.y
        let tx = t.x - mt.x
        let ty = t.y - mt.y
        dot += sx * tx + sy * ty
        cross += sx * ty - sy * tx
        norm += sx * sx + sy * sy
      }
      guard norm > 0 else { return nil }
      let c = dot / norm
      let s = cross / norm
      return CGAffineTransform(
        a: c, b: s, c: -s, d: c,
        tx: mt.x - (c * ms.x - s * ms.y), ty: mt.y - (s * ms.x + c * ms.y))
    }

    func embed(_ crop: CGImage) throws -> [Float] {
      let side = Self.side
      var pixels = [UInt8](repeating: 0, count: side * side * 4)
      guard
        let context = CGContext(
          data: &pixels, width: side, height: side, bitsPerComponent: 8, bytesPerRow: side * 4,
          space: CGColorSpaceCreateDeviceRGB(),
          bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
      else { throw Failure(description: "cannot read the face crop") }
      context.draw(crop, in: CGRect(x: 0, y: 0, width: side, height: side))

      let plane = side * side
      var tensor = [Float](repeating: 0, count: 3 * plane)
      for i in 0..<plane {
        for channel in 0..<3 {
          tensor[channel * plane + i] = (Float(pixels[i * 4 + channel]) - mean) * scale
        }
      }
      let data = tensor.withUnsafeBufferPointer { NSMutableData(bytes: $0.baseAddress, length: $0.count * 4) }
      let value = try ORTValue(
        tensorData: data, elementType: .float, shape: [1, 3, NSNumber(value: side), NSNumber(value: side)])
      let results = try session.run(
        withInputs: [input: value], outputNames: [output], runOptions: nil)
      guard let out = results[output] else { throw Failure(description: "the face model returned no vector") }
      let bytes = try out.tensorData() as Data
      return bytes.withUnsafeBytes { raw in
        (0..<(bytes.count / 4)).map { raw.loadUnaligned(fromByteOffset: $0 * 4, as: Float.self) }
      }
    }
  }

  private final class FeaturePrintEmbedder: Embedder {
    let model = "vision-featureprint-r1"

    func crop(of image: CGImage, face: VNFaceObservation) -> CGImage? {
      FaceAnalyzer.alignedCrop(of: image, face: face, side: 224)
    }

    func embed(_ crop: CGImage) throws -> [Float] {
      let request = VNGenerateImageFeaturePrintRequest()
      // Pinned: a later OS defaults to a different revision, whose vectors do not compare with
      // these, and two devices of one vault must agree.
      request.revision = VNGenerateImageFeaturePrintRequestRevision1
      request.imageCropAndScaleOption = .scaleFill
      try VNImageRequestHandler(cgImage: crop, options: [:]).perform([request])
      guard let print = request.results?.first as? VNFeaturePrintObservation,
        print.elementType == .float
      else { throw Failure(description: "no feature print") }
      var vector = [Float](repeating: 0, count: print.elementCount)
      print.data.withUnsafeBytes { raw in
        for i in 0..<vector.count {
          vector[i] = raw.loadUnaligned(fromByteOffset: i * MemoryLayout<Float>.size, as: Float.self)
        }
      }
      return vector
    }
  }

  private static var embedder: Embedder = bundled() ?? FeaturePrintEmbedder()
  private static var loaded: (id: String, path: String?)?

  private static func bundled() -> Embedder? {
    guard
      let url = Bundle.main.url(forResource: "face_recognition_sface_2021dec", withExtension: "onnx")
    else { return nil }
    return try? OnnxEmbedder(id: "sface-2021dec", path: url.path, mean: 0, scale: 1)
  }

  /// Switches to the model [id] at [path] (the bundled SFace for a nil path). Runs on [queue], so
  /// it never changes the embedder under an analysis. True when the model is in use afterwards.
  private static func configure(id: String, path: String?, mean: Double, scale: Double) -> Bool {
    if let loaded, loaded.id == id, loaded.path == path { return true }
    let next: Embedder?
    if let path {
      next = try? OnnxEmbedder(id: id, path: path, mean: mean, scale: scale)
    } else {
      next = bundled()
    }
    guard let next else { return false }
    embedder = next
    loaded = (id, path)
    return true
  }
  private static let queue = DispatchQueue(label: "app.bunkerli.faces", qos: .utility)
  fileprivate static let context = CIContext(options: [.cacheIntermediates: false])

  /// The embedder in use, read on the analysis queue.
  static func model() -> String {
    queue.sync { embedder.model }
  }

  /// [analyze] on the analysis queue, one picture at a time: Vision already uses the neural
  /// engine and GPU, and running several would only raise the peak memory and the heat.
  static func analyzeQueued(source: String, bytes: Data?, maxSide: Int) -> FaceAnalysisInfo? {
    queue.sync {
      do {
        return try analyze(source: source, bytes: bytes, maxSide: maxSide, minSide: 32)
      } catch {
        Log.info("faces: \(error)")
        return nil
      }
    }
  }

  static func analyze(source: String, bytes: Data? = nil, maxSide: Int, minSide: Int) throws -> FaceAnalysisInfo {
    try autoreleasepool {
      let opened =
        bytes.flatMap { CGImageSourceCreateWithData($0 as CFData, nil) }
        ?? (bytes == nil ? CGImageSourceCreateWithURL(URL(fileURLWithPath: source) as CFURL, nil) : nil)
      guard let file = opened
      else { throw Failure(description: "not an image the system can read") }
      let options: [CFString: Any] = [
        kCGImageSourceCreateThumbnailFromImageAlways: true,
        kCGImageSourceCreateThumbnailWithTransform: true,
        kCGImageSourceShouldCacheImmediately: true,
        kCGImageSourceThumbnailMaxPixelSize: maxSide,
      ]
      guard let image = CGImageSourceCreateThumbnailAtIndex(file, 0, options as CFDictionary)
      else { throw Failure(description: "cannot decode the image") }

      let handler = VNImageRequestHandler(cgImage: image, options: [:])
      let detect = VNDetectFaceLandmarksRequest()
      try handler.perform([detect])
      let found = detect.results ?? []

      var qualities: [VNFaceObservation] = []
      if !found.isEmpty {
        let quality = VNDetectFaceCaptureQualityRequest()
        quality.inputFaceObservations = found
        if (try? handler.perform([quality])) != nil { qualities = quality.results ?? [] }
      }

      let width = CGFloat(image.width)
      let height = CGFloat(image.height)
      var faces: [DetectedFaceInfo] = []
      for face in found {
        let box = face.boundingBox
        guard min(box.width * width, box.height * height) >= CGFloat(minSide) else { continue }
        guard let crop = embedder.crop(of: image, face: face) else { continue }
        var vector = try embedder.embed(crop)
        let length = vector.reduce(0) { $0 + $1 * $1 }.squareRoot()
        guard length > 0 else { continue }
        vector = vector.map { $0 / length }

        // Top-left origin, as fractions of the (upright) picture.
        faces.append(DetectedFaceInfo(
          x: Double(box.minX), y: Double(1 - box.maxY), w: Double(box.width), h: Double(box.height),
          quality: nearest(to: face, in: qualities)?.faceCaptureQuality.map { Double($0) },
          yaw: face.yaw?.doubleValue,
          embedding: vector))
      }
      return FaceAnalysisInfo(model: embedder.model, width: Int64(image.width), height: Int64(image.height), faces: faces)
    }
  }

  private static func nearest(to face: VNFaceObservation, in others: [VNFaceObservation])
    -> VNFaceObservation?
  {
    let a = face.boundingBox
    return others.min { lhs, rhs in
      distance(a, lhs.boundingBox) < distance(a, rhs.boundingBox)
    }
  }

  private static func distance(_ a: CGRect, _ b: CGRect) -> CGFloat {
    let dx = a.midX - b.midX
    let dy = a.midY - b.midY
    return dx * dx + dy * dy
  }

  /// The face turned upright by the line between its eyes, cropped with a margin and scaled to
  /// `side` x `side`. Edges outside the picture repeat the border.
  fileprivate static func alignedCrop(of image: CGImage, face: VNFaceObservation, side: Int)
    -> CGImage?
  {
    let width = CGFloat(image.width)
    let height = CGFloat(image.height)
    let box = face.boundingBox
    let rect = CGRect(
      x: box.minX * width, y: box.minY * height, width: box.width * width,
      height: box.height * height)

    func center(_ region: VNFaceLandmarkRegion2D?) -> CGPoint? {
      guard let points = region?.normalizedPoints, !points.isEmpty else { return nil }
      let x = points.reduce(0) { $0 + $1.x } / CGFloat(points.count)
      let y = points.reduce(0) { $0 + $1.y } / CGFloat(points.count)
      return CGPoint(x: rect.minX + x * rect.width, y: rect.minY + y * rect.height)
    }

    var angle: CGFloat = 0
    if let a = center(face.landmarks?.leftEye), let b = center(face.landmarks?.rightEye) {
      let (left, right) = a.x <= b.x ? (a, b) : (b, a)
      angle = atan2(right.y - left.y, right.x - left.x)
    }

    let span = max(rect.width, rect.height) * 1.4
    let scale = CGFloat(side) / span
    let transform = CGAffineTransform(translationX: -rect.midX, y: -rect.midY)
      .concatenating(CGAffineTransform(rotationAngle: -angle))
      .concatenating(CGAffineTransform(scaleX: scale, y: scale))
      .concatenating(CGAffineTransform(translationX: CGFloat(side) / 2, y: CGFloat(side) / 2))
    let area = CGRect(x: 0, y: 0, width: side, height: side)
    let aligned = CIImage(cgImage: image).clampedToExtent().transformed(by: transform)
      .cropped(to: area)
    return context.createCGImage(aligned, from: area)
  }
}

/// The core's face finder: Vision and the bundled face model.
final class VisionFaceAnalyzer: FaceAnalyzerHost, @unchecked Sendable {
  func model() -> String? { FaceAnalyzer.model() }

  func analyze(path: String?, bytes: Data?, maxSide: UInt32) -> FaceAnalysisInfo? {
    FaceAnalyzer.analyzeQueued(source: path ?? "", bytes: bytes, maxSide: Int(maxSide))
  }
}

/// For a build without face recognition (`BuildFlags.faceRecognition`): no embedder, so the core
/// never scans for faces.
final class NoFaceAnalyzer: FaceAnalyzerHost, @unchecked Sendable {
  func model() -> String? { nil }
  func analyze(path: String?, bytes: Data?, maxSide: UInt32) -> FaceAnalysisInfo? { nil }
}

/// Dev only (`--fake-faces`): one face in the middle of every picture, its vector the picture's
/// average colour, so the People screens can be looked at without photos of real people.
final class DevFaceAnalyzer: FaceAnalyzerHost, @unchecked Sendable {
  func model() -> String? { "dev-colour" }

  func analyze(path: String?, bytes: Data?, maxSide: UInt32) -> FaceAnalysisInfo? {
    let source = bytes.flatMap { CGImageSourceCreateWithData($0 as CFData, nil) }
      ?? path.flatMap { CGImageSourceCreateWithURL(URL(fileURLWithPath: $0) as CFURL, nil) }
    guard let source,
      let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceThumbnailMaxPixelSize: 4] as CFDictionary)
    else { return nil }
    var pixels = [UInt8](repeating: 0, count: 4)
    guard let context = CGContext(data: &pixels, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
    context.draw(image, in: CGRect(x: 0, y: 0, width: 1, height: 1))
    let vector = [Float(pixels[0]) - 128, Float(pixels[1]) - 128, Float(pixels[2]) - 128, 40]
    return FaceAnalysisInfo(model: "dev-colour", width: 100, height: 100, faces: [
      DetectedFaceInfo(x: 0.3, y: 0.25, w: 0.4, h: 0.5, quality: 0.9, yaw: nil, embedding: vector)
    ])
  }
}
