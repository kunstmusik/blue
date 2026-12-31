## Context

Replace custom MIDI message delivery with an optional native service that can be qualified independently on each desktop.

## Goals / Non-Goals

Implement a feature-gated input service with opaque identity, loss and overflow handling and connection retirement. Connect the opt-in GPUI feature to managed Project Audio and test stale sessions and held releases. Verify distribution, platform and no-feature boundaries. Add native CI checks and record hardware and OS gaps. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/MidiInputPanel.tsx` at `53a24fc20`. Compare on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. The matched MIDI Input captures use the Phase 103.5 launcher study. Explicit Scan keeps opening the panel free of device access. Compare labels and duplicate names separately.

## Decisions

Prefer midir for port discovery and input. Keep the mapping in blue-data and the managed session in GPUI. Blue-host owns the callback lifetime and bounded queue. Use native loss observation where midir lacks a disconnect signal. An address can be recycled between polls. Never silently reconnect. Keep the existing CoreMIDI configuration available until physical comparison. Test Linux with ALSA development headers and Windows with its native backend separately from managed playback. Leave loss-unsafe paths unavailable. Windows engine IPC remains separate.

The CoreMIDI bindings retain clients for the lifetime of the process. The parent reuses its observer and scanner. The feature-enabled Apple Silicon desktop dispatches `run_input_worker` before normal startup, so each connection owns a short-lived copy of this executable with a private socket and no GUI. Native port failure, missing heartbeats, overflow and worker exit revoke the input. Release voices before reaping the process. Retain the Intel packet parser until backend alignment is verified.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. Review optional midir 0.11.2 and coremidi 0.9.2 under MIT alongside platform dependencies, notices and both locked inventories. The optional macOS and Linux bindings use the MIT option where dual licensed. Source revisions and notices are in `rust/licenses/physical-midi-MIT.txt`. The lock inventories record transitive licenses, including ISC for libloading. Linux links the system ALSA library. No new Node launches, helper operations or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.
