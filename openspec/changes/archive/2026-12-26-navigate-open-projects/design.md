## Context

Phase 230e follows Java Blue 3ca3f405 BlueProjectManager.selectNextProject/selectPreviousProject and OpenProjectAction for wraparound, duplicate focus and multiple selections. Preserve separate GPUI project windows and one history per session.

## Electron UI reference

At 383a03518 packages/blue-app/src/main/main.ts opens the first selection from Open Blue Project. packages/blue-app/src/main/application-menu.ts supplies File and Recent Projects. Electron lacks this multiple-project workflow. The recorded macOS dark Welcome screenshot comparison at 6023eadc5 (1200×768 at 100% and 900×650 at 120%, 2× display) places New and Open under the title below transport. Keep both actions, folder icon and keyboard order. Use existing native menu typography and sizing and the existing Body menu rows elsewhere. Add Open Another Copy beside Open and Previous/Next Project before closing commands. Keep picker and warning controls platform-native. Verify native focus and menu layout separately.

## Decisions

- Enumerate live main project roots at dispatch. Sort by owner creation identity, skip detached panels, standalone sources and failed sessions. Forward actions from floating frames. No persistent registry or path cache to invalidate on Save As or close.
- Compare regular files on a worker through the existing same-file library. Recheck initiating view and project list after asynchronous work. Prefer editable sessions. Open Another Copy reads fresh disk contents with independent grants, history and save conflict checks. It does not copy unsaved drafts.
- Sequence interactive batches in one application queue. Await native window creation, recovery and the optional audio-folder decision before the next file so competing batches see the published editor. The queue releases on startup completion or a closed owner. Closing the source cancels its remaining work. Failed creation reports the file to the source. Project warnings share the native question lease with recovery through dismissal.
- Bind a selected project symlink to its checked .blue target for identity, recovery and Save. Retargeting the link later cannot change the edited file.
- Await one recovery decision or error at a time. Reserve the first new Welcome path until the batch finishes so the original view owns every prompt. Resolve that path again after competing window and file changes. Explicit backups and failed reads retain the existing recovery checks. A .blue alias resolving to a .blue~ is refused before owner selection or loading. An arbitrary hard link has no canonical target name, so this suffix check cannot classify one by another name. Never grant access to an audio root or runtime through a selection.
- Keep existing GPUI, rfd and same-file behavior on macOS, Linux and Windows. No additional OS bindings. Native multi-selection, alias behavior, focus and detached frame dispatch need platform checks.

## Risks and verification

An unavailable file cannot establish identity and must use ordinary error and recovery handling. File changes after opening remain subject to existing publication checks. Exercise aliases, competing edits, mixed results, stale views and wraparound with temporary files and simulated windows. Roll back the desktop routing and menu additions together without data migration.

## Constitution and license review

Original Rust in the existing GPL-3.0-or-later desktop scope. Java and Electron inform behavior only. No new runtime, build or packaging dependencies, Node services, bundled assets, notices or third-party source. Preserve the document model, typed history, native host boundaries, recovery leases and independent runtime permissions.
