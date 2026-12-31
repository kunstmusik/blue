## Context

The existing cumulative authoring scenario mixes simulated interactions and typed setup.

## Goals / Non-Goals

Compare the same authoring workflow against Electron with per-step results. Check undo to clean, reopening, replay, WAV content and cancellation and identify unverified interactions.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Evidence boundaries — When a typed action substitutes for an interaction, the result records that limitation and keeps the unmatched step open.

Render — When playback and rendering are measured, the evidence distinguishes output bytes from audible or physical checks.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
