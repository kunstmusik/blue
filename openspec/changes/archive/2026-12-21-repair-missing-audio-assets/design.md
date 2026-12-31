## Context

Replacing individual Track files leaves repeated and nested paths unresolved.

## Goals / Non-Goals

Offer an explicit review of missing project audio and apply confirmed replacements together through project history. Preserve unresolved paths, timing, ownership, undo, cancellation and stale-picker behavior. Check canonical save and reopen.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/workbench/panels/MissingAudioAssetsModal.tsx, packages/blue-app/src/main/missing-audio-assets.ts and packages/blue-app/src/main/audio-clip-media-edits.ts at 2986ed5aa. Use dark macOS screenshots at 1200×768 and 100% zoom and 900×650 at 120% zoom, 2× display. Check the missing path, replacement, Browse, confirmation, cancellation and project context. Keep GPUI's explicit host access policy.

## Decisions

Separate host discovery from portable replacement and the editing session. Limit file access to authorized media and never rewrite arbitrary source strings.

## Risks / Trade-offs

Repair — When a user confirms replacements for some missing paths, one reversible edit updates matching references without changing the others.

Dismiss — When a picker completes after the repair session ended, the project remains unchanged.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
