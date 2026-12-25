// Opens a test recording with AVFoundation, as a player would, and prints what is in it.
// It reads only the colour at the four test windows and the level of each sound track.
import AVFoundation

let url = URL(fileURLWithPath: CommandLine.arguments[1])
let asset = AVURLAsset(url: url)
let duration = try await asset.load(.duration).seconds
let playable = try await asset.load(.isPlayable)
print("playable \(playable), \(String(format: "%.2f", duration)) s")

func decodedSamples(_ track: AVAssetTrack, _ settings: [String: Any], _ each: (CMSampleBuffer) -> Void) throws -> (Int, Double) {
    let reader = try AVAssetReader(asset: asset)
    let output = AVAssetReaderTrackOutput(track: track, outputSettings: settings)
    reader.add(output)
    reader.startReading()
    var count = 0, last = 0.0
    while let sample = output.copyNextSampleBuffer() {
        guard CMSampleBufferGetNumSamples(sample) > 0 else { continue }
        count += 1
        last = CMSampleBufferGetPresentationTimeStamp(sample).seconds
        each(sample)
    }
    if reader.status != .completed { print("  DECODE ERROR: \(String(describing: reader.error))") }
    return (count, last)
}

let video = try await asset.loadTracks(withMediaType: .video)[0]
let size = try await video.load(.naturalSize)
let (frames, last) = try decodedSamples(video, [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA]) { _ in }
print("video \(Int(size.width))x\(Int(size.height)), \(frames) frames decoded, last at \(String(format: "%.2f", last)) s")

let generator = AVAssetImageGenerator(asset: asset)
generator.requestedTimeToleranceBefore = .zero
generator.requestedTimeToleranceAfter = .zero
let (w, h) = (size.width / 2, size.height / 2)  // points on a Retina display
let spots: [(String, CGPoint, [Int])] = [
    ("panel", CGPoint(x: w / 2, y: 215), [255, 0, 255]),
    ("camera", CGPoint(x: w - 340, y: h - 270), [0, 255, 0]),
    ("picture", CGPoint(x: 210, y: h - 220), [255, 255, 0]),
    ("late panel", CGPoint(x: 210, y: h - 580), [0, 255, 255]),
]
for time in [2.0, 5.0, max(0, last - 0.05)] {
    let image = try await generator.image(at: CMTime(seconds: time, preferredTimescale: 600)).image
    var line = String(format: "  at %5.2f s:", time)
    for (name, point, want) in spots {
        var pixel = [UInt8](repeating: 0, count: 4)
        let context = CGContext(data: &pixel, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        context.draw(image, in: CGRect(x: -point.x * 2, y: -(size.height - point.y * 2), width: size.width, height: size.height))
        let seen = zip(pixel, want).allSatisfy { abs(Int($0) - $1) < 60 }
        line += " \(name)=\(seen ? "VISIBLE" : "hidden")(\(pixel[0]),\(pixel[1]),\(pixel[2]))"
    }
    print(line)
}

// Per second: loudness of everything, and of the 1 kHz test tone alone (dBFS).
for (index, track) in try await asset.loadTracks(withMediaType: .audio).enumerated() {
    var samples: [Float] = []
    let settings: [String: Any] = [AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 48000, AVNumberOfChannelsKey: 1,
        AVLinearPCMBitDepthKey: 32, AVLinearPCMIsFloatKey: true, AVLinearPCMIsNonInterleaved: false]
    let (_, end) = try decodedSamples(track, settings) { sample in
        let block = CMSampleBufferGetDataBuffer(sample)!
        var part = [Float](repeating: 0, count: CMBlockBufferGetDataLength(block) / 4)
        CMBlockBufferCopyDataBytes(block, atOffset: 0, dataLength: part.count * 4, destination: &part)
        samples += part
    }
    let db = { (x: Double) in x > 0 ? String(format: "%4.0f", max(-160, 20 * log10(x))) : "-inf" }
    var all = "", tone = ""
    for start in stride(from: 0, to: samples.count - 47999, by: 48000) {
        var sum = 0.0, re = 0.0, im = 0.0
        for i in 0..<48000 {
            let x = Double(samples[start + i]), phase = 2 * Double.pi * 1000 * Double(i) / 48000
            sum += x * x; re += x * cos(phase); im += x * sin(phase)
        }
        all += " " + db((sum / 48000).squareRoot())
        tone += " " + db((re * re + im * im).squareRoot() / 24000 / 2.0.squareRoot())
    }
    print("\(index == 0 ? "mac sound " : "microphone") \(String(format: "%.2f", end)) s  all:\(all)\n                     1 kHz:\(tone)")
}
