import AppKit
import AVFoundation
import CoreGraphics
import CoreImage
import CoreMedia
import CoreVideo
import Foundation
import ScreenCaptureKit
import Vision

// MARK: - Wire Protocol (NDJSON on stdout)

struct TargetWindow: Codable {
    let id: UInt32
    let app_name: String
    let bundle_id: String
    let title: String
    let width: Int
    let height: Int
    let is_discord: Bool
}

struct ActiveSpeaker: Codable, Equatable {
    let name: String
    let confidence: Float
    let x: Float
    let y: Float
    let layout: String // "sidebar" | "tile"
}

struct AudioEvent: Codable {
    let type: String
    let ts_ms: Int64
    let sample_rate: Int
    let rms: Float
    let pcm16_b64: String
}

struct SpeakersEvent: Codable {
    let type: String
    let ts_ms: Int64
    let active: [ActiveSpeaker]
}

struct StatusEvent: Codable {
    let type: String
    let state: String
    let message: String
    let target_title: String?
}

struct ErrorEvent: Codable {
    let type: String
    let message: String
}

private let stdoutLock = NSLock()
private let jsonEncoder = JSONEncoder()

func emitJSON<T: Encodable>(_ value: T) {
    stdoutLock.lock()
    defer { stdoutLock.unlock() }
    if let data = try? jsonEncoder.encode(value),
       var line = String(data: data, encoding: .utf8)
    {
        line.append("\n")
        if let bytes = line.data(using: .utf8) {
            FileHandle.standardOutput.write(bytes)
        }
    }
}

func nowMs() -> Int64 {
    Int64(Date().timeIntervalSince1970 * 1000.0)
}

/// Strict check for actual Discord desktop clients (ignores editors/browsers whose title just mentions "Discord").
func isNativeDiscordClient(bundleId: String, appName: String) -> Bool {
    let b = bundleId.lowercased()
    let a = appName.lowercased()
    return b.contains("hnc.discord")
        || b.contains("discord")
        || b.contains("firebird")
        || b.contains("vesktop")
        || b.contains("webcord")
        || a == "discord"
        || a == "discord canary"
        || a == "discord ptb"
        || a.contains("firebird")
        || a == "vesktop"
        || a == "webcord"
}

/// Broader check for browser tabs running Discord Web.
func isDiscordBrowserTab(bundleId: String, title: String) -> Bool {
    let b = bundleId.lowercased()
    let t = title.lowercased()
    let isBrowser = b.contains("chrome")
        || b.contains("safari")
        || b.contains("firefox")
        || b.contains("arc")
        || b.contains("brave")
        || b.contains("edge")
        || b.contains("opera")
    return isBrowser && t.contains("discord")
}

// MARK: - Green Ring Detector + Cached Vision OCR

struct GreenCluster {
    var minX: Int
    var maxX: Int
    var minY: Int
    var maxY: Int
    var greenCount: Int

    var width: Int { maxX - minX + 1 }
    var height: Int { maxY - minY + 1 }
}

final class GreenRingTracker {
    private struct CachedLabel {
        let name: String
        let confidence: Float
        let updatedAt: TimeInterval
    }

    private var labelCache: [String: CachedLabel] = [:]
    private let ciContext = CIContext(options: [.useSoftwareRenderer: false])
    private var lastSpeakers: [ActiveSpeaker] = []
    private var lastEmitTime: TimeInterval = 0

    /// Matches Discord's speaking-ring green (#23a55a / #2dc770 / #3ba55d / #43b581).
    @inline(__always)
    private func isDiscordGreen(r: UInt8, g: UInt8, b: UInt8) -> Bool {
        let ri = Int(r)
        let gi = Int(g)
        let bi = Int(b)
        return gi >= 115
            && ri <= 120
            && bi <= 150
            && (gi - ri) >= 42
            && (gi - bi) >= 20
    }

