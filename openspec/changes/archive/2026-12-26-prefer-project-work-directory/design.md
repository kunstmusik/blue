## Context

Phase 230h-folder. The project chooser can forget the composer’s working location after a restart. A recovered project must keep its own Save As suggestion.

## Decisions

Add a Work Directory field to General. An empty value uses existing defaults. Persist an absolute path only on Apply and handle reset, Cancel, invalid paths, older records and concurrent edits with existing preferences. Keep explicit project and source folders and the remembered session Open folder ahead of this fallback. Let the system choose when an Open folder is unavailable, and preserve the home fallback for an untitled Save As. Limit use to project choosers. Disappearing directories must not change the target or block project editing.

## Electron UI reference

At 8f5f621d0 packages/blue-app/src/renderer/components/settings/GeneralSettings.tsx places the Work Directory field and a short description before Csound Manual URL. main/main.ts uses the current project directory before the configured preference for Save As. Retain the measured Rust General page structure, dark background, muted Body label, single-line 30-unit input, existing focus treatment and tab order. The existing settings/view.rs geometry check covers the adjacent field. The existing macOS dark Project Defaults capture shows a left category rail and one column of labeled fields above the action footer. Compare the new General field at normal and constrained sizes at 100% and 120%. Electron General has the same field order by source. Record capture limitations separately.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
