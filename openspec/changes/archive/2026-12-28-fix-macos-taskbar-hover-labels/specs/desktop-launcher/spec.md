## ADDED Requirements

### Requirement: Explain floating taskbar controls
The macOS floating taskbar SHALL display contextual hover labels as readable, opaque tooltips beside their controls within the screen work area.

#### Scenario: Explain an application item
- **WHEN** the pointer rests on a running-app, drag-grip or desktop-action control
- **THEN** its explanatory label appears beside the control and disappears when the pointer leaves

#### Scenario: Keep the tooltip by the taskbar
- **WHEN** the taskbar is docked against the right edge of the screen
- **THEN** the tooltip opens to the left of its control without crossing the screen edge