    func processFrame(pixelBuffer: CVPixelBuffer) -> [ActiveSpeaker]? {
        CVPixelBufferLockBaseAddress(pixelBuffer, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(pixelBuffer, .readOnly) }

        let width = CVPixelBufferGetWidth(pixelBuffer)
        let height = CVPixelBufferGetHeight(pixelBuffer)
        let bytesPerRow = CVPixelBufferGetBytesPerRow(pixelBuffer)
        guard let base = CVPixelBufferGetBaseAddress(pixelBuffer),
              width >= 64, height >= 64
        else {
            return nil
        }

        let ptr = base.assumingMemoryBound(to: UInt8.self)
        let strideStep = 4
        let gridW = (width + strideStep - 1) / strideStep
        let gridH = (height + strideStep - 1) / strideStep
        var mask = [Bool](repeating: false, count: gridW * gridH)
        var totalGreen = 0

        for gy in 0..<gridH {
            let py = gy * strideStep
            let rowOffset = py * bytesPerRow
            for gx in 0..<gridW {
                let px = gx * strideStep
                let idx = rowOffset + px * 4
                let b = ptr[idx]
                let g = ptr[idx + 1]
                let r = ptr[idx + 2]
                if isDiscordGreen(r: r, g: g, b: b) {
                    mask[gy * gridW + gx] = true
                    totalGreen += 1
                }
            }
        }

        let now = Date().timeIntervalSince1970

        if totalGreen < 4 {
            let changed = !lastSpeakers.isEmpty
            lastSpeakers = []
            if changed {
                lastEmitTime = now
                return []
            }
            return nil
        }

        var visited = [Bool](repeating: false, count: gridW * gridH)
        var clusters: [GreenCluster] = []
        var stack: [(Int, Int)] = []

        for gy in 0..<gridH {
            for gx in 0..<gridW {
                let startIdx = gy * gridW + gx
                if !mask[startIdx] || visited[startIdx] { continue }

                visited[startIdx] = true
                stack.append((gx, gy))
                var c = GreenCluster(
                    minX: gx * strideStep,
                    maxX: gx * strideStep,
                    minY: gy * strideStep,
                    maxY: gy * strideStep,
                    greenCount: 0
                )

                while let (cx, cy) = stack.popLast() {
                    c.greenCount += 1
                    let px = cx * strideStep
                    let py = cy * strideStep
                    if px < c.minX { c.minX = px }
                    if px > c.maxX { c.maxX = px }
                    if py < c.minY { c.minY = py }
                    if py > c.maxY { c.maxY = py }

                    let y0 = max(0, cy - 2)
                    let y1 = min(gridH - 1, cy + 2)
                    let x0 = max(0, cx - 2)
                    let x1 = min(gridW - 1, cx + 2)
                    for ny in y0...y1 {
                        for nx in x0...x1 {
                            let nIdx = ny * gridW + nx
                            if mask[nIdx] && !visited[nIdx] {
                                visited[nIdx] = true
                                stack.append((nx, ny))
                            }
                        }
                    }
                }

                let sampledArea = max(1, (c.width / strideStep + 1) * (c.height / strideStep + 1))
                let fillRatio = Float(c.greenCount) / Float(sampledArea)
                let isSidebarRing = c.width >= 16 && c.width <= 84
                    && c.height >= 16 && c.height <= 84
                    && c.greenCount >= 4
                    && fillRatio <= 0.70
                let isGridTileBorder = c.width >= 100 && c.height >= 70
                    && c.greenCount >= 18
                    && fillRatio <= 0.35

                if isSidebarRing || isGridTileBorder {
                    clusters.append(c)
                }
            }
        }

        var active: [ActiveSpeaker] = []
        var cgImageCache: CGImage?

        for (index, c) in clusters.prefix(6).enumerated() {
            let isSidebar = c.width <= 84 && c.height <= 84
            let layout = isSidebar ? "sidebar" : "tile"
            let normX = Float(c.minX) / Float(width)
            let normY = Float(c.minY) / Float(height)
            let cacheKey = "\(layout)_\(Int(normX * 25))_\(Int(normY * 40))"

            var name: String
            var confidence: Float

            if let cached = labelCache[cacheKey], (now - cached.updatedAt) < 3.5 {
                name = cached.name
                confidence = cached.confidence
            } else {
                if cgImageCache == nil {
                    let ciImg = CIImage(cvPixelBuffer: pixelBuffer)
                    cgImageCache = ciContext.createCGImage(
                        ciImg,
                        from: CGRect(x: 0, y: 0, width: width, height: height)
                    )
                }

                let cropRect: CGRect
                if isSidebar {
                    let rx = min(width - 1, c.maxX + 4)
                    let ry = max(0, c.minY - 6)
                    let rw = min(width - rx, 240)
                    let rh = min(height - ry, c.height + 14)
                    cropRect = CGRect(x: rx, y: ry, width: rw, height: rh)
                } else {
                    let rx = max(0, c.minX + 6)
                    let ry = max(0, c.maxY - 48)
                    let rw = min(width - rx, min(c.width - 12, 260))
                    let rh = min(height - ry, 46)
                    cropRect = CGRect(x: rx, y: ry, width: rw, height: rh)
                }

                if let fullImg = cgImageCache,
                   cropRect.width >= 20, cropRect.height >= 12,
                   let cropped = fullImg.cropping(to: cropRect),
                   let recognized = runFastOCR(on: cropped)
                {
                    name = recognized.0
                    confidence = recognized.1
                    labelCache[cacheKey] = CachedLabel(
                        name: name,
                        confidence: confidence,
                        updatedAt: now
                    )
                } else if let stale = labelCache[cacheKey] {
                    name = stale.name
                    confidence = stale.confidence * 0.8
                } else {
                    name = "Speaker \(index + 1)"
                    confidence = 0.25
                }
            }

            if !active.contains(where: { $0.name == name }) {
                active.append(ActiveSpeaker(
                    name: name,
                    confidence: confidence,
                    x: normX,
                    y: normY,
                    layout: layout
                ))
            }
        }

        let changed = active != lastSpeakers
        let heartbeatDue = !active.isEmpty && (now - lastEmitTime) >= 0.25

        if changed || heartbeatDue {
            lastSpeakers = active
            lastEmitTime = now
            return active
        }
        return nil
    }

