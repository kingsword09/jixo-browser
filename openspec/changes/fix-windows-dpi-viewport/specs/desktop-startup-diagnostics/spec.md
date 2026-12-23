## ADDED Requirements

### Requirement: Keep Windows native viewport units consistent

The Windows host SHALL establish per-monitor DPI awareness before creating any host or CEF window. It SHALL convert physical client rectangles to logical shell points exactly once using the active NSH placement scale, and SHALL size the CEF child HWND in physical pixels.

#### Scenario: Start on a 125-DPI display

- **WHEN** a Windows surface is created on a display with a 1.25 pixels-per-point scale
- **THEN** the shell layout SHALL use the client size divided by 1.25 and the CEF child HWND SHALL use the unconverted native client rectangle

#### Scenario: Trace native viewport units

- **WHEN** `JIXO_STARTUP_TRACE=1` is enabled
- **THEN** the trace SHALL record the DPI initialization result, active placement scale, native container size, and native CEF child size for viewport placement
