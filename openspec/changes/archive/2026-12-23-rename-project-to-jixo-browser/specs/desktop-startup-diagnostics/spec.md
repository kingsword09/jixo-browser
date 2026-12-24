## MODIFIED Requirements

### Requirement: Collect opt-in desktop startup evidence

Desktop CEF hosts SHALL support an explicitly enabled structured startup trace in the selected profile directory. The trace SHALL identify process, thread, elapsed time, and event order across CEF startup, resource delivery, page loading, UI task execution, and native viewport placement. High-frequency pump and paint events SHALL be sampled.

#### Scenario: Diagnose a Windows first-window white screen

- **WHEN** the Windows host launches in a fresh profile with `JIXO_STARTUP_TRACE=1`
- **THEN** its trace SHALL distinguish CEF initialization and shell creation, posted and executed UI tasks, message-pump work, main-frame loading outcomes, local resource response status and length, and native placement and paint dispatch

#### Scenario: Compare the working macOS resource pipeline

- **WHEN** the macOS host launches with startup tracing enabled
- **THEN** it SHALL use the same shared CEF resource trace format without changing normal run-loop behavior
