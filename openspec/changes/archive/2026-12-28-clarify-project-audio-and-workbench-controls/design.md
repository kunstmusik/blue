## Context

The supplied dark macOS screenshots show the jno60 preset flag on load, an empty chain with a bright outline, a routing button with no arrow and tabs with no separators. The Zed sample shows slim separators, balanced spacing and a small trailing close mark. The user requested smaller semibold tab text. Inspecting the available project XML without execution found four currentPresetModified flags set on jno60 and none on the local rdx copy.

## Goals / Non-Goals

Keep controls legible, indicate exactly what is selected and avoid false change notifications and visual disruption while searching. Preserve existing file state, host authorization, editor history and engine transport. No automatic execution on file load or new engine profiles.

## Electron UI reference

At 9132966a6, review packages/blue-app/src/renderer/components/menu-bar/MainToolbar.tsx, workbench/WorkbenchShell.tsx and workbench/panels/{VirtualKeyboardPanel,LibrariesPanel,orchestra/bsb/BSBPresetBar}.tsx under the same components directory. The retained Phase 235 Electron screenshot and Phase 178 Sine comparisons on macOS dark at 2×, 1200 × 768 at 100% and 900 × 650 at 120%, show a row of transport buttons with Power after Loop above the compact Score tabs and quiet M/S/N/A controls. The Virtual Keyboard select precedes the routing status or channel and velocity controls. Compare the same Sine captures after the changes. Use 36-unit Power with a 16-unit glyph, Body 13/16 for menus and routing, a 12-unit chevron, and muted Callout on empty chains. Keep keyboard focus distinct from idle styling. Disabled controls refuse changes.

Intentionally use a smaller Callout 12/15 semibold on dock and rail labels, keep the blue active edge and use the supplied Zed reference for inactive dividers and hover-only close. Remove Electron's separate amber preset flag. Its stored value still enables Update. Keep the last library view during pending searches instead of showing a blocking busy view.

## Decisions

- Compare the edited source to confirmed audio per running owner. A return to the confirmed body during a pending change remains pending until the reply. A preset flag is independent of project history and audio state.
- Reuse the lifetime preference across projects and keep explicit Power separate. A secondary click chooses the mode. Always On takes effect on the next eligible Play or Clips launch. Simply opening a project does not start audio or authorize code. Park eligible shared playback at Stop, retain normal playback for incompatible projects and never replace a healthy running engine for a setting change.
- Keep one owner of each separator. Reuse the layer header action for N and A and keep the shared MIDI routing menu. Preserve the original popup targets, editor isolation and history.
- Keep library results inert until the active request completes. Delayed progress is a presentation change and never authorizes stale results.

## Risks / Trade-offs

Test changes during startup, settings publication failure, script prompts, stale results, rapid input, clearing, close, and held notes. Distinguish simulated input, silent playback and physical device testing. No new platform service or Node dependency. Keep existing Windows, Linux and macOS menu and focus boundaries.

## Constitution and license review

Reviewed before and after design. Original Rust and tests under the existing GPL scope. The static Roboto SemiBold Latin face from Fontsource 5.3.0 is redistributed under SIL OFL 1.1 with its own copyright and license, separate from the existing Apache-licensed Roboto set. See apps/blue-gpui/assets/fonts/NOTICE.txt for source and conversion. No added runtime dependencies or changed protocol.
