// Test-only. Restrict capture to the supplied fixture process on the main
// display. Read WindowServer timestamps only. No image data leaves the stream.
import AppKit
import ScreenCaptureKit

func fail(_ message: String) -> Never {
    fputs(message + "\n", stderr)
    exit(1)
}

final class Output: NSObject, SCStreamOutput, SCStreamDelegate {
    let queue = DispatchQueue(label: "com.jixoai.browser.frame-times")
    private var timestamps: [UInt64] = []
    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer,
                of type: SCStreamOutputType) {
        guard type == .screen, sample.isValid,
              let info = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
                  as? [[SCStreamFrameInfo: Any]],
              let frame = info.first, let status = frame[.status] as? Int else { return }
        guard status == SCFrameStatus.complete.rawValue,
              let timestamp = frame[.displayTime] as? UInt64, timestamp > (timestamps.last ?? 0)
              else { return }
        timestamps.append(timestamp)
    }
    func stream(_ stream: SCStream, didStopWithError error: Error) {
        fail("WindowServer sampling interrupted: \(error)")
    }
    func report() {
        queue.sync {
            var scale = mach_timebase_info_data_t()
            mach_timebase_info(&scale)
            let data = timestamps.map { $0 * UInt64(scale.numer) / UInt64(scale.denom) }
            let report: [String: Any] = ["timestamps_ns": data]
            let output = try! JSONSerialization.data(withJSONObject: report)
            FileHandle.standardOutput.write(output)
        }
    }
}

@main
struct Sampler {
    static func main() async throws {
        guard CommandLine.arguments.count == 2, let pid = pid_t(CommandLine.arguments[1]),
              pid > 0, CGPreflightScreenCaptureAccess(),
              let target = NSRunningApplication(processIdentifier: pid),
              ["com.jixoai.browser", "com.jixoai.motion-control"].contains(target.bundleIdentifier) else {
            fail("Test application and Screen Recording permission required")
        }
        let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
        guard let app = content.applications.first(where: { $0.processID == pid }),
              let display = content.displays.first(where: { $0.displayID == CGMainDisplayID() }) else {
            fail("Fixture process and display are unavailable")
        }
        let filter = SCContentFilter(display: display, including: [app], exceptingWindows: [])
        let config = SCStreamConfiguration()
        config.width = 480
        config.height = max(2, 480 * display.height / display.width)
        config.showsCursor = false
        config.minimumFrameInterval = .zero
        config.queueDepth = 5
        let output = Output()
        let stream = SCStream(filter: filter, configuration: config, delegate: output)
        try stream.addStreamOutput(output, type: .screen, sampleHandlerQueue: output.queue)
        try await stream.startCapture()
        FileHandle.standardOutput.write(Data("ready\n".utf8))
        _ = await Task.detached { readLine() }.value
        try await stream.stopCapture()
        output.report()
    }
}
