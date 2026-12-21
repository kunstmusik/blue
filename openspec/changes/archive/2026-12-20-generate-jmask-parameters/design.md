## Context

A JMask field needs deterministic generator and modifier order and independent per-render state.

## Goals / Non-Goals

Sample each generator in Electron field order and apply enabled mask, quantizer and accumulator in sequence. Exercise the legacy and current mode, seeded and deterministic output, and bounded failure.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Repeatability — When a seeded mask is compiled twice, both runs begin with independent state and produce the same score.

Invalid step — When a modifier would prevent the clock from advancing, fail generation without hanging.

## Constitution and license review

Original Rust following the MIT-licensed Electron JMask code in packages/blue-data/src/sound-objects/jmask at 82936fce6. Preserve rust/LICENSE-blue-data-MIT in the existing GPL-3.0-or-later distribution. No new dependency, asset or helper.
