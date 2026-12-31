## Context

Before this change the Add AudioClip picker exits at ImportGrant::capture on a saved project without a grant. Discovery cannot authorize a project containing no references. Phase 331 extends the Phase 251a project itself. Phase 332 owns the two-way exchange and audio comparisons.

## Electron UI reference

At ef0444983, `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas.tsx` puts Add AudioClip below Add SoundObject. It creates a four-beat placeholder at the clicked position. Rust keeps its validated WAV selection and explicitly scoped local access before publication. Reuse the existing folder question with Cancel first and Choose Folder… second, then the project audio folder picker and recording picker. Keep the existing control typography, focus and disabled treatment. For the first import, explain which folder to authorize based on Copy Imported Media.

Compared retained macOS dark sine.blue Score captures from the ecbd0b403 Electron refresh and the Kit 1.2 GPUI audit at Retina 2×, 1200 × 768 at 100% and 900 × 650 at 120%. Both place layers under tempo, meter, markers and ruler and wrap transport at the constrained size. Rust keeps the management gear and compact bordered tabs. These views show Score layout, not the native picker. The previous Electron Welcome study stopped at nested PianoRoll insertion. Keep that comparison open and distinguish simulated clicks and prompt responses from physical use.

## Decisions

Timeline owns the original placement, window, selection, project, prompt epoch and cancellation token. Workbench serializes pickers. Defer to startup recovery and cleanup while their checks are pending. Before selecting the directory and again before granting it, validate ownership, active target, drafts, revision, file identity by project path and window state. Release the picker slot even on cancelled or stale responses. The grant belongs to the session, independently of the undoable clip. With copying enabled, check the chosen directory against the canonical project directory on the worker before granting access. With copying disabled, the authorized recording directory can be external. File selection still goes through the ordinary import and copy checks. Leave drops, automatic discovery and CLI startup unchanged.

## Verification

Start with Welcome, add both assignments, reorder a group and a populated layer, enter the nested notes, pattern, tempo and meters, and exercise history. Continue from the first reopen with Master automation and a generated external WAV on the empty Track. Confirm a project-relative copy, undo and redo, save, edit and undo to clean, close and reopen through Welcome. Verify both generation profiles against the actual local grant. Keep the paired comparison under exchange-authored-composition.

## Constitution and license review

Original GPL-3.0-or-later Rust changes, existing Blue fixture generator and disposable files under LICENSING.md. No new assets, dependencies, services, build or packaging tools, Node requirement or helper responsibility. Preserve project history, host ownership and Principle IV. No scripts, engine or devices in ordinary checks.

## Risks / Trade-offs

Declining folder access must not add a placeholder or confer access. Folder authorization only lasts for this project session. Stale results cannot authorize a replacement project. Reverting this change leaves existing recordings readable through folder consent on open.
