# browser-navigation Specification

## Purpose

Let desktop users navigate web pages and use multiple independent tabs in a single browser window.

## Requirements

### Requirement: Maintain a bottom tab strip

The browser SHALL show a bottom strip with the selected tab, new-tab, tab selection and navigation controls. A newly requested tab SHALL appear immediately after the current tab and become selected.

#### Scenario: Change active tab

- **WHEN** the user switches to a previously opened tab
- **THEN** its existing browser document and navigation history SHALL remain accessible

#### Scenario: Close the final page

- **WHEN** the user closes the last web page without closing the window
- **THEN** a new home page SHALL be selected

### Requirement: Navigate with the address editor

Selecting the active tab SHALL open the address editor. The editor SHALL accept HTTP and HTTPS addresses, resolve bare domains with HTTPS and encode ordinary keywords for search.

#### Scenario: Move through session history

- **WHEN** a user submits a second address and invokes Back, Forward and Reload
- **THEN** the selected CEF browser SHALL return to the first document, revisit the second and reload it respectively

#### Scenario: Keep unsupported protocols out of external search

- **WHEN** the user enters a DWeb deep link or an unsupported URL scheme
- **THEN** its contents SHALL NOT be submitted to an external search service

### Requirement: Retain popup pages in tabs

The application SHALL attach ordinary CEF popup pages to the tab strip.

#### Scenario: Web page creates a popup

- **WHEN** CEF creates a popup for an ordinary web page
- **THEN** the new view SHALL open as a selected tab in the current window

### Requirement: Support native macOS window controls

The desktop browser SHALL expose the standard macOS window controls and adapt its content area to window size changes while retaining the bottom tab strip.

#### Scenario: Resize and restore

- **WHEN** the window is resized below its initial width and then restored
- **THEN** the browser content and tab strip SHALL follow the available window width

#### Scenario: Close the application with multiple pages

- **WHEN** the application closes with more than one browser tab
- **THEN** all browser views SHALL be released before CEF shutdown completes
