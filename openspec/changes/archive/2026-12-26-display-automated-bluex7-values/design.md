## Context and decisions

Phase 203b was scoped against 19808f0b5. Phase 187 and the live voice work cover imports and manual edits. A disabled automated control still needs to show what the current engine actually reports.

Trace apps/blue-gpui/src/workbench/orchestra/blue_x7.rs field_value and shared_display through engine/live.rs and the Player server owner. Use native/blue-engine/README.md channel observation semantics. Only a confirmed live binding may supply display data. Never poll per widget, read a staged value as live data or derive a substitute from the score clock. Stop observing on editor detach, replacement, engine failure or stop. Reject late replies by run, pass, binding and current assignment.

rust/crates/blue-host/src/engine.rs lacks ordinary parameter observation. Its engine/unix/delivery.rs BatchGet confirms gate commits only. Add a narrow worker-side read for the active binding, independent of gate acknowledgements. Check negotiated capabilities and actual channel export after pass confirmation. GET_CHANNEL can return a staged fallback. A numeric response alone cannot establish export. If export cannot be proven, report unavailable. Coalesce requests, bound outstanding work and deadlines, prioritize Stop and isolate late responses from subsequent command replies. Keep all transport I/O off the UI thread.

## Failure and recovery

Keep rendering free of durable writes. The owning GPUI entity validates current targets before publishing any project change through typed history. Discard stale callbacks, keep unapplied input recoverable and leave redo intact on rejection. If a comparison already passes, retain the behavior and add only the missing evidence or regression coverage.

Apply Principle IV. Preserve Project Play admission on a committed snapshot and retirement of its private server. Exercise failure, cancellation, stale observations and stop/replay. Keep standalone CSD execution separate and do not broaden grants.

## Electron UI reference

Inspect packages/blue-app/src/renderer/components/workbench/panels/orchestra/BlueX7Editor.tsx at 19808f0b5. Trace effectiveValues through packages/blue-app/src/renderer/components/instruments/blue-x7-editor.tsx and blue-x7/use-blue-x7-effective-values.ts. Capture the running Electron baseline before implementation. Two same-name BlueX7 assignments, one automated operator output level, the other manual. Capture stopped, running at two plateaus, and stopped again. Use matched dark windows at 1200 × 768 and 100% zoom, then 900 × 650 and 120%. Start on macOS at 2× and record actual scale on each host. Compare focus, disabled states, typography, spacing, clipping and hit regions against DESIGN.md and docs/typography.md. Record source-backed differences when a reference state is unavailable.

## Constitution and license review

Use original Blue GPL-3.0-or-later work under LICENSING.md. Electron and live TypeScript serve as behavioral references. Preserve existing MIT and Apache-2.0 notices. No transferred source, assets, new native bindings, runtime, build or packaging dependencies, Node launches or indirect helper expansion. Existing verification tooling stays separate. No inventory or bundle changes are expected.
