## Implementation

Read the dated channel from the existing toolchain manifest, select its exact x86_64-apple-darwin bin directory under RUSTUP_HOME or the default home and scope the PATH adjustment to the packaging process. If it is absent, let an available Rustup resolve the repository pin. Refuse to substitute an unrelated stable compiler. Use the same Cargo for the locked build and target directory query.

## Verification

Start the packaging command from the default login environment without an injected Cargo PATH. Check the toolchain, package signature and binary identity, then run signed application smoke and window flows.

## Verified on Intel macOS 13.7.8

Neither Cargo nor Rustup resolved in the login shell. Running the packaging command directly selected nightly-2026-12-14-x86_64-apple-darwin with Cargo 1.102.0-nightly. The locked build and metadata lookup completed. Deep strict signature verification passed and the main binary SHA-256 remained 2ed373d040276cca679b312e439cd681b22977a8fa315b84051f5b1d170d3a75. Both the renderer smoke test and the signed five-window workflow passed through shutdown. With an empty temporary RUSTUP_HOME and no shim, the script failed before packaging and named the missing pin. No global Rustup or shell files were changed.
