## Context and decisions

Phase 204b was scoped against 19808f0b5. Phase 136 covered keyboard notes and offline playback on a single host. Logical characters, physical keys and composed text can diverge on other layouts.

Trace Electron keyLower, Space code branches and tracker-editor-utils.ts against apps/blue-gpui/src/workbench/sound_object_editor/sequencers/tracker/keyboard.rs command and tracker_key. Preserve logical note mappings when the physical position differs. Use observed GPUI key and modifier values before adapting anything. Confirm special keys independently. Do not synthesize text from a dead key or bind OS scan codes globally.

## Failure and recovery

Keep rendering free of durable writes. The owning GPUI entity validates current targets before publishing any project change through typed history. Discard stale callbacks, keep unapplied input recoverable and leave redo intact on rejection. If a comparison already passes, retain the behavior and add only the missing evidence or regression coverage.

## Electron UI reference

Inspect packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/TrackerScoreObjectEditor.tsx at 19808f0b5. Capture the running Electron baseline before implementation. Reuse Phase 136’s two-degree pitch and gain fixture with Keyboard Notes on. Capture the grid, octave controls and text entry on US and a recorded non-US layout. Use matched dark windows at 1200 × 768 and 100% zoom, then 900 × 650 and 120%. Start on macOS at 2× and record actual scale on each host. Compare focus, disabled states, typography, spacing, clipping and hit regions against DESIGN.md and docs/typography.md. Record source-backed differences when a reference state is unavailable.

## Constitution and license review

Use original Blue GPL-3.0-or-later work under LICENSING.md. Electron and live TypeScript serve as behavioral references. Preserve existing MIT and Apache-2.0 notices. No transferred source, assets, new native bindings, runtime, build or packaging dependencies, Node launches or indirect helper expansion. Existing verification tooling stays separate. No inventory or bundle changes are expected.
