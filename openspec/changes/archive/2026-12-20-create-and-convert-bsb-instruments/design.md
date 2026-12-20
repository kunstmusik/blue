## Context

Composers can edit an existing BlueSynthBuilder but still need a way to start one or reuse an existing GenericInstrument.

## Goals / Non-Goals

Add BlueSynthBuilder to the Orchestra creation menu and convert a selected GenericInstrument in place. Keep replacement, disk transfer, BlueX7 and script editing separate.

## Electron UI reference

Use packages/blue-app/src/renderer/components/workbench/panels/orchestra/ArrangementPanel.tsx and ArrangementContextMenu.tsx at 7de88c75d. Compare the Phase 43 dark macOS sine project baseline and fresh Add and conversion views at 1200×768 100% and 900×650 120%, 2× backing. In the 300 px table use the existing plus popup, Generic first and BlueSynthBuilder last. Put Convert Generic to BSB above the Remove divider. Omit future creators until available. Preserve selection on Add as Electron does. Electron screenshots of Reference Sine and Other Instrument show the popup beneath Add and an in-place conversion to the empty Interface with Edit Mode checked, a dotted canvas and Properties on the right.

## Decisions

Use the same next numeric ID allocator as Generic. Change the instrument inside the same assignment by stable key. Retain gate, name, comments, global code, body and local opcode list with identities. Preserve the instrument enabled flag even where Electron’s constructor resets it. Use BSB defaults for the new interface, empty always-on text, parameters and presets. Settle any pending draft through the project command path. Refresh the editor after publication and invalidate obsolete playback.

## Risks / Trade-offs

Reject stale callbacks, non-Generic targets, failed draft settlement and invalid combined operations before mutation. Verify routed assignments, disabled instruments and independent history branches. Use an offline sine render to test the reopened document.

## Constitution and license review

Use original implementations within the existing Rust and GPUI license scopes. Use Electron as the behavior and visual reference. No copied third-party assets, dependency, notices or distribution changes. Keep canonical XML, typed document history and independent portable and desktop builds.
