## Context

Many editable Electron library families have only a preview in GPUI.

## Goals / Non-Goals

Edit detached script instruments, scripted SoundObjects, External and AudioFile text through validated standalone drafts, preserving independent identities and untouched data. Check supported shared SoundObject properties, cancellation, rejection, reloading, draft switching and transfer without execution.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/libraries/LibraryItemEditorPanel.tsx and its editor registry at dc6e8b7e8. Capture screenshots at normal and constrained window sizes with 100% and 120% zoom. Preserve breadcrumbs, independent drafts, Save, Revert and typed editing. Document differences from Electron’s specialized panels.

## Decisions

Keep existing library and project history ownership. Reuse native resource validation. Do not execute or open authored paths. Track larger structured instrument, effect and score editors separately.

## Risks / Trade-offs

Two similar resources — When two same-name user nodes have different drafts, editing or rejecting one preserves the other and the active project.

Script or media source — When a user changes text on an eligible resource, the saved fields survive reload without running scripts or opening the authored file.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.
