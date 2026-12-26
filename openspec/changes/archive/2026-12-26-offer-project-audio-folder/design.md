# Design

## Context

The desktop currently binds a canonical audio directory at launch only. Java Blue 3ca3f405, blue-projects/src/main/java/blue/projects/actions/OpenProjectAction.java, checks dependencies after opening. The Rust host requires explicit audio authorization even for discovery.

## Goals / Non-Goals

Reach existing repair from ordinary Open and allow declining without affecting the document. Leave CLI grants, recovery files, media formats and script grants independent. Do not search outside the chosen root or persist a grant.

## Decisions

- Finish project recovery and abandoned CSD review before asking for audio. The owning workbench requests a folder only for a saved editable project with repairable references and no existing root. Unsaved recovery sessions have no eligible file. Missing Audio Assets can retry a declined request.
- Reuse the native prompt and folder dialog. Offer the project directory as a starting location only. Resolve and validate the selected directory on a worker. Use the same relative path semantics as the launch grant. A chosen alternate folder supplies the base for relative paths. Absolute paths must still resolve inside it.
- Reject stale project, revision, file and window replies. Serialize pickers and ignore competing modal work. Save As revokes the session grant for all outstanding scans. Revert preserves only a launch grant. Interactive access ends with the replaced session. The folder picker does not update global folder memory. Refresh media observations and invalidate previous generation without running scripts. Reuse existing cancellable discovery, file identity checks and the single Relink Missing Audio command.
- Manual and automatic scans run without a modal until results arrive. A competing prompt, including a completed project decision, invalidates the reply. A manual check with no unresolved files reports this directly.
- Keep replay, undo and save independent of authorization. A failed or cancelled choice cannot publish a root or an edit.

## Risks / Trade-offs

A project with healthy references also needs permission before Blue can determine that the recordings are available. A declined prompt leaves the project editable. The host reports inaccessible files as unresolved, so the user can replace them with an authorized recording.

## Electron UI reference

At 96437dd9d, packages/blue-app/src/renderer/components/workbench/panels/MissingAudioAssetsModal.tsx provides the repair table. Phase 143 capture observations in desktop-workbench evidence used the absent.wav Track on macOS dark at 2×, 1200×768 at 100% and 900×650 at 120%. Retain the centered 80% width table, Browse, conditional Clear, Cancel and OK, existing typography and focus. Electron has no equivalent grant prompt. GPUI uses native controls for Cancel and Choose Folder…, then a single folder picker. The platform owns typography, focus, dimensions and keyboard behavior. No custom icons or disabled states. Fresh matched screenshots remain unverified.

## Constitution and license review

Original GPUI code under GPL-3.0-or-later. No copied sources, new runtime, build or packaging dependencies, helper operations, Node requirements, assets or notices. Reuse the existing cross-platform GPUI and rfd abstraction on macOS, Linux and Windows. No new platform bindings. The portable model remains independent of I/O. Local audio grants cannot grant script execution. Check native picker behavior separately from simulated tests.
