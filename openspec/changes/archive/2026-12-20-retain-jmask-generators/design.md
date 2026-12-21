## Context

The portable reader only understands Constant and Random with default modifiers.

## Goals / Non-Goals

Load and save the authored generator, mask, quantizer and accumulator settings as typed values. Check canonical reload and malformed input for projects and standalone objects without retaining opaque XML.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Configured parameter — When a field includes an oscillator, segment, list or probability generator, its valid settings including inactive controls survive canonical save and reload.

Bad field — When a nested element is malformed, reject atomically with a location.

## Constitution and license review

Original Rust following the MIT-licensed Electron JMask code in packages/blue-data/src/sound-objects/jmask at 82936fce6. Preserve rust/LICENSE-blue-data-MIT in the existing GPL-3.0-or-later distribution. No new dependency, asset or helper.
