## ADDED Requirements

### Requirement: Keep Windows native viewport units consistent

The Windows host SHALL establish per-monitor DPI awareness before creating any host or CEF window. It SHALL convert physical client rectangles to logical shell points exactly once using the active NSH placement scale, and SHALL size the CEF child HWND in physical pixels.

#### Scenario: Start on a 125-DPI display

- **WHEN** a Windows surface is created on a display with a 1.25 pixels-per-point scale
- **THEN** the shell layout SHALL use the client size divided by 1.25 and the CEF child HWND SHALL use the unconverted native client rectangle

#### Scenario: Trace native viewport units

- **WHEN** `JIXO_STARTUP_TRACE=1` is enabled
- **THEN** the trace SHALL record the DPI initialization result, active placement scale, native container size, and native CEF child size for viewport placement

### Requirement: Declare Windows Per-Monitor V2 awareness in the packaged bootstrap

The Windows package SHALL embed a Per-Monitor V2 DPI-awareness declaration in its bootstrap executable manifest so Windows establishes the context before CEF or host code runs.

#### Scenario: Start the packaged browser on a 125% display

- **WHEN** the renamed Windows bootstrap starts on a 125% display
- **THEN** Windows SHALL create the NSH host and CEF browser windows in a Per-Monitor V2-aware process
