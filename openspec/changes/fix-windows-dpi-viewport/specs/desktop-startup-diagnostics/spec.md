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
