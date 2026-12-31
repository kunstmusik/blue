## Scope and ownership

Use the 211a copies in apps/blue/src/workbench/offline/tests/authoring.rs and the corresponding Electron Render to Disk workflow.

Pin the engine, sample rate, channel count, format and render bounds. Derive expected onsets, pitch, relative levels, silence and tail from the authored score before measuring. Compare both applications to those expectations and each other. Preserve unmatched inputs as blockers.

Attempt the exact exchanged variable-tempo composition first. Record any Electron Play refusal. Pin a separate fixed-tempo control by digest before measuring. Success on that control leaves the original open. Cancel to a disposable sentinel path and check both excerpt staging and direct rendering for partial output, replacement and cleanup.

## Electron UI reference

At 8e9a90310 inspect packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx. Start from the Phase 178 visual audit. Its captures establish panel layout, leaving these interactions unverified. Before changes capture the running Electron states in tasks.md in a disposable profile. Use dark mode on macOS at 2×, 1200×768 at 100% and 900×650 at 120%. Record actual viewport, platform, control order, icon, size, typography, focus, disabled state and differences against DESIGN.md and docs/typography.md.

Pair stopped and playing transports, Render to Disk settings, progress, cancellation and retry. Keep system picker captures separate from app content.

## Constitution and license review

Original GPL-3.0-or-later verification within Blue. Preserve fixture provenance and existing notices under LICENSING.md. No new runtime, build or packaging dependencies, native integration, Node requirement, bundled assets or helper operations. Preserve Principle IV. Hosts own grants and execution, GPUI Project Play uses a committed snapshot and its private qualified server. Keep standalone execution separate.

## Recorded reference

Before the GPUI comparison, Electron attempted Play on the variable-tempo return, then repeated with a separate fixed-tempo control at 1200 × 768 and 900 × 650. The first refused shared playback. Disk rendering completed at both sizes. Cancellation was delivered from the preload callback on progress. See the [audio measurements](../../specs/desktop-workbench/evidence.md#phase-211b-exchanged-composition-audio).

## Ordinary render cancellation follow-up

The [direct output control](../../specs/desktop-workbench/evidence.md#direct-render-cancellation-gap) exposed a data-loss defect in the retained Electron reference. Its main process already stages audible excerpts. Use that publication boundary for ordinary application-managed disk output too. Leave user-defined complete command overrides outside this contract. Preserve the requested format, output location and explicit overwrite of an unchanged regular file. A cancelled or failed operation must leave existing output intact and remove only its own temporary files. Once publication starts, cancellation must no longer report success. Reject a detected destination or directory replacement. Check cancellation, errors, concurrent writes, late cancellation, success and retry using disposable directories and a silent engine. No new executable, dependencies, permission, license or release change.

## Phase 420 bundled return edits

Extend the existing four host-free exchanges through the final TypeScript edit. Check all original and edited digests before any render. Compare edited native and Node WASM output with TypeScript through the same engine. Verify frame counts and audible changes, including the affected voice and channel. Reuse the original examples and measurement helpers without new execution grants, third-party material or dependencies. Keep the separate desktop composition and visual protocol intact.
