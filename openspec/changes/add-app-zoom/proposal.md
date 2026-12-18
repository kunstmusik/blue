## Why

Blue users need to enlarge the whole workbench without changing a composition or losing access to commands. Establishing zoom before production editors prevents each editor from inventing its own scale and hit testing.

## What Changes

- Defer implementation to Phase 6.5, after the Phase 6 sizing convention and before production editors. Phase 6 introduces no zoom controls or preference.
- Add one persistent application scale, View commands and keyboard equivalents. Require usable geometry at every supported scale across Blue windows.

## Capabilities

### New Capabilities

- `app-zoom` covers application magnification, restoration and independent domain controls.

## Impact

Standalone Rust shell, window roots, preferences and UI tests in `apps/blue-gpui/`. No project format, engine or dependency changes. This proposal adds original documentation only under the repository license.
