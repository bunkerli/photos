import AVFoundation
#if os(macOS)
import AppKit
#else
import UIKit
#endif
import ImageIO
import BunkerliKit
import UniformTypeIdentifiers

/// The system's own decoders draw the thumbnails (ImageIO for pictures, so HEIC and RAW work;
/// AVFoundation for video, a frame about a second in; Core Graphics for a PDF's first page), as
/// the Flutter app's native thumbnailer does.
public final class ImageThumbnailer: HostThumbnailer, @unchecked Sendable {
    public init() {}

    public func render(source: String, output: String, video: Bool, maxSide: UInt32) -> NativeThumbnailInfo? {
        video ? renderVideo(source, output, Int(maxSide)) : renderImage(source, output, Int(maxSide))
    }

    public func renderPdf(source: String, output: String, maxSide: UInt32) -> Bool {
        guard let document = CGPDFDocument(URL(fileURLWithPath: source) as CFURL), let page = document.page(at: 1) else { return false }
        let box = page.getBoxRect(.cropBox)
        guard box.width > 0, box.height > 0 else { return false }
        let scale = CGFloat(maxSide) / max(box.width, box.height)
        let (width, height) = (max(Int(box.width * scale), 1), max(Int(box.height * scale), 1))
        guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return false }
        context.setFillColor(CGColor(red: 1, green: 1, blue: 1, alpha: 1))
        context.fill(CGRect(x: 0, y: 0, width: width, height: height))
        context.scaleBy(x: scale, y: scale)
        context.translateBy(x: -box.minX, y: -box.minY)
        context.drawPDFPage(page)
        guard let image = context.makeImage() else { return false }
        return writeJPEG(image, to: output)
    }

    private func writeJPEG(_ image: CGImage, to path: String) -> Bool {
        guard let destination = CGImageDestinationCreateWithURL(URL(fileURLWithPath: path) as CFURL, UTType.jpeg.identifier as CFString, 1, nil) else { return false }
        CGImageDestinationAddImage(destination, image, [kCGImageDestinationLossyCompressionQuality: 0.65] as CFDictionary)
        return CGImageDestinationFinalize(destination)
    }

    private func renderImage(_ source: String, _ output: String, _ maxSide: Int) -> NativeThumbnailInfo? {
        guard let src = CGImageSourceCreateWithURL(URL(fileURLWithPath: source) as CFURL, nil) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: maxSide,
            kCGImageSourceShouldCacheImmediately: true,
        ]
        guard let image = CGImageSourceCreateThumbnailAtIndex(src, 0, options as CFDictionary), writeJPEG(image, to: output) else { return nil }
        var info = NativeThumbnailInfo(captured: nil, duration: nil, latitude: nil, longitude: nil, iso6709: nil)
        let props = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any]
        if let exif = props?[kCGImagePropertyExifDictionary] as? [CFString: Any] {
            info.captured = exif[kCGImagePropertyExifDateTimeOriginal] as? String
        }
        if let gps = props?[kCGImagePropertyGPSDictionary] as? [CFString: Any],
           let lat = gps[kCGImagePropertyGPSLatitude] as? Double, let lon = gps[kCGImagePropertyGPSLongitude] as? Double {
            info.latitude = (gps[kCGImagePropertyGPSLatitudeRef] as? String) == "S" ? -lat : lat
            info.longitude = (gps[kCGImagePropertyGPSLongitudeRef] as? String) == "W" ? -lon : lon
        }
        return info
    }

    private func renderVideo(_ source: String, _ output: String, _ maxSide: Int) -> NativeThumbnailInfo? {
        let asset = AVURLAsset(url: URL(fileURLWithPath: source))
        let generator = AVAssetImageGenerator(asset: asset)
        generator.appliesPreferredTrackTransform = true
        generator.maximumSize = CGSize(width: maxSide, height: maxSide)
        let seconds = asset.duration.seconds
        let at = CMTime(seconds: seconds.isFinite && seconds > 1.5 ? 1 : max(seconds / 2, 0), preferredTimescale: 600)
        guard let image = try? generator.copyCGImage(at: at, actualTime: nil), writeJPEG(image, to: output) else { return nil }
        var info = NativeThumbnailInfo(captured: nil, duration: seconds.isFinite ? seconds : nil, latitude: nil, longitude: nil, iso6709: nil)
        if let created = asset.creationDate?.stringValue { info.captured = created }
        for item in asset.metadata where item.identifier == .quickTimeMetadataLocationISO6709 {
            info.iso6709 = item.stringValue
        }
        return info
    }
}
