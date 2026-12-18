// AppKit-only control. Match the two tested frame sizes and live window
// counts. This disposable process has no browser, network or persistent data.
import AppKit

let app = NSApplication.shared
app.setActivationPolicy(.regular)
var windows: [NSWindow] = []
let sizes = [(1152,760), (790,610), (860,620), (1132,710), (696,490)]
let names = ["Desk", "Installer", "Weather", "web.browser.dweb", "alpha.demo.dweb"]
for (index, size) in sizes.enumerated() {
    let frame = NSMakeRect(CGFloat(160+index*32), CGFloat(80+index*30),
                           CGFloat(size.0), CGFloat(size.1))
    let window = NSWindow(contentRect: frame, styleMask: [.titled, .closable, .miniaturizable, .resizable],
                          backing: .buffered, defer: false)
    window.setFrame(frame, display: true)
    window.title = names[index]
    window.animationBehavior = .documentWindow
    window.collectionBehavior = [.fullScreenPrimary]
    window.backgroundColor = [.windowBackgroundColor, .lightGray, .systemTeal, .white, .systemYellow][index]
    window.isReleasedWhenClosed = false
    window.makeKeyAndOrderFront(nil)
    windows.append(window)
}
app.activate(ignoringOtherApps: true)
var timebase = mach_timebase_info_data_t()
mach_timebase_info(&timebase)
func monotonicNs() -> UInt64 {
    let ticks = mach_absolute_time()
    let denom = UInt64(max(timebase.denom, 1))
    return (ticks / denom) * UInt64(timebase.numer) + ((ticks % denom) * UInt64(timebase.numer)) / denom
}
var start: UInt64 = 0
var observers: [NSObjectProtocol] = []
for window in windows.suffix(2) {
    for name in [NSWindow.willEnterFullScreenNotification, NSWindow.willExitFullScreenNotification,
                 NSWindow.didEnterFullScreenNotification, NSWindow.didExitFullScreenNotification] {
        observers.append(NotificationCenter.default.addObserver(forName: name, object: window, queue: .main) { event in
            let now = monotonicNs()
            if name == NSWindow.willEnterFullScreenNotification || name == NSWindow.willExitFullScreenNotification {
                start = now
                return
            }
            let enter = name == NSWindow.didEnterFullScreenNotification
            let elapsed = String(format: "%.1f", Double(now - start) / 1e6)
            print("Native transition \(window.title) fullscreen=\(enter) elapsed_ms=\(elapsed) end_ns=\(now)")
            fflush(stdout)
            if enter {
                DispatchQueue.main.asyncAfter(deadline: .now() + (window == windows[4] ? 0.09 : 0.02)) {
                    window.toggleFullScreen(nil)
                }
            } else if window == windows[4] {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) {
                    window.close()
                    windows[3].makeKeyAndOrderFront(nil)
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.8) { windows[3].toggleFullScreen(nil) }
                }
            } else {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.65) {
                    print("AppKit control completed")
                    exit(0)
                }
            }
        })
    }
}
print("AppKit control ready")
fflush(stdout)
DispatchQueue.main.asyncAfter(deadline: .now() + 2) { windows[4].toggleFullScreen(nil) }
app.run()
