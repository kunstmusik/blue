## 1. Desktop input and close ownership

- [x] 1.1 Capture Electron and Linux fallback renderer baselines before implementation. Reproduce on a disposable dirty example with a long path. In `apps/blue-gpui/src/prompt/tests.rs` force the stock GPUI fallback and compare pointer responses over inert and capturing content. Check prompt removal and owner decisions separately.
- [x] 1.2 Repair the demonstrated input or lifecycle fault. Install shared Linux prompt handling through `apps/blue-gpui/src/main.rs` as needed. Isolate background gestures and shortcuts, preserve original indices and restore focus. Keep native prompts available elsewhere.
- [x] 1.3 Exercise the production renderer with actual pointer events at button centers and edges, drag off, backdrop, Tab, Shift+Tab, Enter, Space, Escape and key repeat. Check a long path, constrained zoom, a one-button notice, a grant with Cancel and a different choice order. Check exactly one answer and no underlying action.
- [x] 1.4 Exercise `workbench/files/close.rs` and `project/draft.rs` through Close Project, Close Window, Quit and replacement. Verify Cancel then retry, Don't Save with unchanged file bytes and no picker, and Save with successful publication. Include untitled and recovered projects, failed or cancelled saves, conflicts, stale drafts, two owners and detached editors. Preserve unresolved work, history and recovery protections.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test` for affected tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Check native sessions where available. Record unverified X11, Wayland, macOS and Windows behavior in the platform inventory.
- [x] 2.2 Licensing — Verify provenance, dependency and distribution impact against the design.
- [x] 2.3 Review — Obtain independent review of modal isolation, stale replies, save safety, platform scope and absence of new Node requirements or expanded helpers. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record reproduction, cause, regression checks and gaps in `openspec/specs/desktop-workbench/evidence.md`. Separate headless tests, builds and real desktop sessions and identify outstanding platform checks.
- [x] 2.5 Visual — Compare rendered Electron and GPUI screenshots at matched viewport, display scale, zoom, theme and project state. Record differences in focus, theme, controls, wrapping, layout and styling and any unverified captures.