    private func runFastOCR(on image: CGImage) -> (String, Float)? {
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .fast
        request.usesLanguageCorrection = false

        let handler = VNImageRequestHandler(cgImage: image, options: [:])
        do {
            try handler.perform([request])
            guard let results = request.results, !results.isEmpty else { return nil }
            for obs in results {
                if let top = obs.topCandidates(1).first {
                    let cleaned = top.string
                        .trimmingCharacters(in: .whitespacesAndNewlines)
                    if cleaned.count >= 2 && cleaned.count <= 36 {
                        return (cleaned, top.confidence)
                    }
                }
            }
        } catch {
            return nil
        }
        return nil
    }
}

// MARK: - SCStream Output Handlers

final class VideoCaptureDelegate: NSObject, SCStreamOutput, SCStreamDelegate {
    private let ringTracker = GreenRingTracker()

    func stream(
        _ stream: SCStream,
        didOutputSampleBuffer sampleBuffer: CMSampleBuffer,
        of type: SCStreamOutputType
    ) {
        guard sampleBuffer.isValid, type == .screen else { return }
        if let pixelBuffer = CMSampleBufferGetImageBuffer(sampleBuffer) {
            if let speakers = ringTracker.processFrame(pixelBuffer: pixelBuffer) {
                emitJSON(SpeakersEvent(
                    type: "speakers",
                    ts_ms: nowMs(),
                    active: speakers
                ))
            }
        }
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        emitJSON(ErrorEvent(type: "error", message: "Video stream stopped: \(error.localizedDescription)"))
    }
}

final class AudioCaptureDelegate: NSObject, SCStreamOutput, SCStreamDelegate {
    private let sampleRate: Int = 16000

