# Tasks

## 1. Document the existing connection workflow

- [x] 1.1 Add a project-local skill describing ControlMaster discovery, Windows Rex identity and session discovery, interactive pane use, file transfer, and toolchain handling.
- [x] 1.2 Include safe launch, acceptance, screenshot, and completion checks without storing transient credentials or IDs.

## 2. Validate the skill and change

- [x] 2.1 Scaffold the project skill with `npx skills init`, then run the skill validator and inspect the entrypoint and reference.
- [x] 2.2 Run `openspec validate rex-windows-acceptance-skill --strict` and `openspec validate --all --strict`.
