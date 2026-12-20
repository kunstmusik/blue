## Context

Existing BlueX7 projects load and render but a composer cannot yet create or edit a voice in Orchestra.

## Goals / Non-Goals

Create and author six operators, envelopes, common settings and post-processing. Review a single SysEx voice or choose a voice from a bank before applying it. Exercise standalone transfer and existing automated voices. Defer live instrument replacement to Phase 101.

## Electron UI reference

Match packages/blue-app/src/renderer/components/instruments/blue-x7-editor.tsx and blue-x7/sysex-import-dialog.tsx at 09d6598da. Compare dark macOS screenshots of a new voice at 1200×768 (100%) and 900×650 (120%), 2× backing. Keep Orchestra’s assignment table, instrument and comment tabs, operator tabs, common and post-processing views, algorithm selector and import action. Compare modal rows, close control, labels, styling and scrolling at both sizes.

## Decisions

Use reversible typed assignment edits, stable voice and parameter targets, bounded file reads in the desktop and a portable decoder. Preview with the existing voice model. Keep UDO and script hosts separate. Validate before publication, then refresh projections and invalidate stale playback. Reuse the bundled BlueX7 orchestra unchanged.

## Risks / Trade-offs

Reject stale frames, malformed input, automated parameter conflicts and partial writes. Cancel must preserve redo, drafts and the last accepted voice. Check IDs, XML and disk and realtime CSD on reload. Use generated test dumps without third-party patches.

## Constitution and license review

Use original implementations within the existing Rust and GPUI license scopes. Use Electron as the behavior and visual reference. The diagram table in `apps/blue-gpui/src/workbench/orchestra/blue_x7/algorithm_data.rs` adapts positions and links from the repository’s GPL-3.0-or-later Electron `algorithm-svg.tsx` at 42f583104 within the same license scope. No new third-party assets, dependencies, notices or distribution changes.

The single dump replaces the output switches. The bank chooser preserves them. Both restore the voice’s default Csound post-processing. For bank velocity, use Electron’s packed field interpretation and reject results outside the persisted 0–7 range before publication. This avoids accepting an edit that cannot reopen. Keep canonical XML, typed document history and independent portable and desktop builds.
