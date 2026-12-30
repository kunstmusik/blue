## Context

At 9e26a0e7e, Electron’s main.ts confirmRevertProject defaults to Revert and chooseProjectSaveDecision to Save. GPUI 0.3.0 on macOS explicitly sets the last non-cancel button after index zero as initial first responder. On Windows it uses the first button by default and maps Cancel to IDCANCEL. Blue’s Linux prompt selects the Cancel role. See docs/confirmation-dialogs.md for measured macOS assignments and limits.

## Goals / Non-Goals

Prevent accidental discard without changing permission, recovery or other prompts. Preserve labels, guards and persistence owners.

## Decisions

Three-choice questions pass Cancel first, destructive action second and Apply or Save last. Decode the same semantic actions that supplied the buttons. Fail closed on receiver loss or an unknown index. Retain native prompts where available for these questions.

Revert deliberately differs from Electron. Reordering its two buttons moves the risk from Return to Space. Use Blue’s existing in-window prompt on all desktops, retaining the question, detail, Title 2 and Body roles. Its selected Cancel handles Return and Space. Escape always cancels. Use GPUI’s existing prompt slot and restore native construction synchronously before yielding. The project coordinator keeps its snapshot and original owner checks. Closing the frame drops the answer and releases the reservation.

## Risks / Trade-offs

A native responder assignment is not proof of a delivered key. Keep active native key and matched screenshot checks separate from real inactive-sheet inspection and headless GPUI tests. Exercise dismissal, stale edits, detached owners and subsequent unrelated prompts.

## Electron UI reference

At 9e26a0e7e, `packages/blue-app/src/main/main.ts` uses native Revert, Cancel and Save, Don't Save, Cancel questions. The host supplies native dimensions, theme, icons and button placement. The GPUI three-choice orders put Cancel first and the non-destructive affirmative action last. Revert instead uses Blue’s dark, icon-free prompt with Cancel above Revert. Its width is 400 scalable units capped at 95% of the viewport, with a Title 2 question, Body detail and full-width enabled choices. Blue highlights the selected choice with a two-unit focus border.

The macOS probe at this revision inspected six inactive GPUI sheets with synthetic choices and no project. It measured initial responder configuration, including Discard in the old Settings and switch orders. The Mac was locked. No keys were sent. No matched screenshot or active native keyboard result is available. Compare dirty-project close and Revert on the same project at Actual Size, matching viewport, display scale and theme. Record physical key behavior separately on macOS, Linux and Windows.

## Constitution and license review

Original desktop code under GPL-3.0-or-later reuses pinned GPUI and Blue controls. No new runtime, build or packaging dependencies, platform bindings, bundled material or model changes.

## Phase 405 installed Linux input

Use the existing private Xvfb harness and an installed Debian payload. Run simulated keyboard and pointer input through the active X11 app with a disposable Sine project, no devices and no host clipboard. Detect the two or three choice outlines and selected row before submitting a decision. Verify default Return, Space and Escape, explicit Revert, all three close choices by pointer, tabbed choices and unchanged or newly saved marker XML. In Output use a redundant historical PPQ to produce one deterministic warning. Read X11 CLIPBOARD from a second process after pointer selection and Select All. Keep physical input, Windows dialogs and active AppKit sheets separate.

The opt-in probe uses existing host tools plus xclip for observation. It adds original GPL-3.0-or-later test code only and distributes no new binaries or fixtures.

Kit binds traversal in its Root key context before our raw key handler. With a populated workbench behind the prompt, Tab can focus a control behind the overlay. Shadow both traversal bindings only in BluePrompt. The existing handler owns selection, repeat suppression and key release. Once Escape arms cancellation, keep that decision through a change of modifiers on release. Blur or deactivation still clears all held keys. Native sheets retain platform behavior.
