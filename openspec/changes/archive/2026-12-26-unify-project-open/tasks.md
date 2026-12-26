## Implementation

- [x] 1.1 Replace both project Open commands with Open… in every menu and shortcut route, retaining separate examples and imports.
- [x] 1.2 Resolve duplicate owner, activation and alias choices in File, Welcome, Recents and project drops. Revalidate stale owners and replies.
- [x] 1.3 Route replacement through close safeguards. Exercise unsaved drafts, cancelled and failed saves, recovery, library drafts, detached frames and resource retirement.
- [x] 1.4 Test mixed multi-selection, errors, focus and cancellation, then update desktop guidance and inventory.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance and dependencies against the design.
- [x] 2.3 Review — Independently review the integrated change, including failure cases and the Node boundary. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at normal and constrained zoom, verify File menu models and native prompts, and document any unverified platforms.
