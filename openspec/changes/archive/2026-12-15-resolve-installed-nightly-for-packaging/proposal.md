## Why

On the Intel Mac, the default Cargo symlink stopped resolving during acceptance. The exact pinned nightly and its shared object store remained installed. A direct invocation of the documented packaging command must still work in this environment.

## What Changes

- Resolve the channel in rust-toolchain.toml for Intel packaging.
- Prefer the matching installed toolchain and retain the ordinary Rustup path when needed.
- Keep shared storage and the user's global configuration unchanged.

## Capabilities

### Modified Capabilities

- `macos-cef-host` gains the packaging toolchain fallback.

## Impact

Only the packaging environment and build instructions are affected.
