## Context

The current editor lacks the remaining JMask parameter families.

## Goals / Non-Goals

Expose generator-specific settings, applicable modifiers and tables from the parameter row. Preserve detached draft, Test, Apply, undo and cancellation behavior.

## Electron UI reference

At 82936fce6 compare packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/JMaskEditor.tsx and its jmask/ParameterRow.tsx. The macOS Electron screenshots at 1200×768 and 900×650, 2× and 100/120% zoom show a compact seed and mode header and stacked parameter editors. Keep the dark theme and accommodate the GPUI properties dock.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Generator controls — When the composer chooses a generator, its applicable parameters and modifiers can be edited.

Preview — When a valid draft changes a value, Test samples it without committing the edit.

## Constitution and license review

Original Rust following the MIT-licensed Electron JMask code in packages/blue-data/src/sound-objects/jmask at 82936fce6. Preserve rust/LICENSE-blue-data-MIT in the existing GPL-3.0-or-later distribution. No new dependency, asset or helper.
