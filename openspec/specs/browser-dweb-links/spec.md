# browser-dweb-links Specification

## Purpose

Implement the web.browser.dweb search and openinbrowser entry points in the Rust browser.

## Requirements

### Requirement: Dispatch browser links by target

The browser SHALL decode the request once, resolve a web destination and dispatch search to the current page and openinbrowser to its requested target, defaulting to a new page.

#### Scenario: Click an openinbrowser link

- **WHEN** a user activates a link to a valid HTTP destination in the selected main frame
- **THEN** the browser opens the destination in the same profile and retains the originating page for the default target

#### Scenario: Dispatch a search route

- **WHEN** the user supplies a URL or search phrase through the search route
- **THEN** the browser resolves it in the current tab with the selected profile's search provider

### Requirement: Restrict ordinary page dispatch

A web page SHALL NOT be able to dispatch browser commands from a subframe, redirect or navigation without a user gesture.

#### Scenario: Non-interactive attempt

- **WHEN** page script invokes a DWeb link without a user action
- **THEN** the shell opens no additional page and launches no external application
