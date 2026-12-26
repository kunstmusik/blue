# Design

## Context

At da365b7b3, GPUI 0.3.0's X11 and Wayland window implementations return no native prompt. The reported white panel and vertical choices match the renderer in GPUI's `src/window/prompts.rs`. It enumerates buttons correctly and stops propagation on click, with no explicit full-window mouse occlusion or keyboard navigation. In Blue, `apps/blue-gpui/src/workbench/files/close.rs` assigns Cancel, Don't Save and Save indices 0, 1 and 2. Only 2 can request publication. Existing tests in `workbench/files_test.rs` supply answers directly.

The Linux failure is reported, not independently reproduced. Distinguish an undelivered click from a rejected reply. Compare real down/up on each choice over empty content and over Score, splitters and editors. Observe button bounds, focus, background capture, response index, prompt removal and the close decision. A hit passing through to the timeline could start a gesture or change focus before click. A delivered answer may instead fail the nonce, revision or draft check in `project/draft.rs`, the owning window check or `close_ready`. Check whether a new prompt appears immediately after dismissal. Do not infer a mapping error from the screenshot.

## Goals / Non-Goals

Make choices reliable across Linux in-window prompts. Keep the existing close coordinator and file safety rules, including concurrent work in `unify-project-open`. No new project command, file format or permission.

## Decisions

Fix the first demonstrated failure at its owner. For fallback input apply a shared Blue prompt through GPUI's `App::set_prompt_builder` after desktop configuration in `apps/blue-gpui/src/main.rs`, before the first window. Limit production installation to Linux because this hook bypasses native prompts. Enable it explicitly in interaction tests on any host, retaining native-answer tests. Leave macOS and Windows routes unchanged. Avoid toolkit forks, platform bindings and per-call dialog replacements.

Use `PromptHandle::with_view` to retain GPUI's window ownership, response channel and prior focus restoration. Give the overlay a full-window occluding hitbox, stable button identities and a single focus scope. Check independent window capture listeners and global shortcuts too. Keep choices visible while long detail scrolls or wraps. Use desktop semantic colors, Body and control roles, rem metrics and visible focus. Deliver the original index once on valid activation. Scope Escape to an explicit cancel action. Never assume index zero or the last button is safe in unrelated prompts. Avoid default destructive choices, key-repeat activation and delivery to the next owner.

The presentation layer only emits an answer. Keep owner, revision, draft and outstanding request checks before any transition. Verify GPUI clears its prompt before continuation. If timing or a harmless focus change causes rejection, correct that transition without weakening stale checks. Reject competing requests and release pending state on abandonment. Exercise a second request after Cancel. Keep Save As, conflict handling, recovery, library decisions and worker shutdown in their existing owners.

## Risks / Trade-offs

A shared Linux renderer also affects confirmations with different action counts, order and consequences. Cover an acknowledgement, a permission prompt and a multi-choice Open decision. Restrict any rollback to presentation and preserve the conservative close checks. Keep Linux X11 and Wayland runtime results separate from simulated clicks and other platform checks.

## Electron UI reference

At da365b7b3, `packages/blue-app/src/main/main.ts` in `chooseProjectSaveDecision` requests a native question with Save (default), Don't Save (destructive) and Cancel (dismiss). Electron uses the basename. Blue supplies the full path to distinguish owners and keeps the caller's order. The reported Linux screenshot shows Cancel, Don't Save and Save stacked under a wrapped example path. Viewport, scale, zoom and compositor are unknown. Before implementation capture the running Electron baseline and current GPUI on a disposable edited example. Record theme, icons, order, size, focus and interaction at matched normal and constrained widths, display scale and zoom. Compare the repaired state before delivery. This planning review has no fresh captures.

## Constitution and license review

Original Blue work under GPL-3.0-or-later. GPUI 0.3.0 is an existing API reference. No third-party implementation or assets copied, no new native service, runtime, build or packaging dependencies, Node requirement or helper expansion. Notices, distribution, portable model, history, host grants and release defaults remain unchanged.
