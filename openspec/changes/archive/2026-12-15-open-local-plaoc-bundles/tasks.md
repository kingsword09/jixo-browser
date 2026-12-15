## 1. Web bundle loading

- [x] 1.1 Read the selected manifest and verify archive boundaries, byte count and SHA-256 before loading.
- [x] 1.2 Expose only the usr/www tree with correct response types at a module HTTPS origin.
- [x] 1.3 Launch in a dedicated module profile from the Rust host.

## 2. Mac acceptance

- [x] 2.1 Test an actual DEFLATE archive, invalid inputs, storage, binary resources and worker behavior.
- [x] 2.2 Run the complete current product regression suite and document the limits.
