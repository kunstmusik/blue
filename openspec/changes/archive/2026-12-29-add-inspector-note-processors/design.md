# Design

## Context

Properties currently depends on a narrower projection than the placement chain API.

## Electron UI reference

At dda3312a9, `packages/blue-app/src/renderer/components/workbench/panels/score-object/ScoreObjectPropertiesForm.tsx` places a Headline below Repeat Point with a top border, 12-unit horizontal and 8-unit vertical padding. Its `note-processors/NoteProcessorChainEditor.tsx` has Add, Remove, Up, Down, Copy, Cut, Paste, Clear, Import and Save As, then a dark bordered scrolling list capped at 144 units, a muted empty state and parameter controls with 96-unit labels. Retained Phase 138 captures (f22daf764, two-phrase Score on macOS, dark 2×, 1200×768 at 100% and 900×650 at 120%) show the shared editor with two toolbar rows, RandomAdd fields and a nested Python editor. The constrained Electron Add menu clipped. These are dialog observations. The paired inline captures at those sizes show the empty chain and wrapped secondary commands in Electron. The GPUI list uses one compact toolbar and a bounded secondary menu. Its constrained inspector scrolls to the chain.

## Goals / Non-Goals

Support eligible Score placements, including chain-only Instances. Keep the existing staged behavior for other entry points. Leave the processor model, execution policy, routing and serialization unchanged.

## Decisions

- Resolve eligibility with the document's placement target independently of object properties. Keep each inline draft bound to its frame, selection, prompt and document revision. Invalidate old menus and input events on replacement. Recheck the active inspector before publishing.
- Reuse existing rows, buffered fields, clipboard, preset and code editor. Publish accepted actions through Workbench and project history. Keep composing and invalid values local, with correction or Escape available. Copy and selection have no durable effect.
- Use Score Manager's compact ▲ ▼ + − order with accessible labels, tooltips and disabled endpoints. Move secondary actions to the list context menu (right click or Shift+F10) to keep the narrow inspector usable. Keep Body 13/16, a Headline 13/16 group label, native focus and selected colors, scalable spacing and bounded scrolling menus.

## Risks / Trade-offs

The inspector and Score can be in different windows. Check the Properties owner on inline actions and the Score owner for staged dialogs. Exercise changes of revision, selection and Machine mode, constrained zoom, cancellation, savepoints and stale input. Headless checks do not establish native IME or visual parity across platforms.

## Constitution and license review

Original Rust within the existing GPL-3.0-or-later desktop scope. Blue's Electron code supplies behavioral and visual reference only. No new runtime, build or packaging dependencies, Node helpers, assets, services, permissions, notice or inventory changes. Existing typed model, history, host and playback boundaries remain authoritative.
