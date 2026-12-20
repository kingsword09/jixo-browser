# desktop-startup-diagnostics Specification

## Purpose

Define opt-in, privacy-safe startup traces and reliable native input geometry checks for diagnosing and preventing desktop CEF first-render failures.

## Requirements

### Requirement: Use current taskbar geometry for native hit testing

The Windows host SHALL use NSH-reported control geometry for automated native pointer input only when it matches the current client viewport. Partially updated or clipped controls SHALL NOT be used as pointer targets.

#### Scenario: Expand the taskbar after closing an application

- **WHEN** the native taskbar resizes before the corresponding asynchronous NSH layout finishes
- **THEN** pointer acceptance SHALL wait for matching viewport and footer geometry and SHALL press the rendered Desk control rather than an obsolete screen position

### Requirement: Keep the Windows CEF external pump live between callbacks

The Windows host SHALL schedule another CEF UI-thread work turn within the shared pump's maximum 33ms delay after an idle work turn, even when CEF does not issue another scheduling callback. Earlier CEF-requested timers and immediate work SHALL take precedence. Stopping the pump SHALL cancel the fallback and prevent it from rearming.

#### Scenario: Finish startup without another CEF scheduling callback

- **WHEN** a Windows CEF work turn finishes without a deferred CEF schedule
- **THEN** the host SHALL arm the maximum-delay fallback timer and continue servicing UI tasks and first-page resource requests

#### Scenario: Supersede or cancel fallback work

- **WHEN** an earlier CEF timer, immediate task, or shutdown supersedes a fallback timer
- **THEN** the pump SHALL honour the earlier work without synchronous reentry and SHALL leave no active fallback after shutdown

### Requirement: Collect opt-in desktop startup evidence

Desktop CEF hosts SHALL support an explicitly enabled structured startup trace in the selected profile directory. The trace SHALL identify process, thread, elapsed time, and event order across CEF startup, resource delivery, page loading, UI task execution, and native viewport placement. High-frequency pump and paint events SHALL be sampled.

#### Scenario: Diagnose a Windows first-window white screen

- **WHEN** the Windows host launches in a fresh profile with `FDE2E_STARTUP_TRACE=1`
- **THEN** its trace SHALL distinguish CEF initialization and shell creation, posted and executed UI tasks, message-pump work, main-frame loading outcomes, local resource response status and length, and native placement and paint dispatch

#### Scenario: Compare the working macOS resource pipeline

- **WHEN** the macOS host launches with startup tracing enabled
- **THEN** it SHALL use the same shared CEF resource trace format without changing normal run-loop behavior

### Requirement: Preserve profile boundaries and normal startup behavior

Diagnostics SHALL be disabled by default and SHALL NOT expose debugging ports, request or document bodies, URL credentials, URL query strings, or fragments. Trace writing failures SHALL NOT prevent browser startup.

#### Scenario: Launch without tracing

- **WHEN** the trace environment switch is absent
- **THEN** the host SHALL NOT create a startup trace or change navigation, local response content, native layout, or message-pump behavior for diagnostic purposes

#### Scenario: Trace a URL with sensitive components

- **WHEN** a request or frame URL contains credentials, a query, or a fragment
- **THEN** the trace SHALL omit those components and SHALL NOT write a local filesystem URL or resource body
