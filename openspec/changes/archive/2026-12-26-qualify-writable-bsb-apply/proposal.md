## Why

A composer playing a scheduled BlueSynthBuilder can adjust a gain knob or apply new source on different playback paths. The editable version with a writable knob loses Apply to Audio. It should be possible to change the next attack while the earlier note sustains and both voices still respond to gain.

## What Changes

- Qualify one numeric BlueSynthBuilder assignment with Mixer off, direct output and one writable scalar knob for explicit Apply to Audio on a scheduled Score.
- Keep the established shared control writer and fixed Orchestra dependencies. Admit a changed knob value only under the exact installed binding. Keep the writer-free path strict.
- Use the Phase 255 editor action, receipt and status. Measure held and later voices, refusal and recovery on one paced silent performance.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` qualifies a single writable parameter alongside explicit scheduled body replacement.
- `desktop-workbench` keeps the existing knob and Apply to Audio independently usable in that pass.

## Impact

Rust native plan qualification, blue-host shared admission, GPUI playback selection and ordered command handling. No new engine protocol, Orchestra syntax, automation, Mixer routing, multi-assignment layout, file format or WASM API. Existing Track, Machine, ordinary and writer-free paths retain their contracts.
