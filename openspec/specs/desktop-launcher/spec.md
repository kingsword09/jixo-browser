# desktop-launcher Specification

## Purpose

Provide an application desktop with a local launcher and running taskbar.

## Requirements

### Requirement: Launch the application desktop

The host SHALL start ordinary interactive sessions on Desk and keep explicit web URL entry points usable.

#### Scenario: Start the desktop

- **WHEN** the user starts the product without a URL
- **THEN** the desktop displays the browser, install manager and verified applications available in this profile

#### Scenario: Find an application

- **WHEN** the user searches by name or module ID
- **THEN** only matching application icons remain in the launcher and the query stays local

### Requirement: Switch running applications

The taskbar SHALL reflect actual running applications and follow changes in the catalogue.

#### Scenario: Restore a window

- **WHEN** a user launches an already running application from Desk
- **THEN** its existing window returns to the foreground with its original document intact

#### Scenario: Update the application list

- **WHEN** the user completes installation or removal in the manager
- **THEN** the desktop updates its application icons without restarting the host

#### Scenario: Close an application

- **WHEN** a user closes one application window
- **THEN** its running indication disappears and other application windows remain usable

### Requirement: Switch applications above Desk

The macOS desktop SHALL provide an independent native taskbar when Desk and an application are open on the ordinary desktop.

#### Scenario: Open Desk with no running applications

- **WHEN** Desk is the only open window
- **THEN** the launcher presents each application once in the searchable grid and reserves no space for a bottom Dock

#### Scenario: Launch an application from the grid

- **WHEN** the user opens an application from Desk
- **THEN** a single native panel provides running application controls and Desk has no duplicate web taskbar

#### Scenario: Switch without opening Desk

- **WHEN** a user chooses a running application on the floating bar
- **THEN** the original surface comes forward and keeps its document and keyboard focus

#### Scenario: Move the panel

- **WHEN** the user finishes dragging the floating taskbar
- **THEN** it settles inside the work area on the nearer edge and suppresses optional movement animation when reduced motion is requested

#### Scenario: Enter a fullscreen Space

- **WHEN** an application enters fullscreen
- **THEN** the floating taskbar stays out of the fullscreen content and returns when the application exits fullscreen

### Requirement: Temporarily show the desktop

A taskbar desktop command SHALL hide eligible windows and offer restoration of the same live workspace.

#### Scenario: Restore earlier windows

- **WHEN** the user invokes show desktop and then restores the workspace
- **THEN** the original visible applications return with their documents intact, and previously minimized or since closed applications stay out of the restored set

#### Scenario: Close Desk while showing the desktop

- **WHEN** the user closes Desk while its taskbar has temporarily hidden windows
- **THEN** the surviving hidden windows return and the taskbar closes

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

### Requirement: Native macOS titlebar controls
Native macOS close, minimize, and zoom controls SHALL retain their native circular geometry, size, spacing, and actions. An application-settings accessory SHALL remain clear of the native traffic-light control group.

#### Scenario: Preserve native macOS traffic-light controls
- **WHEN** a transparent application titlebar includes the application-settings accessory
- **THEN** the close, minimize, and zoom controls remain circular, keep their native spacing and actions, and do not overlap the accessory

### Requirement: Full-color desktop titlebar artwork
Browser and installation manager settings buttons SHALL display the corresponding embedded product artwork on both desktop hosts. Native macOS settings buttons SHALL preserve image proportions and original colors for built-in and packaged application icons.

#### Scenario: Open a built-in application on a white page
- **WHEN** the browser or installation manager opens without a packaged icon
- **THEN** its titlebar settings button displays the corresponding bundled SVG in color

#### Scenario: Open an installed application
- **WHEN** the application provides a supported, decodable icon in its verified bundle
- **THEN** its macOS settings button fits the entire image within the titlebar while preserving its colors and aspect ratio

### Requirement: Explain floating taskbar controls
The macOS floating taskbar SHALL display contextual hover labels as readable, opaque tooltips beside their controls within the screen work area.

#### Scenario: Explain an application item
- **WHEN** the pointer rests on a running-app, drag-grip or desktop-action control
- **THEN** its explanatory label appears beside the control and disappears when the pointer leaves

#### Scenario: Keep the tooltip by the taskbar
- **WHEN** the taskbar is docked against the right edge of the screen
- **THEN** the tooltip opens to the left of its control without crossing the screen edge
