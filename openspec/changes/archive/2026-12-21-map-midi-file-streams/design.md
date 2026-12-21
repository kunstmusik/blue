## Context

One mapping for a whole Standard MIDI File loses independent channel choices.

## Goals / Non-Goals

Prepare a bounded import preview and build a new project from the same notes, selected streams, per-stream instrument IDs, note templates, trim settings and layer grouping. Test tempo, note order, template substitution and validation against Electron and keep file access in the native host.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

The host owns the immutable parsed preview. Do not re-read an edited file on confirmation or execute imported code. Preserve PPQ, supported formats and existing quotas.

## Risks / Trade-offs

Trimmed stream — When the first note follows leading silence and trim is selected, placement moves to the first note and relative starts preserve absolute timing.

Invalid settings — When a stream is duplicated or a selected mapping is invalid, the import cannot publish a partial project.

Layer grouping — When the chosen grouping changes, the project uses that grouping with one layer per selected stream.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
