## 1. Dock defaults, rail labels, and saved layout migration

- [x] 1.1 Add `PanelKey::rail_label()` matching Electron's `auxiliaryRailLabel`, add `Workbench::rail_label()` helper (leaving `rail_items` unchanged), render it on bottom rails and slideout headers (keeping full tooltips/aria/debug selectors), and offer `Mixer` on fresh collapsed bottom rails (when no `GenericScore` phrase is selected or `mixer.enabled` is true) so fresh `scheduled-piano-roll.blue` bottom rails show `[Mixer, Output]`; update `rail.rs` tests.
- [x] 1.2 Add 3 new independent saved layout migration tests covering legacy v1 layouts without `MixerTopComponent`, v1 layouts with `[Mixer, Output]`, and `ResetLayout` preserving unsaved edits (alongside pre-existing retired-panel and duplicate/invalid/future-envelope tests).

## 2. Score header depth, geometry, and workflow checks

- [x] 2.1 Suppress the redundant group banner for a single root `PolyObject` named `"Score"` when it has no note processors attached, keeping the header visible when processors are attached or multiple groups exist and keeping `Root ⌄` group processor access reachable.
- [x] 2.2 Add ordinary GPUI tests on `rust/fixtures/scheduled-piano-roll.blue` at `1200×768 / 100%`, `900×650 / 120%`, and `1200×768 / 150%` (display scale 2) verifying fresh defaults, `[Mixer, Output]` bottom rail, layer height/depth, beat spacing, transport wrapping/alignment, menu reachability, `Root ⌄` note-processor reachability, and keyboard shortcuts.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:verify`, `pnpm test:governance`, `node --test scripts/check-electron-parity.test.mjs`, `node scripts/check-electron-parity.mjs`, `pnpm spec:check`, and `git diff --check`.
- [x] 3.2 Licensing — Confirm no new runtime, build, packaging, or Node.js dependencies and existing `GPL-3.0-or-later` notices apply.
- [x] 3.3 Review — Complete independent adversarial review of the integrated diff against Electron, layout migration edge cases, zoom/reflow, and licenses; fix findings and rerun affected checks.
- [x] 3.4 Evidence — Append `## Phase 162 Score and dock defaults` to `openspec/specs/desktop-workbench/evidence.md` and update affected rows in `openspec/electron-parity.md`.
- [x] 3.5 Visual — Compare matched Electron and GPUI screenshots of `rust/fixtures/scheduled-piano-roll.blue` at `1200×768 / 100%`, `900×650 / 120%`, and `1200×768 / 150%` (display scale 2) and record observed matches and intentional differences.

## Workflow follow-up

- Run `pnpm spec:ready align-score-and-dock-defaults`, archive with `pnpm exec openspec archive align-score-and-dock-defaults --yes`, re-run `pnpm spec:check`, and commit the reviewed Phase 162 slice.
