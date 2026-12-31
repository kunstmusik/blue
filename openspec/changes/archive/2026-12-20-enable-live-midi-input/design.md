## Context

A keyboard needs per-press identity, project tuning and a qualified powered engine before live cell triggering.

## Goals / Non-Goals

Prepare a managed engine, validate voice submissions, reconcile performed receipts and release by owner. Provide MIDI mapping and a dockable virtual keyboard. Surface unavailable targets and device qualifications. Check overlapping pitches, panic, disabled state, cancellation, stale presses and audio. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/VirtualKeyboardPanel.tsx` at `c06d9b348`. Captured the shared launcher study on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. The bottom panel places Routing, target, Velocity, Octave and All Notes Off above a full-width piano. MIDI Input on the right displays Key Mapping, Scale and Constant above Vel Mapping and Constant. Use the navy and blue palette and scaled rem controls.

## Decisions

Use the existing Player and a negotiated project-input-v1 performance. Never send raw score text. Bind a press to one project revision and run. End voices on release, lost focus or retirement, including queued requests. Qualify physical devices independently from on-screen input.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust within the existing GPL-3.0-or-later app scope. No new Node, build-tool or packaging requirements. The optional device path uses the macOS system CoreMIDI framework. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.
