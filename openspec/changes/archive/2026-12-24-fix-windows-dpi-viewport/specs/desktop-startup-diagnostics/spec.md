## ADDED Requirements

### Requirement: Keep Windows native viewport units consistent

The Windows host SHALL establish an effective Per-Monitor V2 DPI context on the UI thread before creating any NSH or CEF HWND. It SHALL convert physical client rectangles to logical shell points exactly once using the active NSH placement scale, and SHALL size the CEF child HWND in physical pixels.

#### Scenario: Start on a 125-DPI display

- **WHEN** a Windows surface is created on a display with a 1.25 pixels-per-point scale
- **THEN** the shell layout SHALL use the client size divided by 1.25 and the CEF child HWND SHALL use the unconverted native client rectangle

#### Scenario: Trace native viewport units

- **WHEN** `JIXO_STARTUP_TRACE=1` is enabled
- **THEN** the trace SHALL record the DPI initialization result, active placement scale, native container size, and native CEF child size for viewport placement

### Requirement: Declare Windows Per-Monitor V2 awareness in the packaged bootstrap

The Windows package SHALL embed a Per-Monitor V2 DPI-awareness declaration in its bootstrap executable manifest so Windows establishes the context before CEF or host code runs. The Rust host SHALL also set and inspect the UI thread context before creating HWNDs.

#### Scenario: Start the packaged browser on a 125% display

- **WHEN** the renamed Windows bootstrap starts on a 125% display
- **THEN** the NSH host and CEF browser windows SHALL be created on a Per-Monitor V2-aware UI thread

### Requirement: Retain native window evidence for failed Windows snap acceptance

Windows acceptance SHALL wait until the target HWND or a child is the foreground root before sending Win+Left. Around the check it SHALL record target and foreground HWNDs, visibility, minimized and maximized state, native styles, physical bounds, and NSH/CEF viewport geometry. If activation or the expected snap times out, it SHALL fail and retain the final sample.

#### Scenario: Diagnose an unsuccessful native snap

- **WHEN** Windows acceptance requests activation and sends Win+Left but the target rectangle does not match the expected left-half work-area bounds
- **THEN** the retained acceptance log SHALL show the foreground and target HWNDs and their observed state and geometry before and after the chord

#### Scenario: Wait for the snap target to receive foreground activation

- **WHEN** Windows acceptance requests activation while another window is still foreground
- **THEN** it SHALL wait for the target HWND or one of its children to become the foreground root before sending Win+Left, and report the observed HWND state if activation times out

#### Scenario: Snap a window narrower than half the work area

- **WHEN** the native window is narrower than half the monitor work area before Win+Left
- **THEN** acceptance SHALL pass when its final rectangle matches the left-half work-area bounds, even if its width increased
