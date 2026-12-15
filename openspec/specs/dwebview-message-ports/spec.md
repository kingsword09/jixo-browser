# dwebview-message-ports Specification

## Purpose

Exchange text, binary payloads and transferable MessagePorts between the Rust host and a DWeb document.

## Requirements

### Requirement: Exchange web messages with Rust

A DWebView SHALL allow its host to create a channel, transfer a port to the main document and exchange strings, bytes and additional ports.

#### Scenario: Reply using a nested channel

- **WHEN** the host transfers a port and the document returns a second port in a message
- **THEN** both parties can exchange binary and text payloads over the nested channel without changing the bytes or message order

### Requirement: Scope and retire handles

A handle SHALL be valid only in its owning view and document until closed or transferred.

#### Scenario: Use a retired handle

- **WHEN** the caller uses a handle after transfer, closure or a document replacement
- **THEN** the operation fails and cannot send a message to another document
