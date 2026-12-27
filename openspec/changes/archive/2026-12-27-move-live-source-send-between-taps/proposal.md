## Why

A composer moving a Send across a source fader can hear the new level only on replay. [Phase 265](../../roadmap.md#dynamic-mixer-gesture-parity) needs an audible distinction between the two taps without restarting held notes or transferring the amount writer to a different Send.

## What Changes

- Let a single Send switch between Pre and Post on its existing source during qualified stereo Score playback. Keep the same token, destination, parameter and gate.
- Keep the confirmed site after a refused move if the Send disappears before a later publication. Exercise the existing chooser, cancellation, Undo, Redo, save and reopen.
- Measure the held signal, a preview and restoration, a nested return and the transition on each confirmed edit.

## Capabilities

### Modified Capabilities

- `csd-generation` — Select the active source tap once per block in a qualified live routing companion.
- `host-execution` — Confirm eligible tap moves against the running pass and preserve the acknowledged route on refusal.

## Impact

The portable projection, generated routing companion, host acceptance and existing GPUI reconciliation change. The native protocol, ordinary playback and Disk CSD, XML and UI remain unchanged. Multiple Sends on one source, cross-strip transfers, new or removed Send owners and return creation or removal still require separate live qualification. See the [gesture matrix](../../specs/desktop-workbench/live-mixer-gestures.md).
