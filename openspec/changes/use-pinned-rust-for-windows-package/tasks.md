# Tasks

## 1. Specify the packaging toolchain

- [x] 1.1 Record the Windows package toolchain requirement and PATH-conflict scenario.
- [x] 1.2 Define use of the repository toolchain declaration for both build and metadata commands.

## 2. Update the Windows packager

- [x] 2.1 Read the toolchain channel from `rust-toolchain.toml`.
- [x] 2.2 Invoke the release build and Cargo metadata through `rustup run` with the pinned channel and compiler.

## 3. Validate

- [x] 3.1 Run `cargo fmt --all --check`.
- [x] 3.2 Run `cargo test --locked`.
- [x] 3.3 Run `cargo clippy --locked --all-targets -- -D warnings`.
- [x] 3.4 Run `openspec validate use-pinned-rust-for-windows-package --strict` and `openspec validate --all --strict`.
- [ ] 3.5 Run the Windows packaging and GUI acceptance scripts on the connected Windows host.
