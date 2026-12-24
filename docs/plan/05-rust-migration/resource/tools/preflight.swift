import CoreGraphics
import ApplicationServices
import Foundation
// What the process that launched this binary may do, and which displays exist
print("screen_recording_granted=\(CGPreflightScreenCaptureAccess())")
print("accessibility_trusted=\(AXIsProcessTrusted())")
var ids = [CGDirectDisplayID](repeating: 0, count: 8)
var n: UInt32 = 0
CGGetActiveDisplayList(8, &ids, &n)
for i in 0..<Int(n) {
    let d = ids[i]
    // scale = backing pixels per point (1 = not Retina)
    let mode = CGDisplayCopyDisplayMode(d)
    let scale = mode.map { Double($0.pixelWidth) / Double(max(1, $0.width)) } ?? 0
    print("display \(d): \(CGDisplayPixelsWide(d))x\(CGDisplayPixelsHigh(d)) scale=\(scale) main=\(CGDisplayIsMain(d) != 0)")
}
print("displays=\(n)")
