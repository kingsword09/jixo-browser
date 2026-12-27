## MODIFIED Requirements

### Requirement: Transparent application titlebars
Every native CEF surface SHALL draw its content through a transparent AppKit titlebar. A Browser, JMM or PLAOC surface SHALL expose its application icon as an accessible titlebar settings button. When a PLAOC application's verified package declares a supported local icon, both desktop platforms SHALL display that icon on its owning application surface. Applications without a usable packaged icon SHALL retain a visible, name-derived fallback.

#### Scenario: Open application settings
- **WHEN** the user activates the application icon in an application's titlebar
- **THEN** the host opens settings for that application and keeps the module identity bound to the originating native window

#### Scenario: Display a packaged DWeb application icon
- **WHEN** a PLAOC manifest declares a supported icon file contained in the verified application bundle
- **THEN** macOS and Windows display that packaged icon on the application's native titlebar settings button

#### Scenario: Fall back when a package has no usable icon
- **WHEN** an application has no supported packaged icon or its declared icon cannot be resolved from the verified bundle
- **THEN** the titlebar displays a visible fallback derived from the application name and preserves the settings action

#### Scenario: Reject active or external SVG icon content
- **WHEN** a packaged SVG icon contains external resource references, scripting, embedded documents, style sheets, or entity declarations
- **THEN** the host ignores that SVG and displays the application's name-derived fallback
