import CoreML
import Darwin
import Foundation

@_cdecl("ditto_coreml_available")
public func available() -> Int32 {
    if #available(macOS 15.0, *) { return 1 }
    return 0
}

@_cdecl("ditto_coreml_open")
public func openCoreML(_ path: UnsafePointer<CChar>, _ neural: Int32) -> UnsafeMutableRawPointer? {
    guard #available(macOS 15.0, *) else { return nil }
    return autoreleasepool {
        let url = URL(fileURLWithPath: String(cString: path), isDirectory: true)
        guard let model = try? KirinkiGlobalTranscriber(
            bundleURL: url, computeUnits: neural == 1 ? .cpuAndNeuralEngine : .cpuAndGPU
        ) else { return nil }
        return Unmanaged.passRetained(model).toOpaque()
    }
}

@_cdecl("ditto_coreml_hear")
public func hearCoreML(_ raw: UnsafeMutableRawPointer, _ audio: UnsafePointer<Float>,
                       _ count: Int, _ language: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    guard #available(macOS 15.0, *) else { return nil }
    return autoreleasepool {
        let model = Unmanaged<KirinkiGlobalTranscriber>.fromOpaque(raw).takeUnretainedValue()
        let samples = Array(UnsafeBufferPointer(start: audio, count: count))
        guard let lang = Core12Language(rawValue: String(cString: language)),
              let result = try? model.transcribe(samples: samples, language: lang, mode: .clean)
        else { return nil }
        return result.text.withCString { strdup($0) }
    }
}

@_cdecl("ditto_coreml_close")
public func closeCoreML(_ raw: UnsafeMutableRawPointer) {
    if #available(macOS 15.0, *) {
        Unmanaged<KirinkiGlobalTranscriber>.fromOpaque(raw).release()
    }
}
