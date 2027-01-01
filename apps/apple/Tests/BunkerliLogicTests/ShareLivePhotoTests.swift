#if os(iOS)
import AVFoundation
import ImageIO
import LinkPresentation
import Testing
import UIKit
import UniformTypeIdentifiers
@testable import BunkerliPhotosUI

/// What the share sheet's header says about a photo. Runs on an iOS simulator only:
/// `xcodebuild test -scheme Bunkerli-Package -only-testing:BunkerliLogicTests/ShareLivePhotoTests`.
@MainActor
@Suite struct ShareLivePhotoTests {
    @Test func aLivePhotoIsCalledOneInTheHeader() async throws {
        let folder = try temporaryFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        let id = UUID().uuidString
        let still = try writeStill(in: folder, id: id)
        let clip = try await writeClip(in: folder, id: id)
        let bundle = try #require(await LivePhotoBundle.make(still: still, clip: clip))

        let header = ShareSheet.linkMetadata(SharedPhoto(path: still.path, liveBundle: bundle), nil)

        #expect(header.title == "IMG_0001.jpg")
        #expect(header.originalURL?.lastPathComponent == "Live Photo")
    }

    @Test func aPhotoWithoutAPairedClipIsNot() async throws {
        let folder = try temporaryFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        let still = try writeStill(in: folder, id: UUID().uuidString)
        let clip = try await writeClip(in: folder, id: UUID().uuidString)
        let bundle = await LivePhotoBundle.make(still: still, clip: clip)
        #expect(bundle == nil)

        let header = ShareSheet.linkMetadata(SharedPhoto(path: still.path, liveBundle: bundle), nil)

        #expect(header.originalURL == still)
    }

    private func temporaryFolder() throws -> URL {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder
    }

    private func writeStill(in folder: URL, id: String) throws -> URL {
        let url = folder.appendingPathComponent("IMG_0001.jpg")
        let image = UIGraphicsImageRenderer(size: CGSize(width: 320, height: 240)).image { context in
            UIColor.systemTeal.setFill()
            context.fill(CGRect(x: 0, y: 0, width: 320, height: 240))
        }
        let destination = try #require(CGImageDestinationCreateWithURL(url as CFURL, UTType.jpeg.identifier as CFString, 1, nil))
        let contentIdentifier = [kCGImagePropertyMakerAppleDictionary: ["17": id]] as CFDictionary
        CGImageDestinationAddImage(destination, try #require(image.cgImage), contentIdentifier)
        #expect(CGImageDestinationFinalize(destination))
        return url
    }

    private func writeClip(in folder: URL, id: String) async throws -> URL {
        let url = folder.appendingPathComponent("clip.mov")
        let writer = try AVAssetWriter(outputURL: url, fileType: .mov)
        let contentIdentifier = AVMutableMetadataItem()
        contentIdentifier.identifier = .quickTimeMetadataContentIdentifier
        contentIdentifier.value = id as NSString
        contentIdentifier.dataType = kCMMetadataBaseDataType_UTF8 as String
        writer.metadata = [contentIdentifier]

        let video = AVAssetWriterInput(mediaType: .video, outputSettings: [
            AVVideoCodecKey: AVVideoCodecType.h264, AVVideoWidthKey: 320, AVVideoHeightKey: 240,
        ])
        let frames = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: video, sourcePixelBufferAttributes: [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
            kCVPixelBufferWidthKey as String: 320, kCVPixelBufferHeightKey as String: 240,
        ])
        writer.add(video)

        let stillTime = "mdta/com.apple.quicktime.still-image-time"
        let int8 = "com.apple.metadata.datatype.int8"
        var format: CMFormatDescription?
        CMMetadataFormatDescriptionCreateWithMetadataSpecifications(
            allocator: nil, metadataType: kCMMetadataFormatType_Boxed,
            metadataSpecifications: [[
                kCMMetadataFormatDescriptionMetadataSpecificationKey_Identifier as String: stillTime,
                kCMMetadataFormatDescriptionMetadataSpecificationKey_DataType as String: int8,
            ]] as CFArray,
            formatDescriptionOut: &format)
        let timed = AVAssetWriterInput(mediaType: .metadata, outputSettings: nil, sourceFormatHint: format)
        let groups = AVAssetWriterInputMetadataAdaptor(assetWriterInput: timed)
        writer.add(timed)

        #expect(writer.startWriting())
        writer.startSession(atSourceTime: .zero)
        let marker = AVMutableMetadataItem()
        marker.identifier = AVMetadataIdentifier(stillTime)
        marker.value = 0 as NSNumber
        marker.dataType = int8
        groups.append(AVTimedMetadataGroup(items: [marker], timeRange: CMTimeRange(start: .zero, duration: CMTime(value: 1, timescale: 30))))
        timed.markAsFinished()
        for index in 0..<30 {
            while !video.isReadyForMoreMediaData { try await Task.sleep(for: .milliseconds(5)) }
            var buffer: CVPixelBuffer?
            CVPixelBufferPoolCreatePixelBuffer(nil, try #require(frames.pixelBufferPool), &buffer)
            frames.append(try #require(buffer), withPresentationTime: CMTime(value: CMTimeValue(index), timescale: 30))
        }
        video.markAsFinished()
        await writer.finishWriting()
        #expect(writer.status == .completed)
        return url
    }
}
#endif
