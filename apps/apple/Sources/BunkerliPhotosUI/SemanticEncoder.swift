import BunkerliUI
import Foundation
import OnnxRuntimeBindings
import BunkerliKit

/// The search model's two towers (`SemanticImageEncoder`, `SemanticTextEncoder`): TinyCLIP's
/// image and text models from the app bundle (`semantic/`), run with ONNX Runtime on the CPU, one
/// at a time. The core prepares the inputs and normalizes the outputs.
final class OnnxSemanticEncoder: SemanticEncoderHost, @unchecked Sendable {
    private static let environment = try? ORTEnv(loggingLevel: .warning)
    private let queue = DispatchQueue(label: "app.bunkerli.search", qos: .utility)
    private var image: ORTSession?
    private var text: ORTSession?

    private static func url(_ name: String, _ ext: String) -> URL? {
        Bundle.main.url(forResource: name, withExtension: ext, subdirectory: "semantic")
    }

    /// Whether this build carries the models.
    static var available: Bool { url("image", "onnx") != nil && url("text", "onnx") != nil && url("tokenizer", "json") != nil }

    private func session(_ name: String, inputs: Set<String>, output: String) throws -> ORTSession {
        guard let environment = Self.environment else { throw SearchModelError("ONNX Runtime did not start") }
        guard let path = Self.url(name, "onnx")?.path else { throw SearchModelError("the \(name) model is not in this build") }
        let options = try ORTSessionOptions()
        try options.setIntraOpNumThreads(2)
        let session = try ORTSession(env: environment, modelPath: path, sessionOptions: options)
        guard Set(try session.inputNames()) == inputs, try session.outputNames().contains(output) else {
            throw SearchModelError("Unexpected semantic \(name) model contract")
        }
        return session
    }

    func encodeImage(pixels: [Float]) -> [Float]? {
        queue.sync {
            do {
                if image == nil { image = try session("image", inputs: ["pixel_values"], output: "image_embeds") }
                let data = pixels.withUnsafeBufferPointer { NSMutableData(bytes: $0.baseAddress, length: $0.count * 4) }
                let value = try ORTValue(tensorData: data, elementType: .float, shape: [1, 3, 224, 224])
                return try run(image!, inputs: ["pixel_values": value], output: "image_embeds")
            } catch {
                Log.warn("search image model: \(error)")
                return nil
            }
        }
    }

    func encodeText(inputIds: [Int32], attentionMask: [Int32]) -> [Float]? {
        queue.sync {
            do {
                if text == nil { text = try session("text", inputs: ["input_ids", "attention_mask"], output: "text_embeds") }
                func tensor(_ values: [Int32]) throws -> ORTValue {
                    let data = values.withUnsafeBufferPointer { NSMutableData(bytes: $0.baseAddress, length: $0.count * 4) }
                    return try ORTValue(tensorData: data, elementType: .int32, shape: [1, NSNumber(value: values.count)])
                }
                return try run(text!, inputs: ["input_ids": tensor(inputIds), "attention_mask": tensor(attentionMask)], output: "text_embeds")
            } catch {
                Log.warn("search text model: \(error)")
                return nil
            }
        }
    }

    private func run(_ session: ORTSession, inputs: [String: ORTValue], output: String) throws -> [Float] {
        let results = try session.run(withInputs: inputs, outputNames: [output], runOptions: nil)
        guard let out = results[output] else { throw SearchModelError("the model returned nothing") }
        let bytes = try out.tensorData() as Data
        return bytes.withUnsafeBytes { raw in
            (0..<(bytes.count / 4)).map { raw.loadUnaligned(fromByteOffset: $0 * 4, as: Float.self) }
        }
    }

    func tokenizer() -> String? {
        Self.url("tokenizer", "json").flatMap { try? String(contentsOf: $0, encoding: .utf8) }
    }
}

private struct SearchModelError: Error, CustomStringConvertible {
    let description: String
    init(_ description: String) { self.description = description }
}
