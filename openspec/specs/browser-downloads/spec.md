# browser-downloads Specification

## Purpose

Allow the user to download web content through CEF and review transfers in the browser.

## Requirements

### Requirement: Handle web attachments

The browser SHALL offer a save dialog for ordinary web downloads and track CEF progress until a transfer completes, is canceled or is interrupted.

#### Scenario: Complete an attachment download

- **WHEN** the user accepts a download and the server finishes sending it
- **THEN** the destination SHALL contain the response bytes and the record SHALL report the received size

### Requirement: Manage transfers from the downloads page

The browser SHALL expose a downloads page from the home shortcuts and allow pause, resume and cancel for active transfers.

#### Scenario: Remove a transfer record

- **WHEN** the user removes a finished record
- **THEN** the record SHALL disappear from the list and its file SHALL remain on disk

#### Scenario: Reopen after a transfer is interrupted

- **WHEN** the application opens a profile containing an unfinished transfer without a live CEF callback
- **THEN** the page SHALL mark the transfer as interrupted
