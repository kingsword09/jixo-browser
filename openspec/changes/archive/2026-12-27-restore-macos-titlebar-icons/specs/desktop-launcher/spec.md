## ADDED Requirements

### Requirement: Full-color desktop titlebar artwork
Browser and installation manager settings buttons SHALL display the corresponding embedded product artwork on both desktop hosts. Native macOS settings buttons SHALL preserve image proportions and original colors for built-in and packaged application icons.

#### Scenario: Open a built-in application on a white page
- **WHEN** the browser or installation manager opens without a packaged icon
- **THEN** its titlebar settings button displays the corresponding bundled SVG in color

#### Scenario: Open an installed application
- **WHEN** the application provides a supported, decodable icon in its verified bundle
- **THEN** its macOS settings button fits the entire image within the titlebar while preserving its colors and aspect ratio
