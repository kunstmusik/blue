## Context

Phase 233. Closing one Track editor can publish unfinished text from another window. Commands may refuse pending text without guidance, and cleanup has several triggers.

## Decisions

Apply in a Track close prompt takes only its own durable instrument changes in one history entry. Cancel preserves local edits. Discard drops only closing text. Save still handles every valid draft. Keep live Apply to Audio explicit and distinct from closing, local text undo and file Save. Leave uncommitted text, local history, IME and focus under the owning editor. Verify prompt identity, revision and pending edits again before mutation. Exercise one intent with pending inline or competing fields. Consolidate shared lifecycle transitions without broadening publication. Use existing test harnesses for detached owners and worker retirement.

## Electron UI reference

The existing macOS Electron captures at 4d01b6841 in openspec/changes/exercise-competing-save-recovery/design.md show shared.blue at 1200×768 100% and 900×650 120%, 2× dark, focused Global Score at 13px with 18.2px lines under the transport. packages/blue-app/src/main/main.ts handles save prompts. There is no matching detached Track close dialog. Keep the existing native warning icon, OS sizing and Cancel first. Put Apply last after Discard so GPUI on macOS does not initially focus Discard for Space. Explain the scope of each action. Preserve existing Body and control roles elsewhere.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.
