## Context and decisions

Phase 202c was scoped against 19808f0b5. The existing timeline.rs row_focus capture runs on the parent before child controls. Electron distinguishes header background, buttons and the instrument button. A gate click can otherwise redirect a musician’s next note.

Inspect ScorePanel.tsx onPointerDown and onMouseDown, TrackInstrumentControl.tsx and TrackLayerGroupCanvas.tsx. In apps/blue-gpui/src/workbench/timeline.rs separate header hit regions from the existing canvas capture. Use layer_controls/{header,instrument}.rs to target the current Track key, not its row index. Keep engine/input/routing.rs responsible for future note routing and outstanding note ownership. Do not open input devices or change the selected MIDI mode.

## Failure and recovery

Keep rendering free of durable writes. The owning GPUI entity validates current targets before publishing any project change through typed history. Discard stale callbacks, keep unapplied input recoverable and leave redo intact on rejection. If a comparison already passes, retain the behavior and add only the missing evidence or regression coverage.

## Electron UI reference

Inspect packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx at 19808f0b5. Capture the running Electron baseline before implementation. Two same-name Tracks with distinct instruments and an independent layer selection. Capture focus and selection outlines, a gate click and an extended selection. Use matched dark windows at 1200 × 768 and 100% zoom, then 900 × 650 and 120%. Start on macOS at 2× and record actual scale on each host. Compare focus, disabled states, typography, spacing, clipping and hit regions against DESIGN.md and docs/typography.md. Record source-backed differences when a reference state is unavailable.

## Constitution and license review

Use original Blue GPL-3.0-or-later work under LICENSING.md. Electron and live TypeScript serve as behavioral references. Preserve existing MIT and Apache-2.0 notices. No transferred source, assets, new native bindings, runtime, build or packaging dependencies, Node launches or indirect helper expansion. Existing verification tooling stays separate. No inventory or bundle changes are expected.
