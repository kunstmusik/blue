# Phase 55 design

## Context

A musician needs to adjust one existing insert while working in the score, keeping other instances of the same effect separate.

## Electron UI reference

Inspected the dark Electron build at `75bf3afbd`, including `packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx`, `mixer/ChannelStrip.tsx` and `EffectInterfacePanel.tsx`. Double-click and Open Editor for Effect show a fitted always-on-top native interface titled Gain - Interface. The two Gain instances have independent positions and values, with no designer toggle or preset bar. Captured Mixer insert study on macOS at 1200×768 and 900×650, 2× display, 100% and 120% zoom.

## Decisions

The Workbench owns window handles. Bind to this project and mixer key, never a row number. Show only shared performance controls. Keep the same project history and Player as the main frame. A committed change takes effect on explicit replay. Cancel stale gestures, preserve valid drafts or diagnose conflicts, and never write a library original. The separate definition dialog follows in the next change.

## Risks and recovery

Reject stale identity and revision before publication. Discard transient state on cancellation. Replay the accepted change through the same history and invalidate playback. Verify save, reload and competing edits. Keep data intact if any step fails.

## Constitution and license review

Checked ownership, lifecycle and licensing before research and after design. Original GPL-3.0-or-later work with the existing Electron sources and MIT Blue data behavior as references. Keep existing attribution and distribution terms. No external code, dependency, asset or packaging changes.
