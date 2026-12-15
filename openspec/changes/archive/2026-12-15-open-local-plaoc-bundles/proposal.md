## Why

The PLAOC toolchain emits a JMM manifest, a size and digest checked ZIP, and a usr/www web tree. The Rust browser needs to run those web assets on a module origin and in a module profile before integrating the full installation service and JavaScript process runtime.

## What Changes

- Accept a local PLAOC metadata.json and verify the neighboring archive's size and hash.
- Serve the verified static web tree as an isolated HTTPS origin, including scripts and workers.
- Add a disposable Intel Mac test covering a real compressed bundle, origin, web storage, resource isolation and launch failures.

## Capabilities

### New Capabilities

- `plaoc-web-bundles` covers local static bundle verification and web view launch.

## Impact

Adds the Rust ZIP reader and a local launch argument. This change intentionally does not install the package, execute its server JavaScript or infer publisher identity from its checksum.
