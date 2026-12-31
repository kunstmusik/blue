# Phase 62 — Mixer sends

## Context

Phase 52 established mixed-chain entry keys. Phase 61 supplies the complete graph validator and stable destinations. Preserve the existing bypass, removal and pre/post move commands.

## Goals / Non-Goals

Create, edit and copy project sends. Leave Send Cut unavailable as in Electron. Retain curves in copies without creating a second automation owner.

## Electron UI reference

Inspected the Electron build from `de8c8f666` against `a4abb4b42` with an isolated profile. Used a disposable copy of `rust/crates/blue-data/tests/mixer-insert-study.blue` on macOS, 2×, Blue dark theme, maximized Mixer at 1200×768 and 100% zoom. The second screenshot shows the 900×650 mixer at 120% zoom. Playback was stopped.

Inspect `packages/blue-app/src/renderer/components/workbench/panels/mixer/MixerSendDialogs.tsx`, `EffectsChainContextMenu.tsx` and `ChannelStrip.tsx`. On Orchestra Pre, Add Send opens a centered dark chooser about 320 px wide with Bus, Master and Cancel. Selecting Bus appends an S Bus row. Double-click opens Edit Send with Send Channel, Amount, the 0.0–1.0 slider, centered value 1.00 and Close. The active destination has a check mark. Keep disabled reasons and orphaned values visible.

## Decisions

1. A new send uses a source or return strip and an explicit destination key, starts enabled at 1 and has a unique amount parameter. Use a typed operation for each accepted change. Validate the proposed outputs and sends together for insertion, retarget, paste and duplicate. Move Send (Alt+M) addresses a new owner by strip key and tap. Append there after validating the candidate with the old edge removed. Reject Master as a source and an invalid or stale move. Preserve entry and parameter IDs, curve and assignments. Regenerate gate locators for the new owner and tap. Do not silently repair an orphan on opening the dialog.

2. The owning frame tracks entry and origin by document, revision, presentation, strip and tap. Refresh the stamp after this editor’s own success. Drop stale gestures and reject replies after external changes. Keep accepted edits on Close. Route Escape to cancel an active gesture first. Commit one pointer release or keyboard sequence on key-up. Cancel on capture loss, blur, zoom, docking and teardown. Preserve precise untouched values and reject manual edits to an automated amount.

3. Use linear [0, 1] with 0.01 steps, separate from the dB fader. Compare `packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts` and `src/main/live-routing-history.test.ts`. Reject Copy itself on an unresolved or ambiguous target, retaining the preceding buffer. A copied send uses the Phase 60 project clipboard and references its return by original key. A rename follows that key. A same-name replacement requires a new selection. Duplicate and Paste allocate fresh entry and parameter IDs, preserve the entry’s authored level, curve and enabled flag and switch the copied parameter to manual. Set its fixed value to the authored level even when the original’s fallback and current automated value differ. Use the Phase 60 private insertion inverse so retained points cannot block undo.

## Risks / Trade-offs

Distinguish the enabled flag from automation enablement. For an isolated signal, attenuate the source fader and compare pre and post sends via a return. Include a silent dry path, route change, save, reload and undo. A disabled edge can still make a paste illegal.

## Constitution and license review

Checked the ownership, parity, lifecycle and provenance rules before research and after design. Original GPL-3.0-or-later work in the existing Rust and GPUI scopes. Use the in-tree MIT TypeScript data package and GPL-3.0-or-later Electron renderer as behavioral references. Preserve existing licensing and notices. No new dependency, copied asset, XML migration or distribution change is planned.