    func stream(
        _ stream: SCStream,
        didOutputSampleBuffer sampleBuffer: CMSampleBuffer,
        of type: SCStreamOutputType
    ) {
        guard sampleBuffer.isValid, type == .audio else { return }
        handleAudio(sampleBuffer)
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        emitJSON(ErrorEvent(type: "error", message: "Audio stream stopped: \(error.localizedDescription)"))
    }

    private func handleAudio(_ sampleBuffer: CMSampleBuffer) {
        guard let desc = CMSampleBufferGetFormatDescription(sampleBuffer),
              let asbdPtr = CMAudioFormatDescriptionGetStreamBasicDescription(desc)
        else {
            return
        }
        let asbd = asbdPtr.pointee
        let numFrames = CMSampleBufferGetNumSamples(sampleBuffer)
        guard numFrames > 0 else { return }

        var blockBuffer: CMBlockBuffer?
        let channelCount = max(1, Int(asbd.mChannelsPerFrame))
        let bufferListSize = MemoryLayout<AudioBufferList>.size
            + (channelCount - 1) * MemoryLayout<AudioBuffer>.size
        let rawABL = UnsafeMutableRawPointer.allocate(
            byteCount: bufferListSize,
            alignment: MemoryLayout<AudioBufferList>.alignment
        )
        defer { rawABL.deallocate() }
        let ablPtr = rawABL.assumingMemoryBound(to: AudioBufferList.self)

        let status = CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
            sampleBuffer,
            bufferListSizeNeededOut: nil,
            bufferListOut: ablPtr,
            bufferListSize: bufferListSize,
            blockBufferAllocator: nil,
            blockBufferMemoryAllocator: nil,
            flags: kCMSampleBufferFlag_AudioBufferList_Assure16ByteAlignment,
            blockBufferOut: &blockBuffer
        )
        guard status == noErr else { return }

        let abl = UnsafeMutableAudioBufferListPointer(ablPtr)
        let isFloat = (asbd.mFormatFlags & kAudioFormatFlagIsFloat) != 0
        let isNonInterleaved = (asbd.mFormatFlags & kAudioFormatFlagIsNonInterleaved) != 0

        var mono = [Float](repeating: 0, count: numFrames)

        if isFloat {
            if isNonInterleaved {
                let count = min(channelCount, abl.count)
                for ch in 0..<count {
                    guard let data = abl[ch].mData else { continue }
                    let samples = data.assumingMemoryBound(to: Float.self)
                    let available = min(numFrames, Int(abl[ch].mDataByteSize) / MemoryLayout<Float>.size)
                    for i in 0..<available {
                        mono[i] += samples[i] / Float(count)
                    }
                }
            } else if let data = abl.first?.mData {
                let samples = data.assumingMemoryBound(to: Float.self)
                let total = Int(abl[0].mDataByteSize) / MemoryLayout<Float>.size
                let frames = min(numFrames, total / channelCount)
                for i in 0..<frames {
                    var sum: Float = 0
                    for ch in 0..<channelCount {
                        sum += samples[i * channelCount + ch]
                    }
                    mono[i] = sum / Float(channelCount)
                }
            }
        } else {
            if let data = abl.first?.mData {
                let samples = data.assumingMemoryBound(to: Int16.self)
                let total = Int(abl[0].mDataByteSize) / MemoryLayout<Int16>.size
                let frames = min(numFrames, total / channelCount)
                for i in 0..<frames {
                    var sum: Float = 0
                    for ch in 0..<channelCount {
                        sum += Float(samples[i * channelCount + ch]) / 32768.0
                    }
                    mono[i] = sum / Float(channelCount)
                }
            }
        }

        var sumSq: Float = 0
        var pcm16 = Data(capacity: numFrames * 2)
        for sample in mono {
            sumSq += sample * sample
            let clamped = max(-1.0, min(1.0, sample))
            var s16 = Int16(clamped * 32767.0).littleEndian
            withUnsafeBytes(of: &s16) { pcm16.append(contentsOf: $0) }
        }
        let rms = sqrt(sumSq / Float(max(1, numFrames)))

