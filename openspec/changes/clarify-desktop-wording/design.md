## Context

Phase 385 addresses raw project enums, inconsistent control names and surprising transcript punctuation. Review the GPUI display point before translating a value.

## Electron UI reference

At 0aa66ab31 the Electron menu and confirmation routes in `packages/blue-app/src/main/main.ts` provide the workflow reference. Electron’s `packages/blue-app/src/renderer/components/settings/ProjectDefaultsSettings.tsx` displays raw ruler and snap tokens. Blue instead follows the readable Beats and Time precedent in `packages/blue-app/src/renderer/components/workbench/panels/score/RulerConfigDialog.tsx` and the existing GPUI transport and snap labels. Keep existing control dimensions, order, enabled states, keyboard focus and icons. Retain Body controls, Callout metadata and authored text in the current theme. Use Unicode ellipses for GPUI commands opening pickers or editors, and spell out labels where the space permits. Matched captures are unavailable. Compare the same project and menu state at Actual Size with matched scale, theme and viewport before visual acceptance.

## Goals / Non-Goals

Improve labels and diagnostics while retaining keyboard shortcuts, action IDs, project names, XML, stored settings and runtime names.

## Decisions

Keep serialization tokens at the model boundary. Use explicit display strings for recognized options and preserve authored values and unknown identifiers. Use the existing Python Console name in the reinitialization action while retaining Jython as the actual runtime. Keep the action type unchanged. Preserve the File Manager pane name, tooltip and accessible label. Its constrained rail label remains Files, like the other intentionally abbreviated rail labels. The automation display path already maps the portable Sub-Channels category to Subchannels without modifying authored names. Keep that distinction and its focused regression.

Use Withdraw for removing an existing project permission, Load More for paged libraries and sentence case for the save-location question. Distinguish the Generate CSD to File… command from the resulting picker title, which takes no trailing ellipsis. Project messages identify the operation where known and retain the diagnostic detail. Transcript status lines start with // for JavaScript, # for Python and ;; for Clojure.

## Risks / Trade-offs

Longer labels can clip compact controls. Check compact and standard views. Test the original settings values and command bindings alongside displayed labels.

## Constitution and license review

Original GPL-3.0-or-later desktop work with existing Blue controls and assets. No new runtime, build or packaging dependencies or source transfers.

## Phase 404 permission and diagnostic comparison

The [two-width study](../../../apps/blue/audit/dialogs.md#permissions-and-import-errors) pairs the historical Project Information panel and MIDI Import validation with the corresponding GPUI views at 1× and 100%. The report identifies GPUI-only script prompts and Settings separately. Keep all four Withdraw actions visible, wrap the longer explanations and retain refusal focus. A zero instrument ID leaves both rows editable and identifies the affected stream. Keep the GPUI warning treatment and complete template. The offscreen checks do not establish native menu wording, physical keyboard or assistive technology behavior. Original audit code under the existing GPL-3.0-or-later scope reuses the installed test tools and existing assets without new dependencies.
