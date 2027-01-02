## Context

Dialog bodies and temporary overlays can bypass window inheritance. Replacing a plain title with styled content can remove its accessible name. Treat the external audit at `da365b7b3` as a lead. Its modified checkout had file-opening failures. Reproduce observations on current source.

## Electron UI reference

At `624653eb1`, packages/blue-app/src/renderer/components/dialogs/ConfirmationDialog.tsx associates a bold Title 2 heading and description with the dialog, then renders Body actions. Check the order and cancel behavior against the closest permission and discard prompts.

Before the typography changes, captured the Electron renderer and a GPUI build from 624653eb1 plus the pending vertical tabs fix. Both used macOS dark mode, a disposable copy of rust/fixtures/sine.blue, 2× display, 1200 × 768 at 100% and 900 × 650 at 120%. Each pass captured Welcome and the same 26 panels, including the Score with the Sine Phrase. Electron measured the Use Tempo label at 12/15 in rgb(154,168,194) and the Score and Project Properties tabs at 13/16 in both sizes. GPUI’s tempo checkbox label stands out from the smaller meter text at both widths. Its dock labels and active underline have different spacing. Retain the GPUI transport icons, hover close control, independent layout zoom and compact header strategy. The native macOS menu, additional tool surfaces and physical Linux and Windows fonts need separate evidence.

Compare role dimensions before device rounding. Record snapped line heights separately because a 7.5-unit scaled line may remain fractional at 2×. Test requested family, weight and inherited color at the last nested label. GPUI’s test font system cannot prove which physical face a platform chose. For native rendering use the existing visual harness and native font checks, with platform limitations recorded.

## Goals / Non-Goals

Apply the Body baseline and semantic title and hint roles to dialogs and transient content. Preserve window behavior, document state and authored content.

## Decisions

Use a shared Body content root and a Title 2 heading for major dialogs. Capture the plain accessible title before styling if Kit derives it from a string. Check existing Linux prompt styling before changing it. Allow wrapping and scrolling with 4-unit gaps and 12–16-unit insets. Leave modality, ownership, defaults and permission decisions intact.

Kit derives the accessible name on the final title call. A second styled title can erase it. Prove the accessible name and visible heading together before adopting a common builder.

## Risks / Trade-offs

Probe overlay roots separately from their launchers. Use Body for ordinary messages, previews and values, monospaced Body for code, Callout for secondary hints. Inspect matching completion spans and documentation without changing selection. Preserve preview hit behavior and avoid logging project or permission content.

## Constitution and license review

Original GPL-3.0-or-later GPUI work using existing fonts and dependencies. Electron supplies visual references only. No new runtime, build or packaging dependencies, Node services, native bindings, assets or notices. Use shared GPUI paths on macOS, Windows and Linux and report platform gaps separately.

## Implementation boundary at 92d8cc222

The checked Kit 1.0.0 dialog builder replaces its private accessible title on each title call. A styled element cannot carry that name. Retain the built-in accessible headings while adding the Body root. Check both roles in the accessibility tree and the appearance before closing the heading task. The pinned input controls supply their own code completion and button tooltip internals. Track those apart from Blue's own tooltip closures. This work does not change modality, permission decisions or window ownership.

The extended trace used a throwaway instrumented build at two viewport sizes and four zoom levels. It exposed very short FTable fields at 300%. Address that in the rendered audit and repeat against unmodified Kit. The matrix has a controlled converter and notification sample, not every dialog or permission state.

## MIDI Import column fit

