## ADDED Requirements

### Requirement: Support native macOS window controls

The desktop browser SHALL expose the standard macOS window controls and adapt its content area to window size changes while retaining the bottom tab strip.

#### Scenario: Resize and restore

- **WHEN** the window is resized below its initial width and then restored
- **THEN** the browser content and tab strip SHALL follow the available window width

#### Scenario: Close the application with multiple pages

- **WHEN** the application closes with more than one browser tab
- **THEN** all browser views SHALL be released before CEF shutdown completes
