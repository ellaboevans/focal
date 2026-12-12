// Reads the recording `guest-lock spaces` made and prints the brightness
// (0 black, 1 white) of each RECT over time: numbers only.
// usage: swift spaces-measure.swift <movie> <area w> <area h> <name x y w h>...
import AVFoundation
import Foundation

let args = CommandLine.arguments
let url = URL(fileURLWithPath: args[1])
let (areaW, areaH) = (Double(args[2])!, Double(args[3])!)
var rects: [(String, Double, Double, Double, Double)] = []
var i = 4
while i + 4 < args.count {
    rects.append((args[i], Double(args[i + 1])!, Double(args[i + 2])!, Double(args[i + 3])!, Double(args[i + 4])!))
    i += 5
}
let asset = AVURLAsset(url: url)
let sem = DispatchSemaphore(value: 0)
var track: AVAssetTrack?
Task {
    track = try? await asset.loadTracks(withMediaType: .video).first
    sem.signal()
}
sem.wait()
guard let track, let reader = try? AVAssetReader(asset: asset) else {
    print("cannot read the recording")
    exit(1)
}
let output = AVAssetReaderTrackOutput(track: track, outputSettings: [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA])
reader.add(output)
reader.startReading()
for (n, r) in rects.enumerated() { print("  \(n + 1): \(r.0)") }
print("  time  " + (1...rects.count).map { String($0).padding(toLength: 4, withPad: " ", startingAt: 0) }.joined(separator: " "))
var last: [Int] = []
var frames = 0
var lastT = 0.0
while let sample = output.copyNextSampleBuffer(), let buffer = CMSampleBufferGetImageBuffer(sample) {
    frames += 1
    let t = CMTimeGetSeconds(CMSampleBufferGetPresentationTimeStamp(sample))
    lastT = t
    CVPixelBufferLockBaseAddress(buffer, .readOnly)
    let (w, h, stride) = (CVPixelBufferGetWidth(buffer), CVPixelBufferGetHeight(buffer), CVPixelBufferGetBytesPerRow(buffer))
    let base = CVPixelBufferGetBaseAddress(buffer)!.assumingMemoryBound(to: UInt8.self)
    var values: [Double] = []
    for (_, x, y, rw, rh) in rects {
        let (x0, x1) = (Int(x / areaW * Double(w)), min(w, Int((x + rw) / areaW * Double(w))))
        let (y0, y1) = (Int(y / areaH * Double(h)), min(h, Int((y + rh) / areaH * Double(h))))
        var sum = 0
        var n = 0
        var py = y0
        while py < y1 {
            var px = x0
            while px < x1 {
                let p = base + py * stride + px * 4
                sum += Int(p[0]) + Int(p[1]) + Int(p[2])
                n += 3
                px += 2
            }
            py += 2
        }
        values.append(n > 0 ? Double(sum) / Double(n) / 255.0 : -1)
    }
    CVPixelBufferUnlockBaseAddress(buffer, .readOnly)
    // Only frames where something changed by 0.04 or more.
    let key = values.map { Int(($0 * 20).rounded()) }
    if key != last {
        print(String(format: "  %5.2f  ", t) + values.map { String(format: "%.2f", $0) }.joined(separator: " "))
        last = key
    }
}
print("frames read: \(frames), last at \(String(format: "%.2f", lastT)) s")
