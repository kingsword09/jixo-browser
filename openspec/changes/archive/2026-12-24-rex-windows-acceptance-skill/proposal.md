# Proposal

## Why

Windows GUI acceptance previously depended on remembering how this workstation's Rex client exposes its existing Windows connection. A direct `rex -S BFS-windows` call can fail in an agent shell because the interactive Rex app owns the already-authenticated SSH ControlMaster. Reopening SSH authentication is unnecessary, and starting the GUI from a generic SSH process can target the wrong Windows desktop.

## What Changes

- Add a project-local Codex skill at `.agents/skills/rex-windows-acceptance` that documents how to reuse the existing Rex-managed SSH ControlMaster, query the Windows Rex server, find its interactive session and pane, and run builds, GUI acceptance, or launch checks in that desktop session.
- Document the pinned Rust and PowerShell requirements, safe file transfer and hash verification, and result collection.
- Keep credentials, socket instance names, session IDs, and pane IDs out of the skill so each invocation discovers the live values.

## Capabilities

This is a project-local workflow document. It does not add or modify product capabilities, so this change sets `skip_specs: true` in `.openspec.yaml`.

## Impact

- Adds `.agents/skills/rex-windows-acceptance/SKILL.md`, a focused reference, and Codex UI metadata.
- No application code, platform behavior, credentials, SSH configuration, or Rex server configuration changes.
