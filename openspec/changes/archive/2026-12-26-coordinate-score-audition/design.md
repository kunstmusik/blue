## Context

At 105ffaa68, packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx uses capture before canvas actions. packages/blue-app/src/renderer/hooks/use-keyboard-shortcuts.ts suppresses repeated and text-focused Follow shortcuts.

## Goals / Non-Goals

Interrupt only confirmed standalone auditions. Retain shared Project Audio, preparing runs, ordinary playback, other windows' projects and existing authored edits. Keep Follow independent of the render-start preference.

## Decisions

Capture mouse down in the scrolling canvas, separate from headers and ruler. Let hit testing exclude popups. Bind the callback to the painted owner and confirmed audition identity. Recheck the current run synchronously before stopping via Player and let the same event continue through the existing gesture machinery. Never queue an unqualified Stop.

Use the existing Follow action for menu and toolbar state. Test key-down handling with the platform modifier, repeat, focused input and detached dispatch. Continue using the owner's existing preference publication and menu synchronization.

GPUI Fast 0.1.23 supplies `is_held: false` for X11 key presses. On that compositor only, keep the F down state in the current window's keyed element state. Capture F release with any modifiers and clear the state on deactivation. The activation subscription expires with the frame state. Other backends keep native repeat handling. Exercise both paths with real GPUI key-down and key-up events on the test platform.

## Risks / Trade-offs

A stale frame may defer interruption until the next press. Protect replacement runs in preference to stopping a run the user never saw. Exercise simulated clocks and actual GPUI events independently of audio hardware.

## Electron UI reference

At 105ffaa68, packages/blue-app/src/main/application-menu.ts lists the checked Follow command after Audition ScoreObjects and before the independent render-start preference without an accelerator. The Phase 156 capture baseline in desktop-workbench evidence used the scheduled Piano Roll study on dark macOS at 2× and 1200×768 / 100% and 900×650 / 120% zoom. The renderer wrapped the time cards at constrained width while preserving transport control order. Native menus were outside those captures.

GPUI resolves action bindings before delivering key-down and omits repeat state from actions. Handle this shortcut at key-down in the source frame and dispatch the existing action only on eligible presses. Preserve the shortcut hint in the existing menu label because GPUI can no longer derive a key equivalent. Use native menu sizing and checkmarks on macOS and existing Kit menu styling elsewhere. Preserve toolbar typography, icons, dimensions, focus and disabled behavior. A physical menu comparison remains unverified.

## Constitution and license review

Rechecked Principles III–VI, DESIGN.md and desktop ownership. Original GPL-3.0-or-later work in Blue's desktop scope. No new runtime, build, packaging or Node dependencies, platform APIs, bundled assets or notice changes.
