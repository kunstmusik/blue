## Context

Phase 244. A composer should be able to choose a file before deciding what to do with the current window. Separate Open for Editing and Open Another Copy commands invite accidental competing writers and bypass that decision.

## Decisions

Resolve project identity before presenting destination choices. Use the existing serialized opening queue and active project owners, including the main owner of a detached frame. Identify files with native identity and the existing path checks. A same-name file in a different directory is a different project. Read and validate a new file before offering a replacement. No failed or cancelled request may retire a document.

A single new file replaces Welcome directly. In a populated project, offer Cancel, Open in New Window and Replace Current Project. For a batch, offer replacement at most once, explain that additional new projects open separately, coalesce repeated selections and process errors and recovery questions in order. A failed file must not prevent the other files opening. Cancel a switch to skip that item. Cancel the destination question, a dirty close or a save picker to stop the remaining batch. A switch changes focus only. Pin later questions to the originating owner and name it. A read-only owner remains read-only. Keep standalone CSD windows separate.

Reuse the project close coordinator for replacement, including unsaved drafts, Save As, user-library decisions, detached windows, media workers and playback. Keep both the current owner and the proposed file under review until handoff. Revalidate file, owners, source, edit state and destination across every asynchronous boundary. An old answer cannot switch to a replacement project. A changed candidate must be checked again before the current owner is retired. Cancel, invalid text, write failure and conflicts preserve the current project. Never carry credentials, script grants or media roots from one project to another.

No automatic discard, overwrite or duplicate editable copy. Keep the existing .blue~ recovery and media confirmation sequence and use the normal startup path after publication. Retain explicit New Project behavior and CLI modes.

## Electron UI reference

At bce60d4a8, packages/blue-app/src/main/application-menu.ts offers Open Project with CmdOrCtrl+O and an independent Open Example Project entry. Compare the captured File menu model and sine project in dark macOS at 1200×768 and 100% and 900×650 and 120%, 2×, from the Phase 241 baseline. Rust owns the destination decision. Use native prompt text, Cancel and explicit verbs. Keep desktop accelerators, ellipsis, focus and system menu conventions. Check both Welcome and project windows.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
