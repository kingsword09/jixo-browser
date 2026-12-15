// Resize only the foreground benchmark window owned by this launch. The
// accessibility calls exercise AppKit window layout without moving the pointer.
import AppKit
import ApplicationServices

guard CommandLine.arguments.count == 2, let pid = pid_t(CommandLine.arguments[1]),
      pid > 0, let app = NSRunningApplication(processIdentifier: pid),
      app.bundleIdentifier == "org.fde2e.browser", app.isActive, AXIsProcessTrusted() else { exit(2) }

func attribute(_ element: AXUIElement, _ key: String) -> CFTypeRef? {
    var result: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, key as CFString, &result) == .success else { return nil }
    return result
}

let target = AXUIElementCreateApplication(pid)
guard let items = attribute(target, kAXWindowsAttribute) as? [AXUIElement],
      let window = items.first(where: { attribute($0, kAXTitleAttribute) as? String == "Fde2e motion fixture" }),
      let initial = attribute(window, kAXSizeAttribute) else { exit(3) }
var size = CGSize.zero
guard AXValueGetValue(initial as! AXValue, .cgSize, &size), size.width >= 1000 else { exit(4) }

let start = ProcessInfo.processInfo.systemUptime
var late = 0
for step in 1...240 {
    let next = start + Double(step) / 60
    let remaining = next - ProcessInfo.processInfo.systemUptime
    if remaining > 0 { Thread.sleep(forTimeInterval: remaining) }
    if ProcessInfo.processInfo.systemUptime - next > 1.0 / 60 { late += 1 }
    guard app.isActive else { exit(6) }
    var proposed = CGSize(width: size.width - (1 - cos(Double(step) * Double.pi / 60)) * 200, height: size.height)
    guard let value = AXValueCreate(.cgSize, &proposed),
          AXUIElementSetAttributeValue(window, kAXSizeAttribute as CFString, value) == .success else { exit(5) }
}
print(late)
