## Context

Convert MIDI file tracks into playable, editable notes independently of device input.

## Goals / Non-Goals

Read MIDI and present the conversion before accepting a new project. Verify notes, tempo changes, XML and CSD generation, source preservation and cancellation. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/main/application-menu.ts` at `839d3a2d4`. Captured the shared launcher study on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. Import MIDI File sits beside the other import commands. Compare Electron MIDI timing, pairing and default note template.

## Decisions

Use bounded native parsing for format 0 and 1 with PPQ time, preserving channel order, tempo and note-off behavior. Start from Electron’s standard untrimmed instrument 1 configuration.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.
