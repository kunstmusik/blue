# Phase 56 design

## Context

The performance window changes values immediately. Definition work needs an explicit OK or Cancel boundary so an instrument author can try interface, code and port changes together.

## Electron UI reference

Inspected `packages/blue-app/src/renderer/components/effect-editor/EffectEditorPanel.tsx`, `MixerPanel.tsx` and the running dark Electron build at `75bf3afbd`. Captured Mixer insert study at 1200×768 and 900×650, 100% and 120% zoom on a 2× Mac. The 88vw by 82vh dialog puts name, port counts and style above Interface, Code, UDO and Comments. Classic code has fixed xin and xout labels. Interface offers Edit Mode. Keep Cancel and OK in the lower right.

## Decisions

Author the interface through the shared BSB surface using an isolated candidate, retain original authored opcodes and submit one revision-bound mixer edit. Validate the entire edit on OK. Use the same project history as performance windows. Preserve invalid drafts for correction or cancellation. A missing target, stale callback or changed project cannot publish. The shared opcode editor and library transfer remain separate milestones.

## Risks and recovery

Reject stale identity and revision before publication. Discard transient state on cancellation. Replay the accepted change through the same history and invalidate playback. Verify save, reload and competing edits. Keep data intact if any step fails.

## Constitution and license review

Checked ownership, lifecycle and licensing before research and after design. Original GPL-3.0-or-later work with the existing Electron sources and MIT Blue data behavior as references. Keep existing attribution and distribution terms. No external code, dependency, asset or packaging changes.
