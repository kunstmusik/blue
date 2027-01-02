## Context and decisions

Player owns confirmed per-target audio versions. Display differences for the current session only. Never infer a baseline from disk state, project revision, compilation start or a pending request. Preserve held notes and existing live admission checks. A new user Play takes current valid project content. A running pass keeps its confirmed state until the corresponding engine update succeeds or it ends.

Workbench coordinates ordinary buffer settlement through ProjectEditor and ProjectHistory. Use grouped text edits and flush synchronously before dependent changes. Guard the owner, frame, revision, selection and composition. Never apply an operation prepared for a previous revision. Keep invalid input recoverable and surface a reason when a dependent operation cannot proceed. Preserve modal and independent library lifetimes, dirty file protection, permission checks and explicit audio requests. No change to standalone CSD.

## Electron UI reference

At 67496ee60, packages/blue-app/src/renderer/components/workbench/panels/orchestra/use-live-orchestra-apply.tsx exposes inactive audio states. The matched macOS dark Orchestra and Machine captures in desktop-workbench/evidence.md (Phases 255a, 255b and 255c, 2×, 1200×768 at 100% and 900×650 at 120%) and the panel audit supply the prior comparison. Review the user's manual-check.blue Sine Phrase capture with missing fields beside the editor. Keep the established tabs, Body 13/16 fields, muted annotations, focus styling, 28-unit audio control and circular arrow. Intentionally omit idle audio controls, redundant decisions and ordinary Apply buttons, and retain the editable properties above Note Processors. Recheck changed GPUI views and keep any missing fresh matched comparisons explicit.

## Constitution and license review

Original changes under GPL-3.0-or-later within apps/blue. No new assets, runtime, build or packaging dependencies, inventory changes, Node helpers, host services or copied reference implementation. Existing native execution and grants, portable history, XML, project saves, player ownership and audio publication contracts remain in force. Exercise the desktop on macOS and document other platform and physical test limits.

## Keyboard history after phrase editing

On 7f0307a09fff, the inspector retained focus after Return and the input
guard swallowed Undo. Refocusing the score text could instead replay an
already published keystroke locally and schedule it as a fresh change.
Kit owns uncommitted typing. On publication the retained score input
resets its local history while keeping selection and scroll. A local
Undo back to baseline can leave Redo behind, so remember local input
activity through the next draft rebuild. A clean score or property
field may continue into project history only for an adjacent single
record affecting that same placement. Identify it from the typed
inverse, including the displaced fields, without parsing display labels.
Other local inputs, composition, competing drafts and dialogs stay isolated.
The model predicate adds no serialized fields or dependencies. It is
original GPL-3.0-or-later code in the existing portable crate.

The manual test also showed a redundant underline on the active Score
mode. Keep its existing text role, weight, selected fill, pressed state
and keyboard focus ring. The historical ScoreToolbar uses a selected
background and brighter text. Other tab edge indicators are unchanged.

## Focused project fields

When a retained Title, Global Orchestra, Global Score or Tables input
publishes a new baseline, retire Kit's local history and preserve the live
selection, folded lines and scroll offset. Keep unpublished typing local.
Record the single changed field before combining view invalidations. The
focused input may traverse a project step only when that step belongs to
this field alone. Preserve the scope on replay. A different editor or a
compound step must use the existing project history controls.

Do not reset a global code buffer while the composer is choosing a
completion. The text group retries at the same half-second interval while
the list stays open. Kit dismisses the menu before inserting a choice, so
acting on dismissal could commit a partial word. Each retry checks the
project, revision, prompt, window and focus again. Typing replaces the
group and cancels its timer. Blur and explicit project commands retain
their existing settlement rules.

## Project window titles

The macOS close test at ee9e06d72 showed an edited close button with no
change to the filename in the title. Other desktops used an asterisk.
Use the three exact project titles from the behavior of
`packages/blue-app/src/shared/window-title.ts` on every desktop. Preserve
the read-only suffix for previews, native document path and macOS dot.
Derive a new project's title from its missing path, independently of
whether its history has edits. Reuse the frame's existing title style.
Keep the packaged Linux checks strict for the current build and account
for older titles when exercising a previous version during rollback.
