# Proposal

## Why

The Rust port needs a reproducible macOS x64 browser process and a packaged renderer before its desktop and DWeb APIs can be implemented and compared with the upstream application.

## What Changes

- Package official CEF 156.0.35 in a Rust macOS x64 application with Rust subprocess helpers.
- Pin Rust nightly and enable Cargo shared object storage.
- Verify a sandboxed renderer with a deterministic local webpage and verify orderly application shutdown.

## Capabilities

### New Capabilities

- `macos-cef-host` establishes the Intel macOS desktop browser host and its build and runtime checks.

### Modified Capabilities

## Impact

The change adds the first Rust package, macOS bundler and executable runtime acceptance check. The reference product is `next/kmp` at `c3ea988e886b1944ade56017cb9bfc6a48862033`.