        emitJSON(AudioEvent(
            type: "audio",
            ts_ms: nowMs(),
            sample_rate: Int(asbd.mSampleRate > 0 ? asbd.mSampleRate : Double(sampleRate)),
            rms: rms,
            pcm16_b64: pcm16.base64EncodedString()
        ))
    }
}

// MARK: - Entry Point

@main
struct YupYupCaptureCLI {
    static func main() async {
        // Initialize CoreGraphics / WindowServer connection required by ScreenCaptureKit on macOS 26+
        _ = CGMainDisplayID()
        _ = await MainActor.run { NSApplication.shared }

        let args = CommandLine.arguments

        if args.contains("--list") {
            await listWindows()
            return
        }

        var requestedWindowId: UInt32?
        if let idx = args.firstIndex(of: "--window-id"), idx + 1 < args.count {
            requestedWindowId = UInt32(args[idx + 1])
        }

        await startCapture(windowId: requestedWindowId)
    }

    static func listWindows() async {
        do {
            let content = try await SCShareableContent.excludingDesktopWindows(
                false,
                onScreenWindowsOnly: false
            )
            let targets: [TargetWindow] = content.windows.compactMap { w in
                guard let app = w.owningApplication,
                      w.frame.width >= 250,
                      w.frame.height >= 180
                else {
                    return nil
                }
                let title = w.title ?? ""
                let appName = app.applicationName
                let bundleId = app.bundleIdentifier
                let isNative = isNativeDiscordClient(bundleId: bundleId, appName: appName)
                let isTab = isDiscordBrowserTab(bundleId: bundleId, title: title)
                return TargetWindow(
                    id: w.windowID,
                    app_name: appName,
                    bundle_id: bundleId,
                    title: title.isEmpty ? appName : title,
                    width: Int(w.frame.width),
                    height: Int(w.frame.height),
                    is_discord: isNative || isTab
                )
            }
            .sorted { a, b in
                let aNative = isNativeDiscordClient(bundleId: a.bundle_id, appName: a.app_name)
                let bNative = isNativeDiscordClient(bundleId: b.bundle_id, appName: b.app_name)
                if aNative != bNative { return aNative }
                if a.is_discord != b.is_discord { return a.is_discord }
                return (a.width * a.height) > (b.width * b.height)
            }

            emitJSON(targets)
        } catch {
            emitJSON(ErrorEvent(
                type: "error",
                message: "Screen Recording permission required or failed to list windows: \(error.localizedDescription)"
            ))
            exit(1)
        }
    }

