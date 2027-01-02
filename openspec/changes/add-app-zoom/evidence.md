# Phase 6.5 app zoom verification

Checked December 18, 2026 on macOS with the [locked GPUI app](../../../apps/blue/Cargo.lock). The [design](design.md) records the Electron reference and the GPUI 0.3.0 and GPUI Kit 1.0.0 sources. This change uses existing dependencies and assets under the [app's recorded licenses](../../../apps/blue/README.md#provenance).

## Blue Live source at 200%

In [Develop on ef7654ac6](https://github.com/kunstmusik/blue/actions/runs/53239073941),
the [Linux](https://github.com/kunstmusik/blue/actions/runs/53239073941/job/164869868519)
and [Windows](https://github.com/kunstmusik/blue/actions/runs/53239073941/job/164869868413)
headless checks both measured a 122 px editor at y=428 inside a 123.5 px
viewport starting at y=438.5. At the end of the scroll, 12 px of bottom
padding displaced the first 10.5 px of the editor. A macOS simulation
reproduced the same clipping with 124 px of available height.

Keep the existing 1200×768 and 900×650 cases. The additional regression
uses measured window chrome to leave 123.5 px of Live Space at 200%.
It scrolls from outside the visible editor and checks all four edges.
A coincident bottom edge is valid. GPUI's point containment excludes
the bottom edge, so the test compares the rectangle boundaries directly.
Independent review also called for verifying the actual source viewport
against two rendered line heights. These are simulated layout checks.
The earlier matched screenshots cover the idle grid, and a matched
native 200% capture of the occupied editor remains unverified.

All 38 Blue Live checks passed on macOS arm64 with the locked desktop
toolchain. This includes the 50% script editor test and the short 200%
case with the caption and the two-line source viewport both contained.
The test uses the same prepaint measurements as the 50% case.

## Ownership and geometry

- [App state](../../../apps/blue/src/zoom.rs) owns the validated percentage and the unscaled UI and monospace sizes. Install after theme initialization and before opening any roots. A command computes both sizes from the baselines. The theme observer adopts externally changed sizes and ignores its own updates. Kit prepares each window's rem from that theme on every frame. Device scale, host window bounds and native OS prompts remain platform-owned.
- The [writer](../../../apps/blue/src/zoom/preferences.rs) queues only changed levels, including reset. One worker stages, syncs and replaces the user file in order. Failed writes report to stderr and leave the active scale in place. Normal shutdown closes the queue and joins the worker. Closing a secondary window leaves it running. No Electron preference import.
- The [workbench](../../../apps/blue/src/workbench.rs) uses rems for text, controls, icons, spacing, the toolbar and status strip. The 11 px application text minimum applies to unzoomed design sizes. Monospace sizes use the theme's separate baseline. The project selector resolves one two-rem height for paint and hit testing. The form reveals the focused caret on navigation or reflow without continually overriding manual scrolling.
- Dock sizes in Kit use absolute pixels. Keep the preferred size and the scale at which the user resized it. Constrain the projection to the current viewport and recover the preferred size when room returns. Layout reset drops these preferences for the current layout only. An active drag ends on a zoom change. Release GPUI's drag and send a motion without a pressed button to clear Kit's private dock resize tracker. No drop or click is generated.
- Blue retains one-pixel separators. Kit still owns a 100 px dock minimum, 14 px fold glyph, 18 px fold target width, capped editor insets and a 96 by 30 px tab drag preview. The public gutter gap scales with rems. Recheck these internal dimensions after toolkit updates.

## Verified

`pnpm rust:ui:test` ran 37 passing tests. Two opt-in audio device tests were skipped. The [GPUI tests](../../../apps/blue/src/workbench/zoom_test.rs) use the application configuration and real rendered roots with synthetic input.

- All 26 levels, exact reset from each, endpoint no-ops, malformed values, repeated frames, an independent theme size change, two existing roots, a third opened at 300% and a simulated change to 2× display scale.
- View menu order, action dispatch, shifted plus aliases including a combined key and character event, focused source and score input, compact menu navigation and reset at 480 by 510. The [project test](../../../apps/blue/src/project.rs) also checks caret visibility in a 450 by 230 panel.
- Tab drag and splitter cancellation, dock maximization, user-resized docks and layout reset. Hit tests select real score rows at each level. Applying a draft from the overflow menu at 300% updates the CSD. Reset, undo and redo preserve history and leave disk content unchanged.
- Canonical XML of a disposable piano roll example retains its timeline zoom, horizontal scale and note heights. The [macOS font test](../../../apps/blue/src/fonts.rs) checks Roboto and an unavailable family with plain, bold, italic and bold italic at authored size 6. It compares native advances, painted glyph bitmap bounds and text hit positions at every level. The effect XML preserves family, size and style.
- The preference tests cover ordered bursts, a failed replacement followed by recovery and 100 save/reopen cycles. Separately, the [native probe](../../../apps/blue/src/zoom_probe.rs) passed a seed launch and **100 fresh process restarts**. It checked the first paint in both workbench roots and the saved level after exit, cycling 100%, 110%, 120% and 130%. No example scripts or audio ran.

## Remaining desktop acceptance

The macOS session had no visible displays. The timing probe rejected hidden windows at startup. There is no visible-latency measurement from this session. First-paint geometry and synthetic keystrokes alone cannot establish desktop acceptance.

1. On an idle unlocked desktop, record the OS, hardware, keyboard layout and display scales. Run [the measurement command](../../../apps/blue/README.md#checks) with both windows exposed. Retain the per-window times. The interval runs from action dispatch through the frame callback following a correctly scaled paint. Require every window to finish within 250 ms. This measures application frames, excluding physical display scanout.
2. Exercise native View commands and physical plus, shifted plus, minus and zero with Cmd on macOS and Ctrl elsewhere. Check one step per activation, shortcut hints, unchanged focused text and focus return after popup use. Check the first visible frame after restart and move between displays with different scaling.
3. Verify compact menus, keyboard access, focus visibility, gutter controls, tab dragging and overflow at 50% and 300%. Keep a pending score edit, reset layout and return to Actual Size. Verify the draft and playback state.

## When adding surfaces

Repeat these checks for each floating window, Settings, Blue-rendered dialog and production editor as it ships. Open each before and after changing zoom. Check local editor magnification, piano roll and timeline controls independently, including selection, drag cancellation, caret and pointer geometry. For BSB compare actual widget layout and fallback fonts against [the BSB acceptance cases](../../specs/desktop-workbench/evidence.md#verification-and-future-editor-work). Those surfaces and independent editor zoom controls are absent from this workbench.

## Toolkit and font notice recheck

At `15bb90ffc` on Apple silicon, compared with the initial zoom commit
`66d97bb90`, GPUI remains at 0.3.0. GPUI Kit and gpui-component moved from
1.0.0 to 1.2.0. All 900 locked license declarations matched the inventory
with `pnpm rust:licenses gpui`.

The twelve Apache-2.0 Roboto faces are unchanged. The additional Roboto
SemiBold 3.015 face matched the TTF SHA-256 in the
[font notice](../../../apps/blue/assets/fonts/NOTICE.txt).
Running `apps/blue-gpui/notices.sh` with `stage` and then `check` on a fresh
directory verified the staged notices against their sources, including
Apache-2.0, the updated Roboto notice, the SemiBold OFL and the Kit icon
notices. This check covers local staging. Display and latency acceptance
remain open in task 3.2.
