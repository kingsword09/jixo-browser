# product-branding Specification

## Purpose

This specification defines the Jixo product labels used on browser-owned desktop surfaces while preserving DWeb protocol and module terminology.

## Requirements

### Requirement: Use Jixo branding on product-owned desktop surfaces

The browser's own home page and native browser surface SHALL use the name `Jixo Browser`. The desktop shell SHALL display `Jixo` in its masthead and use `Jixo 桌面` as its page and native window title. The floating taskbar SHALL use `Jixo 任务栏` as its native title.

#### Scenario: Open the browser home page

- **WHEN** the browser home page is loaded in a normal or private profile
- **THEN** its visible heading and browser-owned page/window title SHALL be `Jixo Browser`

#### Scenario: Open the desktop shell

- **WHEN** the Desk surface is shown
- **THEN** its masthead SHALL read `Jixo` and its page and native window titles SHALL be `Jixo 桌面`

#### Scenario: Show the floating taskbar

- **WHEN** the taskbar surface is created on macOS or Windows
- **THEN** its native title SHALL be `Jixo 任务栏`
