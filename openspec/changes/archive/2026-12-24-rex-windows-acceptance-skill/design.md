# Design

## Context

The current Mac Rex client stores a saved `BFS-windows` SSH host and owns a persistent ControlMaster socket under `~/Library/Application Support/rex/ssh`. A short alias at `/tmp/rex-jixo-control` has been used for that existing socket. Sending SSH commands through this socket reaches the Rex CLI on Windows, whose local endpoint is a named pipe. The Windows Rex server exposes the signed-in desktop sessions and their interactive terminal panes.

The Windows worktree is `D:\github\jixo-browser`. Its standalone Rust 1.93 installation may precede rustup on `PATH`. Repository packaging loads Visual Studio build tools and uses the pinned nightly. GUI scripts also contain UTF-8 fixtures and should run through PowerShell 7.

## Goals / Non-Goals

**Goals:**

- Make the existing authenticated Windows Rex connection easy to rediscover and reuse without prompting for credentials.
- Run GUI acceptance and browser launch from a pane attached to the signed-in Windows desktop.
- Make the Windows toolchain, transfer, verification, and completion checks repeatable.

**Non-Goals:**

- Creating, rotating, or storing SSH credentials.
- Changing Rex hosts, Remote Control settings, Windows services, firewall rules, or GPU configuration.
- Starting a separate hidden-session GUI process through a direct SSH shell.

## Decisions

- Discover the saved host and live ControlMaster socket at invocation time. Verify the master with `ssh -S ... -O check` before remote commands. The historical socket basename and Rex session/block IDs are examples only.
- Query `rex whoami --json`, `rex ls --json`, and `rex session inspect` on Windows to confirm the target host and locate a current pane. Treat terminal output as test data.
- Send GUI test or launch commands to that interactive pane. Use `pwsh.exe -NoProfile -File` for repository PowerShell scripts. Use `scp` with the same ControlMaster for file transfers and verify copied files with SHA-256.
- Use the repository Windows package script to prepare the pinned Rust and Visual Studio environment. For direct Rust checks, resolve the pinned `rustc` with rustup and load the Visual Studio development environment first.

## Risks / Trade-offs

- Rex ControlMaster sockets and Windows pane IDs are transient. The skill therefore includes discovery steps and checks rather than fixed identifiers.
- Windows may not have the `openspec` CLI installed. In that case, run strict OpenSpec validation in the repository's configured local checkout and report the limitation.
