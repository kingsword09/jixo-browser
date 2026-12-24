# Design

## Context

The Cargo package, executable, macOS bundle, Windows package, and main application chrome already use Jixo names. Browser-owned document titles still come from `Page::Home`, and Desk and taskbar titles are duplicated across macOS and Windows hosts and acceptance scripts. DWeb remains the product's technical protocol and module namespace.

## Goals / Non-Goals

**Goals:**

- Present `Jixo Browser` consistently on browser-owned UI surfaces.
- Present Jixo-branded Desk and taskbar names in both native hosts.
- Keep title expectations in acceptance harnesses synchronized with their UI producers.
- Preserve DWeb protocol, `.dweb` module IDs, origins, and upstream source attribution.

**Non-Goals:**

- Renaming DWeb technology, URL schemes, module names, DNS origins, or internal HostChannel event identifiers.
- Modifying archived acceptance reports or measurement evidence that records earlier product labels.
- Replacing or redesigning the bundled icon artwork.

## Decisions

- Use `Jixo Browser` for the browser home-page name, page title, native browser surface title, and user-facing test fixture link text.
- Use `Jixo 桌面` as the localized Desk page/native window title, with `Jixo` in its masthead.
- Use `Jixo 任务栏` as the taskbar's native window and NSH app title.
- Rename only the browser SVG's root ID and `data-name` metadata. Its referenced internal gradient/clip IDs and artwork remain untouched.
- Reword current documentation where `DWeb Browser` was being used as the product's display name. Retain the upstream repository and license attribution by naming the repository directly.
- Leave feature descriptions such as DWeb links and DWeb 模块 unchanged when DWeb identifies a protocol or module family rather than the Jixo application.

## Risks / Trade-offs

- Window-title-based Windows acceptance must change in lockstep with the Desk UI title. Both producers and checks are updated in this change.
- A broad text replacement could corrupt module IDs and routes. Changes are scoped to product-facing title strings and inspected using focused diff and protocol-regression searches.
