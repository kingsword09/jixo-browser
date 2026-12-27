# Design for native DWeb application icons

## Decision

Read icon candidates from the installed application's PLAOC manifest and resolve them only from regular files in that application's verified web bundle. The first usable local PNG, JPEG, GIF, WebP, ICO, or SVG icon is retained with its MIME type and bytes. Absolute, external, query-bearing, fragment-bearing, traversing, missing, unsupported, and oversized icons are ignored. SVG icons reject external resource references, scripts, embedded documents, style sheets, and entity declarations while allowing local fragment references.

The verified bundle owns the icon bytes. App loading already runs on the file worker, so it extracts and caches the selected icon alongside the application resources before the UI thread creates the window. A shared titlebar icon selector prefers an application-provided icon, then the existing built-in Browser or JMM artwork. With no image, each host keeps its named-application fallback.

macOS creates an NSImage from the verified bytes for its native titlebar accessory. Windows sends the same icon as a data URI to its Solid Glass titlebar.

## Boundaries

- App icon file access is limited to the verified bundle asset map.
- Titlebar images are presentation data. They do not grant DWeb pages access to additional host files.
- App names and accessibility labels remain independent from icon presence.
- Window close behavior, module identity, and settings routing remain unchanged.
- The same icon selection rules apply on macOS and Windows.

## Verification

- Test icon manifest forms, safe paths, MIME filtering, candidate choice, absent assets, and icon data URIs.
- Test titlebar icon selection for built-ins, packaged DWeb apps, and missing icons.
- Assert the UI payload and macOS native button receive the selected packaged icon.
- Run repository gates and live macOS and Windows titlebar acceptance where available.
