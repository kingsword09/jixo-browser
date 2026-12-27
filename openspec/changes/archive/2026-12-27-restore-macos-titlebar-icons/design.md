## Decision

Share the existing mapping of built-in module IDs to embedded SVGs with the macOS host. Keep each verified package as the preferred source. Decode images with AppKit, preserve their aspect ratios and colors, and keep a label fallback when the native image is unavailable. Leave system window controls and the trailing settings accessory in place.

## Verification

Run the existing desktop host checks with separate notes and weather SVGs in temporary verified bundles. Check images on the attached settings buttons, including both built-ins. Capture the fixture windows on macOS and compare the titlebar artwork. Test shared selection and run all repository gates.
