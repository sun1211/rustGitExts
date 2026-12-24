import CoreGraphics
import Foundation
// usage: inject <virtual keycode> <modifiers: any of c a s m>   e.g. `inject 19 ca` = Ctrl+Option+2
let args = CommandLine.arguments
guard args.count == 3, let code = UInt16(args[1]) else { print("usage: inject <keycode> <c|a|s|m...>"); exit(2) }
var flags: CGEventFlags = []
if args[2].contains("c") { flags.insert(.maskControl) }
if args[2].contains("a") { flags.insert(.maskAlternate) }
if args[2].contains("s") { flags.insert(.maskShift) }
if args[2].contains("m") { flags.insert(.maskCommand) }
// Key down then key up, with the modifiers on both events
for down in [true, false] {
    guard let event = CGEvent(keyboardEventSource: nil, virtualKey: CGKeyCode(code), keyDown: down) else { print("cannot make the event"); exit(1) }
    event.flags = flags
    event.post(tap: .cghidEventTap)
    usleep(60_000)
}
print("posted keycode=\(code) flags=\(args[2])")
