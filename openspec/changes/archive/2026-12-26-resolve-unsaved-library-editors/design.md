## Context

Phase 230j extends the Phase 230d owner coordinator. Revert replaces a project. Ordinary Open uses a separate window or focuses the existing owner and does not retire drafts.

## Electron UI reference

At 951735642, packages/blue-app/src/main/main.ts (confirmLibraryDraftTransition) requests a native warning with a singular or plural dirty count, Save All, Discard and Cancel. packages/blue-app/src/main/unified-library/editor-session-service.ts saves sequentially and stops on the first failure. Follow the existing GPUI project close prompt with Cancel, Discard and Save All in native prompt order for AppKit focus. Native platform controls own sizing, icon, text styling and focus on macOS, Linux and Windows. No custom typography or panel layout. Compared native confirmation harness captures with a two-editor count, dark macOS at 2× scale, 1200×768 and 100% zoom. Both sheets are 260 points wide with three stacked actions. The GPUI detail wraps to four lines to explain the separate project save. Electron showed a warning icon and the unbundled GPUI example omitted the icon. Native button order follows the source. A complete installed interaction and keyboard check remains open.

## Decisions

- Each project owner holds one continuation for close, Quit or Revert. Validate the prompt against the owning window, project snapshot and library draft before acting. Dropping the continuation stops Quit. Cancel keeps drafts. Explicit Discard abandons those drafts independently of the later project decision.
- Save active then parked drafts, stopping on any failure. Keep successful writes and never retry an unresolved write automatically. Reuse the existing guarded SQLite worker and the project definition command. Saving a shared definition can make the project dirty and never authorizes a file save.
- Retain the existing in-flight, composition, revision and conflict guards. Keep draft data intact on cancellation and surface failures for manual resolution. Verify against isolated database profiles and simulated prompts.

## Risks and rollback

Delayed replies can outlive a panel or race edits. Compare request, values, host and project identity on completion. Preserve new edits while acknowledging confirmed writes. Roll back the lifecycle hooks and draft coordination together without a data migration.

## Constitution and license review

Original GPL-3.0-or-later desktop Rust informed by Electron behavior. No new runtime, build or packaging dependencies, Node services, helper responsibilities, assets or notices. Existing GPUI and native library services remain the platform boundary. Project mutations continue through typed history with unchanged grants and XML.
