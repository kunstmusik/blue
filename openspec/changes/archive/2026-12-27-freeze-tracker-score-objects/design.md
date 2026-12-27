## Context

At d5bf0690b the Phase 110 and 146 paths reserve WAV names, isolate one top-level source, retain an exact original and commit the selection together. Phase 257c adds progress without changing that authority. Tracker grids already generate typed score events with row timing, OFF boundaries and independent templates. The current shared source check rejects them even when no render-context restriction applies.

## Electron UI reference

At d5bf0690b packages/blue-app/src/main/freeze-score-objects.ts admits a generator and packages/blue-data/src/sound-objects/tracker-object.ts implements it. Check packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx and FreezeOperationDialog.tsx in the panels folder. Compare rust/fixtures/tracker-freeze.blue in the dark Score with the second block selected at 1200×768 100% and 900×650 120%. Use disposable folders with the audio grant pointing to each saved project's directory. Compare menu, completion, wrapped block and undo. Record platform and scale.

Baseline captures at d7d3d693a. Reference checked against d7d3d693a. In the unmodified Electron renderer on macOS with an isolated profile at 2×, dark 1200×768, 100% and 900×650, 120%, select the second Test signal at beat 2 with its Tracker badge. Right-click showed an enabled Freeze/Unfreeze ScoreObjects entry about 242×32 CSS units. Shift-adding the same-name GenericScore at beat 0 and right-clicking the Tracker kept both selected. Electron exposes this item without a disabled predicate. Compare menu exposure and selection with GPUI, and assess engine acceptance separately. No Electron render was requested.

Reuse GPUI's Body 13/16 Score menu and existing centered status dialog, active and disabled states, Cancel, Close, Escape and focus restoration. Keep the more specific singleton label and sequential progress from Phase 257c. No new icons, layout, font roles or controls.

## Decisions

Extend the one leaf eligibility predicate shared by render and restoration. Keep the current top-level PolyObject group, routing, processor, channel, identity, history and duration guards. The grid has no independently allocated descendants in score/nodes.rs. The same typed edit wraps a private source, uses the actual measured WAV duration and restores the source at the wrapper's start. Keep nonzero placement time separate from item-local silence. The worker still owns isolated compilation and staged files. An invalid template must fail before publishing. Preserve no-clobber, cancellation and stale-selection checks. Reversion removes eligibility and leaves readable private XML intact.

Do not extend the same predicate to PianoRoll notes or Machine opcodes with indexed descendants, nested layers, unpredictable JMask draws, control-only lines, comments, media with separate file dependencies, or script and external execution. These need separate ownership or audio proofs. Existing eligible Instance behavior stays unchanged.

## Constitution and license review

Original Rust and tests in existing GPL-3.0-or-later scopes. The test-only fixture adapts the repository's rust/fixtures/sine.blue at d5bf0690b using a synthetic grid and test oscillator. Preserve the existing Blue data MIT notices. No imported Electron code, external assets, Node helper, new dependencies, packaging or platform services. Preserve typed authority, isolated grants, XML contracts and separate Cargo workspaces. Report native and WASM comparisons, simulated UI, silent PCM, actual captures and untested platforms separately.
