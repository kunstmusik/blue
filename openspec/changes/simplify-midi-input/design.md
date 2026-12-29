# Application MIDI input

## Context

Java Blue 3ca3f405 MidiInputManager opens enabled devices from a global toggle. Electron keeps a renderer service alive outside the mapping panel. Desktop Rust currently ties a connection to one presentation and audio lease. Steven verified the macOS trial with MPKmini2 and requested a simpler workflow on all three systems.

## Goals / Non-Goals

Enable once and play whenever the selected project's audio and instrument qualify. Never start audio, authorize new sources, replay old attacks, or mutate a document merely by enabling input. Keep the existing Focused Target and Direct Channel semantics. No MIDI output or expanded message support.

## Decisions

1. Enable blue-host physical-midi in normal desktop builds. Replace the duplicate desktop CoreMIDI reader. Retain the Mac worker and its loss observer since midir alone lacks equivalent notifications. Use the pinned library's ALSA and Windows adapters with bounded delivery, fresh identity checks and loss checks. Reject ambiguous identity. Keep blue-host opt-in for other consumers.
2. A single application owner reconciles committed choices, worker generations, live status and connection errors. Hold each native input independently of Project Audio. Release voices on route retirement. Discard queued input on transitions and while audio is unavailable. Only the active owning project receives notes. An auxiliary window cannot steal the destination. Stale scans, publications and callbacks cannot rearm retired work. Panic clears held notes and invalidates earlier input, while preserving healthy devices.
3. One explicit enable choice persists. Migrate only prior explicit enabled startup grants. Never infer consent from legacy eligibility or an unsaved draft. Rescan preserves healthy ports. Surface missing devices and allow deliberate retry. No silent fallback to a namesake. Keep routing transient and mapping edits undoable.
4. Expose device status, incoming activity and target near Project Audio. Share routing between MIDI Mapping and Virtual Keyboard. Preserve stable panel identity and menu access.

## Electron UI reference

At 7cbb416c6 inspect `packages/blue-app/src/renderer/components/settings/MidiSettings.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/MidiInputPanel.tsx` and `packages/blue-app/src/renderer/services/midi-input-service.ts`. Retain Rescan, device selection, status and MIDI import preference, and the project's mapping fields. The supplied dark Mac GPUI screenshot shows redundant startup options and Available for MPKmini2. Remove those controls and add status by power for discoverability. Use Body 13/16, secondary Callout 12/15, standard focus, disabled and checked states, accessible names and a compact transport indicator. Verify at 100% zoom and constrained width. Compared the Mac dark Electron reference from the MIDI import audit with current offscreen GPUI at 1200×900 and 900×768, both at 100% and display scale 2. Both keep MIDI in the left navigation, Rescan at the upper right and draft actions in the footer. Electron shows idle and empty service messages. The isolated GPUI capture has discovery disabled, shows one sentence explaining Apply and keeps the import checkbox here for consistency with the existing Rust workflow. Both fit without clipping. The GPUI import preview shows the new idle MIDI control beside All Notes Off at 1200 and after Power on the second row at 900. No live device or open monitoring menu was captured. The normal headless suite exercises those states with synthetic inputs and the menu with project audio off.

The monitor follows the centered time displays. At widths of 1190 to 1359 logical units it joins All Notes Off. Elsewhere it follows Power when the row has room. Below 420 units the compact transport prioritizes playback. MIDI Settings and MIDI Mapping remain accessible through the application menus. The monitor subscribes to pulse edges independently of the workbench. Status distinguishes off, connecting, connected and attention using shapes and text alongside color. Incoming supported note and reset events can flash the lamp even when audio is off.

## Risks / Trade-offs

Polling may miss rapid replug or unreported driver loss. Require fresh confirmation for unreliable matches and leave physical verification open. Limit simultaneous workers. No discovery during probes. Test interleaved startup, changes, idle input, release, loss and stale events without hardware.

## Constitution and license review

Original GPL-3.0-or-later Blue code. Retain pinned [midir 0.11.2](https://crates.io/crates/midir/0.11.2) under MIT and existing physical-midi notices. Previously optional desktop dependencies now enter default distribution including the Linux system ALSA library and Apple CoreMIDI. Retain existing host isolation and package notices. No new crates, Node, scripts, assets or translated code. Verify locked inventories and release dependencies. Rechecked portable boundaries, user choice, application lifetime and history after design.
