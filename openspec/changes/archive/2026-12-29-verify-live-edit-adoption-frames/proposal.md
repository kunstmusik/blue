## Why

A composer can hear a dropped block, a late Send edit or an early Clip change even when the levels later settle correctly. Phase 334 and the playing Clip comparison leave those transition samples unchecked.

## What Changes

- Compare both mixed Send assignments during a manual amount edit and Undo with stereo PCM on a held scene.
- Compare the first repeat after editing a looping Clip while another Track and a one-shot continue.
- Keep the tests opt-in on the paced null engine. No processor eligibility, playback, UI or project format changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `csd-generation` — Specify sample evidence for mixed Send handoffs on the shared Mixer.
- `desktop-workbench` — Specify sample evidence at the first repeat after an accepted Clip edit.

## Impact

Existing Rust desktop engine tests and capability evidence only. The same GPL-3.0-or-later scope applies. No new runtime dependencies, hardware, script permissions or packaging changes.
