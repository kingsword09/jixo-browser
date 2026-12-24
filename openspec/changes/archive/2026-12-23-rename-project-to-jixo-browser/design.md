# Design

## Context

The project is a Rust reimplementation of the upstream DWeb browser and is now published and documented as `jixo-browser`. Acceptance evidence, packaging scripts, and user data still carry `fde2e` / `Fde2e Browser` identities. `docs/HANDOFF.md` already defined the rename as a separate change and required an explicit decision on bundle identifier compatibility and legacy data migration.

## Goals

- One product identity across source, build output, packaged application, documentation, diagnostics, and acceptance automation.
- No behavioral change beyond identity strings and paths.
- A reviewable record of which historical material intentionally keeps the old name.

## Non-Goals

- Migrating profiles, CEF storage, browser library databases, Keychain entries, or installed application directories from the former identity.
- Preserving an alias for the former bundle identifier or environment switches.
- Renaming upstream DWeb module IDs such as `web.browser.dweb`, `jmm.browser.dweb`, or `desk.browser.dweb`.
- Changing CEF archives, checksums, Rust toolchain, or build profiles.

## Decisions

### 1. Complete rename with no compatibility layer

The product is at version `0.1.0`, is distributed through local ad-hoc signed packages, and has no upgrade channel that must survive the rename. Keeping the old bundle identifier or env switches would preserve the retired name indefinitely and contradict the requested single identity. Existing `Fde2e Browser` data directories remain untouched on disk but are not read by the renamed application.

### 2. Bundle identifier `com.jixoai.browser`

The macOS host bundle identifier changes from `org.fde2e.browser` to `com.jixoai.browser`. Acceptance fixtures that need a distinct identity use `com.jixoai.motion-control`. The existing NSH surface identifiers under `ai.jixo.browser.*` are already new-brand identifiers and remain unchanged.

### 3. Default data directory follows the product name

The default data directory becomes `~/Library/Application Support/Jixo Browser` on macOS and `%LOCALAPPDATA%\Jixo Browser` on Windows. Because there is no migration, the directory is created fresh on first launch.

### 4. Internal library origin is renamed with the project

The in-engine library origin changes from `https://browser.fde2e.invalid/` to `https://browser.jixo.invalid/`. It is an internal reserved origin used only inside the local resource handler and has no external consumers or persisted history.

### 5. Environment switches move to `JIXO_*`

`FDE2E_CEF_FRAMEWORKS`, `FDE2E_CEF_WINDOWS_LIB_DIR`, `FDE2E_CEF_WINDOWS_BOOTSTRAP`, `FDE2E_CEF_ARCHIVE`, `FDE2E_CEF_DISABLE_GPU`, and `FDE2E_STARTUP_TRACE` become `JIXO_*`. Packaging scripts set and document only the new names.

### 6. Historical records keep the names they observed

`openspec/changes/archive/` and `docs/evidence/` are immutable records of work and measurements performed under the previous identity. Rewriting them would misrepresent what was built and measured. They are excluded from the mechanical rename and are the only remaining `fde2e` references apart from untracked `.cache/` and `dist/` output.

### 7. Native identifiers are renamed without changing behavior

Win32 window classes, the Windows single-instance mutex, Objective-C selectors, JavaScript smoke titles, and temporary directory prefixes are internal identifiers. They are renamed consistently across producers and consumers so acceptance scripts observe the same objects under the new names.

## Risks

- **Data discontinuity:** an existing user sees a fresh profile after upgrading. This is accepted for `0.1.0` and recorded here; a future signed release must add migration before shipping to end users.
- **Script drift:** acceptance scripts hard-code bundle identifiers, app paths, helper names, and titles. The change updates producer and consumer strings together and reruns the local validation suite.
- **Environment switch breakage:** external build automation using `FDE2E_*` must switch to `JIXO_*`. The README and Windows diagnostics guide are updated accordingly.

## Migration

None. Users who need the former data can copy `~/Library/Application Support/Fde2e Browser` to `~/Library/Application Support/Jixo Browser` (macOS) or the equivalent Windows directory before first launch. This is documented only in the change history, not as supported automatic migration.
