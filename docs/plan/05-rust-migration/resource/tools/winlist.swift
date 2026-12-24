import CoreGraphics
import Foundation
// usage: winlist <pid>   one line per window of the process, hidden ones included; the last line is the totals
guard CommandLine.arguments.count == 2, let pid = Int32(CommandLine.arguments[1]) else { print("usage: winlist <pid>"); exit(2) }
let all = (CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]]) ?? []
var total = 0, onscreen = 0
for w in all where (w[kCGWindowOwnerPID as String] as? Int32) == pid {
    total += 1
    let on = (w[kCGWindowIsOnscreen as String] as? Bool) ?? false
    if on { onscreen += 1 }
    let b = (w[kCGWindowBounds as String] as? [String: Any]) ?? [:]
    let size = "\(Int((b["Width"] as? Double) ?? 0))x\(Int((b["Height"] as? Double) ?? 0))"
    let name = (w[kCGWindowName as String] as? String) ?? ""
    if on { print("onscreen layer=\(w[kCGWindowLayer as String] ?? "?") size=\(size) name=\"\(name)\"") }
}
print("total=\(total) onscreen=\(onscreen)")
