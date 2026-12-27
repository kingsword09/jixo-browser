# Proposal

## Why

The transparent macOS titlebar currently adds an application-settings accessory at the leading edge beside the system traffic-light controls. Users report that the red, yellow, and green controls look distorted. The native controls need their standard circular geometry and spacing preserved while the application settings button remains accessible.

## What Changes

- Keep the native traffic-light controls at AppKit-provided size and spacing.
- Place the application-settings accessory away from the native traffic-light group.
- Extend macOS window acceptance to verify traffic-light geometry and settings-button availability.

## Capabilities

### New Capabilities

### Modified Capabilities
- desktop-launcher: transparent titlebars preserve native macOS traffic-light geometry and keep application settings controls clear of the traffic-light group.

## Impact

- src/mac/shell/windows.rs and src/mac/shell/acceptance/windows.rs
- openspec/specs/desktop-launcher/spec.md
