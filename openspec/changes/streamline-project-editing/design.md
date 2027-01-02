## Context and decisions

Player owns confirmed per-target audio versions. Display differences for the current session only. Never infer a baseline from disk state, project revision, compilation start or a pending request. Preserve held notes and existing live admission checks. A new user Play takes current valid project content. A running pass keeps its confirmed state until the corresponding engine update succeeds or it ends.

Workbench coordinates ordinary buffer settlement through ProjectEditor and ProjectHistory. Use grouped text edits and flush synchronously before dependent changes. Guard the owner, frame, revision, selection and composition. Never apply an operation prepared for a previous revision. Keep invalid input recoverable and surface a reason when a dependent operation cannot proceed. Preserve modal and independent library lifetimes, dirty file protection, permission checks and explicit audio requests. No change to standalone CSD.

## Electron UI reference

At 67496ee60, packages/blue-app/src/renderer/components/workbench/panels/orchestra/use-live-orchestra-apply.tsx exposes inactive audio states. The matched macOS dark Orchestra and Machine captures in desktop-workbench/evidence.md (Phases 255a, 255b and 255c, 2×, 1200×768 at 100% and 900×650 at 120%) and the panel audit supply the prior comparison. Review the user's manual-check.blue Sine Phrase capture with missing fields beside the editor. Keep the established tabs, Body 13/16 fields, muted annotations, focus styling, 28-unit audio control and circular arrow. Intentionally omit idle audio controls, redundant decisions and ordinary Apply buttons, and retain the editable properties above Note Processors. Recheck changed GPUI views and keep any missing fresh matched comparisons explicit.

## Constitution and license review

Original changes under GPL-3.0-or-later within apps/blue. No new assets, runtime, build or packaging dependencies, inventory changes, Node helpers, host services or copied reference implementation. Existing native execution and grants, portable history, XML, project saves, player ownership and audio publication contracts remain in force. Exercise the desktop on macOS and document other platform and physical test limits.
