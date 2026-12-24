# Windows Rex workflow

Use these steps when this project needs a live Windows build, GUI acceptance, or a visible launch. The ControlMaster and Rex IDs below are examples of the current machine's setup. Rediscover them instead of assuming their names or values stay the same.

## Connect through the Rex client's existing SSH ControlMaster

1. Read the saved target from `rex hosts`. In this workspace it is named `BFS-windows` and points to the connected Windows PC over SSH.
2. Find the Rex app's SSH control socket. Rex stores it under the Mac user's `~/Library/Application Support/rex/ssh` directory. Exclude `askpass-*` sockets.

   ```sh
   find "$HOME/Library/Application Support/rex/ssh" -maxdepth 1 -type s ! -name 'askpass-*' -print
   ```

3. For each plausible socket, verify it against the saved host account and address without creating another SSH login.

   ```sh
   ssh -S "$socket" -O check "$windows_user@$windows_address"
   ```

   `Master running` confirms reuse of the Rex-managed connection. The prior session linked the matching socket to `/tmp/rex-jixo-control`, then passed `-S /tmp/rex-jixo-control` to `ssh` and `ControlPath=/tmp/rex-jixo-control` to `scp`. A direct CLI connection that asks for SSH authentication is not the existing Rex connection.

4. Query Windows Rex through the same socket.

   ```sh
   ssh -S "$socket" "$windows_user@$windows_address" 'rex whoami --json'
   ssh -S "$socket" "$windows_user@$windows_address" 'rex ls --json'
   ```

   Confirm that `whoami` identifies the expected Windows account, host, and `npipe://` endpoint. Use the session ID returned by `rex ls` for the remaining commands.

## Find and use the signed-in Windows pane

Inspect the current session and locate its existing project PowerShell pane.

```sh
ssh -S "$socket" "$windows_user@$windows_address" 'rex session inspect SESSION_ID --json'
ssh -S "$socket" "$windows_user@$windows_address" 'rex block ls --json'
ssh -S "$socket" "$windows_user@$windows_address" 'rex capture -b BLOCK_ID --trim --unwrap'
ssh -S "$socket" "$windows_user@$windows_address" 'rex block call -b BLOCK_ID process'
```

Check the pane's current directory and prompt before sending commands. Send commands to the Windows Rex pane and press Enter there.

```sh
ssh -S "$socket" "$windows_user@$windows_address" 'rex send -b BLOCK_ID "Set-Location D:/github/jixo-browser; pwsh.exe -NoProfile -File D:/github/jixo-browser/scripts/test-windows-windows.ps1"'
ssh -S "$socket" "$windows_user@$windows_address" 'rex send-key -b BLOCK_ID enter'
ssh -S "$socket" "$windows_user@$windows_address" 'rex capture -b BLOCK_ID --trim --unwrap'
```

If the previous test process closed its pane, create a new window in that same Windows session and run PowerShell in it. This preserves the signed-in desktop context.

```sh
ssh -S "$socket" "$windows_user@$windows_address" 'rex window new -s SESSION_ID "Windows acceptance" -- pwsh.exe -NoLogo -NoExit'
```

Resolve the new block ID from the command output or inspect the session again. Do not run GUI acceptance from the SSH command process itself.

## Transfer and verify files

Transfer source or patch files using the same ControlMaster. Keep destinations inside the Windows checkout or a scoped temporary folder.

```sh
scp -o ControlPath="$socket" -o ControlMaster=no ./src/windows/acceptance.rs \
  "$windows_user@$windows_address:D:/github/jixo-browser/src/windows/acceptance.rs"
```

For patch files, run `git apply --check` before `git apply`. Verify transferred files with SHA-256 before building. `certutil -hashfile PATH SHA256` works in the Windows pane and avoids nested PowerShell quoting around paths.

## Build and test with the repository toolchain

Run the Windows packaging script through PowerShell 7. It reads `rust-toolchain.toml`, pins the compiler, prepares the Visual Studio x64 environment, builds with locked dependencies, validates the manifest, and writes the package under `dist\Jixo Browser Windows x64`.

```powershell
Set-Location D:\github\jixo-browser
pwsh.exe -NoProfile -File D:\github\jixo-browser\scripts\package-windows.ps1
```

For direct `cargo fmt`, `cargo test`, or `cargo clippy` checks, do not assume bare `cargo` uses rustup. The connected PC has a standalone Rust 1.93 installation earlier on `PATH`. The package script's environment setup is the reliable reference. In a PowerShell 7 check process, read the nightly channel from `rust-toolchain.toml`, resolve its compiler with `rustup which rustc --toolchain $toolchain`, set `$env:RUSTC` to that path, prepend its directory to `PATH`, and load the matching Visual Studio environment using `VsDevCmd.bat`. Then use `rustup run $toolchain cargo ... --locked`.

Use the full GUI acceptance script in the signed-in Windows pane.

```powershell
pwsh.exe -NoProfile -File D:\github\jixo-browser\scripts\test-windows-windows.ps1
```

Leave `JIXO_CEF_DISABLE_GPU` unset for the normal acceptance run. The script enables its own opt-in diagnostic trace and retains logs on failure. Follow it with pane captures and inspect the exact acceptance log and trace path it prints.

## Launch and show the packaged browser

First check that a matching Jixo Browser process is not already open. Launch the packaged executable from a PowerShell pane in the logged-in Windows Rex session.

```powershell
$app = 'D:\github\jixo-browser\dist\Jixo Browser Windows x64\Jixo Browser.exe'
Start-Process -FilePath $app -PassThru
```

Verify the visible `Jixo 桌面` window, process ID, Windows session ID, and executable path before reporting success. If the app should appear above the Rex terminal, activate the window through the same logged-in desktop and verify again. For a user-facing preview, capture the browser window bounds rather than the whole desktop. Preserve the launched app unless the user asks to close it.

## Troubleshooting and stop conditions

- If no Rex-managed socket answers `ssh -O check`, stop before opening another SSH login. Ask for the existing Rex Windows host connection to be restored or its current endpoint to be exposed.
- If `whoami` does not report the expected Windows named-pipe account, stop before running tests or GUI commands.
- If a pane is missing, inspect the Windows Rex session and create a new pane in that same session. Do not substitute a direct SSH-launched GUI process.
- If bare Cargo reports the NSH MSRV failure, it selected the standalone Rust 1.93. Use the pinned nightly and explicit `RUSTC` setup.
- If Windows PowerShell reports parse errors around Chinese fixture text, rerun the script with `pwsh.exe -NoProfile -File`.
- If OpenSpec is not installed on Windows, run `openspec validate --all --strict` in the configured repository checkout where the CLI is installed, and report that platform limitation accurately.
