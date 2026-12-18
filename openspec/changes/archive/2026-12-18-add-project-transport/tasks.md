## 1. Document and engine

- [x] 1.1 Add typed transport projection, validation and inverses in blue-data and WASM. Check stale and malformed input, XML and CSD with `pnpm rust:verify`.
- [x] 1.2 Report opt-in one-shot Csound progress in native/blue-engine. Verify opt-out, timing, stalled output and no-device rendering with CMake, CTest and the CLI.

## 2. Desktop

- [x] 2.1 Integrate transport into ProjectHistory and Preview. Verify draft protection, cancellation, identity, undo, redo, save and regeneration.
- [x] 2.2 Connect Player to the audio clock and repeat immutable snapshots. Test failure, zero progress and stop without speakers.
- [x] 2.3 Connect navigation, rewind, play, stop, follow, loop and time displays in Workbench. Verify narrow layout, shortcuts and zoom.
- [x] 2.4 Add root time bar gestures, markers, playhead and follow in Timeline. Verify snapping, reverse drag, cancellation, scrolling and nested views.

## 3. Delivery

- [x] 3.1 Run `pnpm rust:ui:test`, format, Clippy, build, zoom checks and a desktop workflow. Record references, licensing, limits and measured results.
- [x] 3.2 Review changes adversarially, fix findings, run workspace tests, lint, `pnpm spec:check` and whitespace checks.
