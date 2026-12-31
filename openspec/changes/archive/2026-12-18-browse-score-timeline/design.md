## Context and limits

The constitution and provenance checks before research and after design keep a single canonical document and a portable data model. Original GPL-3.0-or-later implementation, retaining Blue data MIT and existing third-party notices, with no new dependency or asset. No XML writer or migration changes. No engine or execution changes.

Java Blue `3ca3f40579c48a023299a68130d8ab6b9e950974` uses resolved start beats and subjective duration for placement in `SoundObjectView` and `ScoreTimeCanvas`. Compare Electron `d88265794`, `ScorePanel.tsx` and `score-time-canvas-geometry.ts`. Preserve authored coordinates on disk. Use existing local beat resolution, full class names, signed colors and source order. A PolyObject is its own timeline when opened. The first view draws source placement and deliberately does not simulate rendered note events, pattern repetitions, automation or waveforms.

## Ownership and transitions

- Rust walks the existing groups and nested objects in the same order as editable targets. The projection carries those IDs for GenericScores only. Native and WASM expose detached values without execution. Audio counts and explicitly labelled pattern sources prevent false scheduling claims.
- Each editable workbench owns a Score tab and a Generated CSD or diagnostic tab. Navigation, scroll and local zoom are view state. Reuse the projection across text edits because the only current edits change title and phrase text. A future structural editor must refresh the projection when identities or placements change.
- Clicking a PolyObject opens its local layers. Back returns to its parent. Picking a GenericScore runs the draft guard before revealing the project editor. On acceptance, focus moves to the score and its row scrolls into view. Apply uses a typed patch. Cancel, stale replies and Discard retain existing semantics. Closing a workbench releases the view and subscriptions.
- Use a finite beat range including zero and negative starts, with bounded ruler density. GPUI controls use rems and share geometry for paint and input. Source layers with overlapping blocks use temporary vertical lanes for independent hits. Absolute ruler and grid positions avoid accumulated device rounding. Empty and unsupported objects must never invent editable targets. Standalone Csound and positional read-only project workflows stay available.

## Checks

Compare against the TypeScript reference and Java behavior on nested scores. Cover repeat labels, invalid and replaced documents, selection with pending work, independent zoom and data stability. Run portable verification, desktop tests, build, Clippy, repository checks and adversarial review.