The [Phase 335 comparison](../../specs/desktop-workbench/evidence.md#phase-335-midi-import-grouping) and the repeated GPUI preview at `5f1edb878` show the default Note template cut off after `<VE` at 900×768 and 100% in dark mode at 2×. Even the Electron reference loses the end of the token. Rust should display the whole default on both rows, keeping Body text, monospace input, stream and Trim checkboxes, range, instrument field and headings aligned. Retain keyboard and scroll access for smaller logical viewports, focus and disabled states. Leave project data, import validation, grouping, actions and control heights unchanged. This is an original layout correction under the existing license.

## Compact input alignment

At 9950f67e1 the MIDI Import preview at 1200×900 and 900×768 (macOS, dark, 100%, 2×) shows the digits and note template about four logical units below center. Compare the Phase 335 Electron captures and `packages/blue-app/src/renderer/components/workbench/panels/MidiImportStreamTable.tsx`, which uses Body with four units of vertical padding. GPUI Kit 1.2 supplies eight fixed pixels of editor padding even with a one-row textarea. Keep the 26-unit field, Body 13/16 and the template's monospace face. Use the same treatment for other compact single-row textareas while preserving each frame's height, authored widgets, multiline editors and tab-preserving paste. Retain the full default template. Original Rust styling within the existing license, with no dependency, packaging or service changes.

## Opcode list category fit

The [Phase 335 editor comparison](../../specs/desktop-workbench/evidence.md#phase-335-csound-completion) and a new dark GPUI 2× capture show the fixed-width completion list clipping the meaningful end of Signal Generators:Basic Oscillators. Preserve the label and monospace role. Prefer the specific category in the compact list and retain the full hierarchy in documentation and hover. For unusually long labels preserve the opcode and avoid displaying a misleading partial category. Keep matching, ordering, selection, edits, documentation and all non-opcode completions intact. No new assets or dependencies.

## Phase 351 permission and offline dialog actions

The focused macOS GPUI run at `5e5482c77` plus the pending checks passed all four dialog cases. The combined run included other panel and MCP cases, with 40 passed and two ignored. Use `pnpm rust:ui:test` with each filter below. The tests use disposable projects, a counted continuation for script requests, a local MCP client with a fake credential store and simulated offline workers.

- At 480×420, `nothing_runs_until_the_user_allows_it` and `nothing_happens_before_yes_and_each_choice_lasts_as_it_says` check the accessible dialog name, Body messages and all three action labels. Only Don't Allow starts focused. Enter and Escape refuse, and pointer choices retain their existing scope.
- At 900×420, `freeze_progress_cancel_waits_for_the_worker_before_dismissal` checks the Freeze item status and Cancel action. A click requests cancellation. The dialog stays open through Escape until the worker answers.
- At 900×420, `render_and_csd_export_keep_cancel_visible_and_restore_focus_after_close` checks Render to Disk and Generate CSD to File. Escape requests cancellation, Cancel reports disabled while waiting, Close appears after the worker responds and Escape returns focus to Output. No output file is published.

The shared probe checks the accessible button role and name, visible nonempty control bounds inside the dialog and viewport, and the nested Body 13/16 Regular label with Roboto and the intended foreground. The first MCP run exposed a fixture error. Initializing Kit twice let the registry observer restore its stock colors. Opening the project in the configured test app preserves Blue's palette and fake credential store. Production permission handling and styling are unchanged.

A control inside the viewport can still truncate text. The checks leave full glyph and long-message visibility, Kit's plain title metrics, screen reader speech, Linux prompts and matched cross-platform screenshots at each zoom and display density open. See the [earlier permission captures](../../specs/desktop-workbench/evidence.md#phase-335-permission-surfaces) and [custom heading checks](../../specs/desktop-workbench/evidence.md#phase-344-dialog-headings).

## Code Repository discard actions

Run `pnpm rust:ui:test dismissal_confirms_pending_buffers`. The headless macOS test at `da39aa7cc` plus the test changes passed. The combined Code Repository, script and MCP permission, Freeze and export checks passed 23 cases. The installed engine opcode test remained opt-in.

The Code Repository editor has a named Title 2 heading. Its discard prompt has a separate accessible dialog name and Body message. At 480×720 and 200% zoom, Keep Editing and Discard Changes wrap onto separate rows within the second dialog and viewport. The test checks button names, roles, nested Body metrics, family and foreground. Only Keep Editing starts focused. Enter, Escape and clicking Keep Editing return focus to the editor with the pending name and code intact. Clicking Discard Changes closes both dialogs and leaves the saved repository unchanged. The keyboard check sends key-down and key-up because Kit activates the focused button on release.

This extends the simulated checks only. Full glyph visibility, Kit plain title metrics, other forms, native Linux checks and screen reader output remain open. The test uses the existing desktop dependencies and changes no application behavior.

## Simulated Linux prompt

`pnpm rust:ui:test prompt::tests:: -- dismissal_confirms_pending_buffers` passed all ten cases on macOS with the GPUI test backend. The test installs Blue’s Linux fallback directly. In `narrow_zoom_reveals_last_cancel_and_scrolls_detail`, a 32-unit rem and long CSD path exercise the Title 2 heading and Body detail. The AccessKit tree identifies Review files as the focused dialog and Cancel as its active button at 450×360 and after resizing to 400×300. Page Down reaches the end of the detail. Tab selects First and Shift-Tab returns to Cancel. Both selected rows stay inside the scrollable choices area, and Enter returns the original Cancel index.

The checks use existing text probes and leave application code unchanged. They do not measure the button glyphs or establish physical Linux rendering, window manager behavior or screen reader speech.

## Phase 351 managed overlays

Use a controlled catalog and real Kit editor for the constrained completion list and subsequent opcode hover card. Verify popup-specific content and bounds, rendered dismissal and continued editor focus. For the managed All Notes Off hint, isolate the actual control near a right edge and observe its accessible description, popup role and painted background independently. Keep the label probe on Blue-owned text. Kit's internal match styling, plain hint text and native accessibility output require separate observations. No runtime or dependency change.

## Phase 374 populated audio repair

Extend the [Phase 143 comparison](../../specs/desktop-workbench/evidence.md#phase-143-project-audio-repair-and-import) with two unresolved paths and a staged replacement. At `1a0534d9c`, Electron's `MissingAudioAssetsModal.tsx` supplies table structure and a bold Title 2. GPUI renders a flat list of identically named Browse buttons and uses weight 500 for column labels. Give actions the original path in their accessible name so users can identify each target without table navigation. Use the desktop Headline role for column headings and keep standard Body controls including compact row actions. Electron uses medium headings and Callout row actions.

Exercise the scoped GPUI layout probe and AccessKit tree at 1200×768 and 100% and 900×650 and 120%. Confirm the row actions fit inside the list and the footer stays reachable. Clear and Escape must leave the original references and history untouched. Use a disposable audio root, simulated picker and existing GPUI dependencies. Fresh matched screenshots, screen reader speech and physical devices remain unverified.

## Phase 374 Score ruler form

Extend the [Phase 241 comparison](../../specs/desktop-workbench/evidence.md#phase-241-smpte-editing). Electron's `RulerConfigDialog.tsx` names each format selector separately. GPUI exposes only the current value, which can be the same for both rulers. Check the selected values with both rulers set to Time, the secondary checkbox and a staged drop-frame rate at 900×650 and 120%. Preserve selected values in the accessible names and visible Body text. Verify the local draft still cancels without changing the project. Keep the existing named heading, Kit dialog ownership and command routing. This uses simulated input and the test accessibility tree.

Run both focused suites with `pnpm rust:ui:test workbench::missing_audio:: -- workbench::timeline::timing::`. The tests first reproduced Roboto 13/16 at weight 500 on Original File and the checkbox name Enabled without a ruler identifier. After the changes all 25 cases passed on the macOS test backend.

## Phase 389 Dialog names and zoom

At cefe4333b the historical `packages/blue-app/src/renderer/components/workbench/panels/tools/FTableConverterModal.tsx` connects its heading to the dialog with aria-labelledby. The [eight paired states](../../../apps/blue/audit/README.md#ftable-converter-zoom-comparison) use the real empty forms with input and output placeholders in dark mode at 1200×768 and 900×650, 50–300% zoom, macOS 1× offscreen and isolated Chromium. Preserve readable code lines through scrolling even when this places the final action below the initial viewport. Electron compresses the fields until the code is clipped.

Kit 1.2 names the outer Dialog from its final plain title only. Use a single plain title on migrated editors where a custom heading left the dialog unnamed. Preserve close guards, scrollable forms, draft lifetime and cancellation. Test the actual modal role, name, reachable actions and pending state. Keep the built-in title metrics confined to the Kit slot. Original code, existing dependencies and notices.

At the same reference revision, CodeRepositoryDialog, ScoreManagerDialog, NoteProcessorChainDialog, ClipsDialog, LibraryImportDialog, BlueShareDialog and both SysEx import dialogs associate the modal name with the visible heading using aria-labelledby. The Rust forms instead use Kit’s plain title to name the modal. Keep the edited item or deletion target accessible in the body so long authored names cannot consume the fixed title area. Reserve the actual client frame and Kit margins when measuring room for Close. A narrow read-only preview must still provide a close action. Keep the nested Score Manager alert separate. Recheck dirty dismissal, incomplete publication, cancellation and the small-window bank list after moving titles.

## Service subheadings in Settings

The [native audit](../../specs/desktop-workbench/evidence.md#native-macos-export-and-preview-checks) found two unnamed MCP headings. Reuse the same text for the level-two heading's accessible label and visible child in the shared MCP and OSC helper. Keep the page heading at level one. For Settings, retain the headings in `packages/blue-app/src/renderer/components/settings/McpSettings.tsx` and `OscSettings.tsx` and Blue's active-project permission section. This changes accessibility metadata only. Layout, visible text, theme, service activation, permission state, dependencies and GPL distribution obligations stay unchanged.

## Permission message access at high zoom

The Mac check at 300% exposed only the named dialog and actions in the accessibility tree. Scrolling the inner message list to its limit left a wrapped command argument behind the outer body clip. Use Kit's existing scrolling dialog body for the full set of paragraphs. Keep each paragraph at its natural height and expose its existing display string as a label. The fixed footer, initial refusal, sanitization, preview limits, permission scope and cancellation stay unchanged. This applies to the shared script and MCP choices. The Rust-specific prompts have no matched Electron surface in the Phase 404 comparison below. No dependencies, copied source or license changes.

## Phase 404 permission and diagnostic comparison

The [two-width study](../../../apps/blue/audit/dialogs.md#permissions-and-import-errors) pairs the historical Project Information panel and MIDI Import validation with the corresponding GPUI views at 1× and 100%. The report identifies GPUI-only script prompts and Settings separately. Keep all four Withdraw actions visible, wrap the longer explanations and retain refusal focus. A zero instrument ID leaves both rows editable and identifies the affected stream. Keep the GPUI warning treatment and complete template. The offscreen checks do not establish native menu wording, physical keyboard or assistive technology behavior. Original audit code under the existing GPL-3.0-or-later scope reuses the installed test tools and existing assets without new dependencies.
