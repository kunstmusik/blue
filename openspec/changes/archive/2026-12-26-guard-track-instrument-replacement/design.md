## Context and decisions

Phase 202d was scoped against 19808f0b5. Track windows and five editors already exist. A delayed file choice or close reply can outlive the exact instrument that originated it, even when the replacement looks identical.

Start with apps/blue-gpui/src/workbench/track_instrument/tests.rs and the existing editor-follow and DX7 tests. Trace track_instrument.rs, orchestra/blue_x7/sysex.rs and project/draft.rs. Reproduce with controllable replies before changing guards. Use the owning frame, project, Track, accepted revision and current editor buffer, never name or type alone. Retain the deliberate GPUI prompt for drafts.

## Failure and recovery

Keep rendering free of durable writes. The owning GPUI entity validates current targets before publishing any project change through typed history. Discard stale callbacks, keep unapplied input recoverable and leave redo intact on rejection. If a comparison already passes, retain the behavior and add only the missing evidence or regression coverage.

## Electron UI reference

Inspect packages/blue-app/src/renderer/components/track-instrument-editor/TrackInstrumentEditorPage.tsx at 19808f0b5. Capture the running Electron baseline before implementation. Two identically named Tracks and two same-name BlueX7 voices with distinct operator levels. Capture the detached editor before and after replacement and a pending close prompt. Use matched dark windows at 1200 × 768 and 100% zoom, then 900 × 650 and 120%. Start on macOS at 2× and record actual scale on each host. Compare focus, disabled states, typography, spacing, clipping and hit regions against DESIGN.md and docs/typography.md. Record source-backed differences when a reference state is unavailable.

## Constitution and license review

Use original Blue GPL-3.0-or-later work under LICENSING.md. Electron and live TypeScript serve as behavioral references. Preserve existing MIT and Apache-2.0 notices. No transferred source, assets, new native bindings, runtime, build or packaging dependencies, Node launches or indirect helper expansion. Existing verification tooling stays separate. No inventory or bundle changes are expected.
