## Context

Kit 1.2.0 centers a full-size inner button label and sets nowrap. Aligning the button alone leaves long values clipped around their middle. The Title code editor also uses different fixed padding and height from Author.

## Electron UI reference

At `9e26a0e7e`, `packages/blue-app/src/renderer/components/workbench/panels/project-properties/ProjectInformationTab.tsx` and `ProjectPropertyFields.tsx` use matching Title and Author inputs followed by expanding Notes. Compact Body text has eight horizontal and four vertical units of padding. Phase 91's [capture observations](../../../specs/desktop-workbench/evidence.md#phase-91-project-properties) cover an Electron-saved fixture on macOS at 2×, 1200×768 at 100% and 900×650 at 120%. The wide form has a 200-unit label column and the narrow layout stacks. Preserve the dark field background, focus outline and disabled state. No icon changes. [Phase 388](../../../specs/desktop-workbench/evidence.md#phase-388-matched-desktop-forms) compares the updated form at 1× in normal and narrow windows. Native 2× checks remain on the zoom track.

## Goals / Non-Goals

Align text without replacing the shared Title editor or changing its legacy multiline expansion. Preserve command flags, metadata, extension paths, validation and project history.

## Decisions

Use a 24-unit interior for one Body 13/16 line and a hairline frame. Compensate for Kit's fixed horizontal input inset. Give button previews a full-height child with normal wrapping for multiple rows. Keep the six-row minimum for Notes and three rows for both Advanced fields. Editing still exposes the complete value, with local scrolling and the existing activation and cancellation paths.

## Risks / Trade-offs

The preview shows only what fits from the start. Verify actual child bounds after reflow and compare editor geometry to the idle preview. Keep keyboard and click handling on the existing controls.

## Constitution and license review

Original GPL-3.0-or-later desktop work within the existing scope. No new runtime, build or packaging dependencies, assets, third-party material, Node helpers or platform services. No model, serialization, grant or ownership change.
