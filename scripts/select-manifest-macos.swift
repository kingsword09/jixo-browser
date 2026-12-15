// Test helper only. Restrict Accessibility actions to the fresh app process,
// its manifest sheet and the randomly named directory and files of this run.
import AppKit
import ApplicationServices

guard CommandLine.arguments.count == 4, let pid = pid_t(CommandLine.arguments[1]),
      pid > 0, NSRunningApplication(processIdentifier: pid)?.bundleIdentifier == "org.fde2e.browser" else {
    exit(2)
}
let folder = CommandLine.arguments[2]
let package = CommandLine.arguments[3]
guard folder.hasPrefix("fde2e-native-"), !folder.contains("/"),
      ["initial", "update"].contains(package) else { exit(2) }
guard AXIsProcessTrusted() else {
    fputs("Native file selection needs Accessibility access for the test runner.\n", stderr)
    exit(3)
}
let filename = "\(folder)-\(package).json"
let app = AXUIElementCreateApplication(pid)

func attribute(_ element: AXUIElement, _ key: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, key as CFString, &value) == .success else { return nil }
    return value
}

func children(_ element: AXUIElement) -> [AXUIElement] {
    attribute(element, "AXChildren") as? [AXUIElement] ?? []
}

func descendants(_ element: AXUIElement, role: String, depth: Int = 0) -> [AXUIElement] {
    guard depth < 14, let current = attribute(element, "AXRole") as? String else { return [] }
    if current == role { return [element] }
    if ["AXWebArea", "AXOutline", "AXToolbar"].contains(current) { return [] }
    return children(element).flatMap { descendants($0, role: role, depth: depth + 1) }
}

func chooser() -> AXUIElement? {
    let windows = attribute(app, "AXWindows") as? [AXUIElement] ?? []
    return windows.flatMap { descendants($0, role: "AXSheet") }.first { sheet in
        children(sheet).contains { attribute($0, "AXValue") as? String == "选择应用清单 metadata.json" }
    }
}

func item(_ name: String, in sheet: AXUIElement) -> AXUIElement? {
    for list in descendants(sheet, role: "AXList").reversed() {
        for row in children(list) {
            if let match = children(row).first(where: { attribute($0, "AXValue") as? String == name }) {
                return match
            }
        }
    }
    return nil
}

// On Ventura a panel may return an AX error even though AXOpen already
// navigated or dismissed the sheet. Never retry that action on a replacement
// panel. The test requires a matching CEF path and document after each request.
var enteredFolder = false
for _ in 0..<24 {
    if let sheet = chooser() {
        if let file = item(filename, in: sheet) {
            _ = AXUIElementPerformAction(file, "AXOpen" as CFString)
            exit(0)
        }
        if !enteredFolder, let directory = item(folder, in: sheet) {
            enteredFolder = true
            _ = AXUIElementPerformAction(directory, "AXOpen" as CFString)
        }
    }
    usleep(180_000)
}
fputs("No matching manifest in the test application's native sheet.\n", stderr)
exit(4)
