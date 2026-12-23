// Test-only. The benchmark checkpoint puts exactly five fixture windows on
// screen. Never start a gesture if another program occupies the target point.
import AppKit
import ApplicationServices

func fail(_ reason: String) -> Never {
    fputs("Native drag rejected. \(reason)\n", stderr)
    exit(1)
}

guard CommandLine.arguments.count == 2, let pid = pid_t(CommandLine.arguments[1]),
      pid > 0, let app = NSRunningApplication(processIdentifier: pid),
      app.bundleIdentifier == "com.jixoai.browser", app.isActive,
      AXIsProcessTrusted(), CGPreflightPostEventAccess() else {
    fail("Foreground test application and Accessibility access required.")
}

typealias Frames = [CGWindowID: CGRect]
func windows() -> (CGWindowID, Frames)? {
    let options: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]
    guard let list = CGWindowListCopyWindowInfo(options, kCGNullWindowID) as? [[String: Any]] else { return nil }
    var frames = Frames()
    var focused: CGWindowID?
    for entry in list where entry["kCGWindowOwnerPID"] as? Int32 == pid && entry["kCGWindowLayer"] as? Int == 0 {
        guard let number = entry["kCGWindowNumber"] as? UInt32,
              let bounds = entry["kCGWindowBounds"] as? NSDictionary,
              let rect = CGRect(dictionaryRepresentation: bounds), rect.width >= 400, rect.height >= 260 else { continue }
        if frames.isEmpty {
            guard entry["kCGWindowName"] as? String == "拾光笔记" else { return nil }
            focused = number
        }
        frames[number] = rect
    }
    guard let id = focused, frames.count == 5 else { return nil }
    return (id, frames)
}

func hitsFixture(_ point: CGPoint) -> Bool {
    var hit: AXUIElement?
    var owner: pid_t = 0
    guard AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), Float(point.x), Float(point.y), &hit) == .success,
          let element = hit, AXUIElementGetPid(element, &owner) == .success, owner == pid else { return false }
    var role: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, kAXRoleAttribute as CFString, &role) == .success else { return false }
    return ["AXWindow", "AXGroup", "AXStaticText"].contains(role as? String ?? "")
}

guard let (id, before) = windows(), let frame = before[id],
      let original = CGEvent(source: nil)?.location else { fail("Cannot locate five test windows.") }
let start = CGPoint(x: frame.minX + 214, y: frame.minY + 12)
let end = CGPoint(x: start.x + 264, y: start.y + 240)
guard hitsFixture(start), frame.contains(end),
      !CGEventSource.buttonState(.combinedSessionState, button: .left),
      CGEventSource.flagsState(.combinedSessionState).intersection([.maskCommand, .maskShift, .maskAlternate, .maskControl]).isEmpty
else { fail("Target or mouse state changed.") }

func mouse(_ type: CGEventType, _ point: CGPoint) -> CGEvent {
    guard let event = CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: point, mouseButton: .left)
        else { fail("Could not prepare mouse event.") }
    event.setIntegerValueField(.mouseEventClickState, value: 1)
    return event
}

let down = mouse(.leftMouseDown, start)
let drag = (1...24).map { step in
    let next = mouse(.leftMouseDragged, CGPoint(x: start.x + CGFloat(step * 11), y: start.y + CGFloat(step * 10)))
    next.setIntegerValueField(.mouseEventDeltaX, value: 11)
    next.setIntegerValueField(.mouseEventDeltaY, value: 10)
    return next
}
let up = mouse(.leftMouseUp, end)
mouse(.mouseMoved, start).post(tap: .cghidEventTap)
usleep(65000)
guard app.isActive, hitsFixture(start), windows()?.1 == before else { fail("Window changed before input.") }
down.post(tap: .cghidEventTap)
usleep(80000)
for event in drag {
    event.post(tap: .cghidEventTap)
    usleep(24000)
}
up.post(tap: .cghidEventTap)
usleep(160000)
if let location = CGEvent(source: nil)?.location, abs(location.x - end.x) < 3, abs(location.y - end.y) < 3 {
    CGWarpMouseCursorPosition(original)
}
guard let (newID, after) = windows(), id == newID, let moved = after[id] else { fail("Window identity changed.") }
let dx = moved.minX - frame.minX
let dy = moved.minY - frame.minY
let siblingsUnchanged = before.filter({ $0.key != id }) == after.filter({ $0.key != id })
print("Frame size unchanged", frame.size == moved.size, "Siblings unchanged", siblingsUnchanged)
print("Titlebar displacement \(dx), \(dy) points")
// AppKit may consume the first move to start tracking or snap to another
// window edge. Require substantial displacement along both axes.
guard (132...280).contains(dx), (120...256).contains(dy), frame.size == moved.size,
      siblingsUnchanged else { fail("Unexpected native frames.") }
print("Native titlebar drag preserved four sibling frames")
