import ApplicationServices
import Foundation
// usage: axclose <pid>   presses the close button of every window of the process (Accessibility API, no focus needed)
guard CommandLine.arguments.count == 2, let pid = Int32(CommandLine.arguments[1]) else { print("usage: axclose <pid>"); exit(2) }
guard AXIsProcessTrusted() else { print("accessibility not granted"); exit(3) }
let app = AXUIElementCreateApplication(pid)
var value: CFTypeRef?
// The process's windows as the OS sees them
guard AXUIElementCopyAttributeValue(app, kAXWindowsAttribute as CFString, &value) == .success, let windows = value as? [AXUIElement] else { print("windows=0 (no accessible window)"); exit(0) }
var closed = 0
for window in windows {
    var button: CFTypeRef?
    // The standard close button of the title bar
    if AXUIElementCopyAttributeValue(window, kAXCloseButtonAttribute as CFString, &button) == .success, let button = button {
        if AXUIElementPerformAction(button as! AXUIElement, kAXPressAction as CFString) == .success { closed += 1 }
    }
}
print("windows=\(windows.count) close_pressed=\(closed)")