    static func startCapture(windowId: UInt32?) async {
        do {
            let content = try await SCShareableContent.excludingDesktopWindows(
                false,
                onScreenWindowsOnly: false
            )

            let targetWindow: SCWindow?
            if let wid = windowId {
                targetWindow = content.windows.first(where: { $0.windowID == wid })
            } else {
                // 1. Prefer native Discord desktop client (largest window)
                let nativeDiscord = content.windows
                    .filter { w in
                        guard let app = w.owningApplication else { return false }
                        return isNativeDiscordClient(
                            bundleId: app.bundleIdentifier,
                            appName: app.applicationName
                        ) && w.frame.width >= 250 && w.frame.height >= 180
                    }
                    .sorted { ($0.frame.width * $0.frame.height) > ($1.frame.width * $1.frame.height) }
                    .first

                // 2. Fallback to browser tab with "Discord" in title
                targetWindow = nativeDiscord ?? content.windows
                    .filter { w in
                        guard let app = w.owningApplication else { return false }
                        return isDiscordBrowserTab(
                            bundleId: app.bundleIdentifier,
                            title: w.title ?? ""
                        ) && w.frame.width >= 250 && w.frame.height >= 180
                    }
                    .sorted { ($0.frame.width * $0.frame.height) > ($1.frame.width * $1.frame.height) }
                    .first
            }

            guard let window = targetWindow else {
                emitJSON(ErrorEvent(
                    type: "error",
                    message: "No Discord window found. Open Discord (or click Window to pick one) and try again."
                ))
                exit(2)
            }

            // Stream 1: Window-isolated video (10 fps) for green-ring detection & OCR
            let videoFilter = SCContentFilter(desktopIndependentWindow: window)
            let videoConfig = SCStreamConfiguration()
            videoConfig.capturesAudio = false
            videoConfig.minimumFrameInterval = CMTime(value: 1, timescale: 10)
            videoConfig.pixelFormat = kCVPixelFormatType_32BGRA
            videoConfig.showsCursor = false
            videoConfig.width = min(Int(window.frame.width), 1440)
            videoConfig.height = min(Int(window.frame.height), 900)

            let videoDelegate = VideoCaptureDelegate()
            let videoStream = SCStream(filter: videoFilter, configuration: videoConfig, delegate: videoDelegate)
            let videoQueue = DispatchQueue(label: "com.yupyup.capture.video", qos: .userInitiated)
            try videoStream.addStreamOutput(videoDelegate, type: .screen, sampleHandlerQueue: videoQueue)

            // Stream 2: App-wide audio capture (captures Discord AND all Discord Helper Electron processes!)
            let audioDelegate = AudioCaptureDelegate()
            let audioQueue = DispatchQueue(label: "com.yupyup.capture.audio", qos: .userInteractive)
            let audioStream: SCStream

            if let display = content.displays.first, let owningApp = window.owningApplication {
                let targetBundlePrefix = owningApp.bundleIdentifier.lowercased()
                let matchingApps = content.applications.filter { app in
                    let b = app.bundleIdentifier.lowercased()
                    let n = app.applicationName.lowercased()
                    if isNativeDiscordClient(bundleId: targetBundlePrefix, appName: owningApp.applicationName) {
                        return b.contains("discord") || n.contains("discord") || b.contains("vesktop") || b.contains("webcord")
                    }
                    return b == targetBundlePrefix || b.hasPrefix(targetBundlePrefix + ".")
                }
                let appsToCapture = matchingApps.isEmpty ? [owningApp] : matchingApps
                let audioFilter = SCContentFilter(
                    display: display,
                    including: appsToCapture,
                    exceptingWindows: []
                )
                let audioConfig = SCStreamConfiguration()
                audioConfig.capturesAudio = true
                audioConfig.excludesCurrentProcessAudio = true
                audioConfig.sampleRate = 16000
                audioConfig.channelCount = 1
                // Minimal video overhead on the audio-only stream
                audioConfig.width = 64
                audioConfig.height = 64
                audioConfig.minimumFrameInterval = CMTime(value: 1, timescale: 1)

                audioStream = SCStream(filter: audioFilter, configuration: audioConfig, delegate: audioDelegate)
                try audioStream.addStreamOutput(audioDelegate, type: .audio, sampleHandlerQueue: audioQueue)
            } else {
                // Fallback: single-window audio
                let fallbackConfig = SCStreamConfiguration()
                fallbackConfig.capturesAudio = true
                fallbackConfig.excludesCurrentProcessAudio = true
                fallbackConfig.sampleRate = 16000
                fallbackConfig.channelCount = 1
                audioStream = SCStream(filter: videoFilter, configuration: fallbackConfig, delegate: audioDelegate)
                try audioStream.addStreamOutput(audioDelegate, type: .audio, sampleHandlerQueue: audioQueue)
            }

            try await videoStream.startCapture()
            try await audioStream.startCapture()

            let label = window.title?.isEmpty == false
                ? window.title!
                : (window.owningApplication?.applicationName ?? "Discord")

            emitJSON(StatusEvent(
                type: "status",
                state: "capturing",
                message: "Capturing audio & green rings from \(label)",
                target_title: label
            ))

            try await Task.sleep(nanoseconds: UInt64.max)
        } catch {
            emitJSON(ErrorEvent(
                type: "error",
                message: "Failed to start ScreenCaptureKit stream: \(error.localizedDescription)"
            ))
            exit(1)
        }
    }
}
