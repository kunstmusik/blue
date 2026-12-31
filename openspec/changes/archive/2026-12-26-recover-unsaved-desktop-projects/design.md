## Context

Phase 230. A crash loses every edit since Save. A missing Examples folder with conflicting records can also leave the composer without a way forward.

## Decisions

Give each editable ProjectEditor a private, independently leased recovery record. A short debounce snapshots committed content off the interaction path, with a bounded wait during continuous editing. Stage and flush XML on a worker. Check the current generation before publication and serialize final publication against retirement. Preserve the previous published copy on failed edits or writes. Offer abandoned copies on launch as new unsaved documents with a fresh permission boundary. Never grant execution, retain old undo history or save over the source. Limit scan size and preserve damaged and deferred copies. Keep drafts in their editor until committed. Private copies last until Save, undo to clean, explicit discard or accepted replacement. Normal exit resolves the owning document first.

Java 3ca3f405 BackupFileSaver and OpenProjectAction use a newer project.blue~ for restart recovery. Use the requested sibling suffix for writable saved projects alongside private copies. Publish only to absent destinations or the same session's unmodified regular sibling. Do not adopt foreign files for cleanup. Offer newer unowned Java backups independently. Use standard filesystem, leases and existing atomic staging on all desktops. Record bounded local panic metadata without a project, path, message, stack or source text. Forced exits can bypass diagnostics.

For a missing Examples folder, offer Cancel, restoration from usable flat legacy files or fresh installation. Check the records and destination again before writing. Never destroy user edits or the Electron source.

## Electron UI reference

The running Electron conflict screenshot reference in openspec/changes/exercise-competing-save-recovery/design.md at 4d01b6841 records the dark macOS shared.blue windows at 1200×768, 100% and 900×650, 120%, 2×. The transport precedes Score and the focused 13px Global Score editor. packages/blue-app/src/main/main.ts at ffe494e14 has native Example Library Problem and Example Updates Available prompts. There is no matching recovery offer or repair choice. Use existing native GPUI warning prompts with OS type, focus, icon, button sizing and Cancel or defer first. Preserve Body and editor roles in the underlying windows, without new custom chrome.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
