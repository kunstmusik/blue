## Context

Let composers inspect generated score text for the selected object, hear a note during editing and adjust the roll view locally.

## Goals / Non-Goals

Add a read-only Generated Score preview for GenericScore, PianoRoll and PatternObject with focused generation and selection tests. Implement and verify independent Piano Roll audition and release across lifecycle changes. Match local Piano Roll zoom shortcuts and directional bounds. Verify serialization, history, focused dispatch and app zoom independence. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PianoRollEditor.tsx` at `53a24fc20`. Compare on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. Electron captures of scheduled-piano-roll.blue show Notes with Override, Snap, Ruler and Test on the right. Test opens Generated Score with four read-only score lines. At the constrained size the last toolbar controls extend outside the viewport. Cross-check useScoreObjectTest, PianoRollAudition, the pitch header and the GenericScore and PatternObject editors.

## Decisions

Use object-local generation for the supported host-free editors, including validated preview drafts. Test has no audio side effects. Audition requires an eligible Project Audio session with scoped cancellation and release. Route local Piano Roll timing and row size through typed project history. Preserve app zoom and guard inactive frames, text inputs and unrelated selections.

Match `packages/blue-data/src/score/audition-project.ts` and the Playback menu independently of a pitch gesture. Compile a disposable selection through the existing cancellable host with a fresh document identity. Revalidate the original playback scope and selection before starting. Do not publish the result into the generated CSD, Project Audio session or live-edit state.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.
