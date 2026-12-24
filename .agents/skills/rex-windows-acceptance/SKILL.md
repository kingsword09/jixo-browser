---
name: rex-windows-acceptance
description: Use the existing Rex-managed Windows connection to build, test, launch, or inspect this repository on its signed-in desktop.
---

# Rex Windows acceptance

Use this skill when a task needs the Windows checkout at `D:\github\jixo-browser`, a Windows build, GUI acceptance, or a visible browser launch.

## Required operating shape

- Reuse the SSH ControlMaster that the signed-in Mac Rex client already opened for the saved `BFS-windows` host. The ordinary agent shell may not have that app's SSH authentication context. A failed standalone `rex -S BFS-windows` or `ssh` login is not a reason to request a password or open a second login.
- Verify that the ControlMaster is alive, then run the remote Rex CLI over it. On Windows, that CLI reaches the existing user's local Rex server through its named pipe.
- Run GUI acceptance and browser launches from a pane in the Windows Rex session attached to the signed-in desktop. Do not start the GUI from a generic SSH command, since it can target a different desktop session.
- Discover the Windows session and pane IDs for each invocation. They change over time.
- Use PowerShell 7 for repository scripts that contain UTF-8 fixture text. Keep the normal GPU setting unless the user explicitly requests a graphics comparison.
- Read [the Windows Rex workflow](references/windows-workflow.md) before connecting, transferring files, preparing the toolchain, or collecting screenshots.

## Completion report

Report the Windows host identity, the interactive session/pane used, package and test commands, GUI acceptance outcome, and any check unavailable on Windows. Say whether the Windows worktree is clean or retains local changes. Never claim a live Windows result from a hidden SSH session or from a different checkout.
