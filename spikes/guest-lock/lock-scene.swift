// Prints what the lock test needs, with no window titles or app names other
// than whether a window is Focal's: the front window's frame, its display,
// and two places to measure (a spot the blur covers, the locked window's middle).
import AppKit
let mode = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "scene"
let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
func rect(_ w: [String: Any]) -> CGRect {
    let b = w[kCGWindowBounds as String] as? [String: Double] ?? [:]
    return CGRect(x: b["X"] ?? 0, y: b["Y"] ?? 0, width: b["Width"] ?? 0, height: b["Height"] ?? 0)
}
let layer0 = list.filter { ($0[kCGWindowLayer as String] as? Int) == 0 }
if mode == "hidden" {
    print(NSWorkspace.shared.runningApplications.filter { $0.activationPolicy == .regular && $0.isHidden }.map { String($0.processIdentifier) }.joined(separator: " "))
    exit(0)
}
if mode == "unhide" {
    for pid in CommandLine.arguments.dropFirst(2) {
        if let p = Int32(pid), let app = NSRunningApplication(processIdentifier: p) { app.unhide() }
    }
    exit(0)
}
if mode == "order" {
    // Who owns the frontmost ordinary windows, as focal / other.
    let owners = layer0.prefix(6).map { (($0[kCGWindowOwnerName as String] as? String) ?? "?").lowercased() == "focal" ? "focal" : "other" }
    print("front to back: \(owners.joined(separator: ", "))")
    let prompt = list.contains { ($0[kCGWindowOwnerName as String] as? String) == "coreautha" }
    print("unlock prompt on screen: \(prompt)")
    exit(0)
}
guard let front = NSWorkspace.shared.frontmostApplication?.processIdentifier,
      let win = layer0.first(where: { ($0[kCGWindowOwnerPID as String] as? Int32) == front && rect($0).width >= 300 && rect($0).height >= 300 }) else {
    print("NONE")
    exit(1)
}
let f = rect(win)
var count: UInt32 = 0
var ids = [CGDirectDisplayID](repeating: 0, count: 8)
CGGetActiveDisplayList(8, &ids, &count)
let bounds = ids.prefix(Int(count)).map { CGDisplayBounds($0) }
guard let d = bounds.first(where: { $0.contains(CGPoint(x: f.midX, y: f.midY)) }) else {
    print("NONE")
    exit(1)
}
// A 60 pt square of the display the window doesn't reach, clear of the menu bar and the Dock.
let keepOut = f.insetBy(dx: -12, dy: -12)
var blurRect: CGRect? = nil
var y = d.minY + 50
search: while y + 60 < d.maxY - 110 {
    var x = d.minX + 8
    while x + 60 < d.maxX - 8 {
        let r = CGRect(x: x, y: y, width: 60, height: 60)
        if !r.intersects(keepOut) { blurRect = r; break search }
        x += 30
    }
    y += 30
}
print("DISPLAY \(Int(d.minX)) \(Int(d.minY)) \(Int(d.width)) \(Int(d.height))")
if let r = blurRect { print("BLUR \(Int(r.minX - d.minX)) \(Int(r.minY - d.minY)) 60 60") } else { print("BLUR none") }
print("HOLE \(Int(f.midX - 40 - d.minX)) \(Int(f.midY - 40 - d.minY)) 80 80")
