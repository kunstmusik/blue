## Why

A literal Score Machine can play in a Clip, yet placing the same notes on a root Score Track prevents shared playback. Check Playback can miss that dependency even when the selected bin is a private Machine.

## What Changes

Support direct literal SCORE Machines on sounding root Tracks in a script-free synth pass. Preflight the participating Score against public and Track-local targets and the launcher clock. Keep private bin instruments out of Score resolution. Exercise Clips-first Join, a cancelled Return and a quantized Return with another Track still playing.

## Capabilities

### Modified Capabilities

- `csd-generation` — Admit root Track literal Machine notes on the shared clock.
- `desktop-workbench` — Switch from a private Machine bin to the prepared Score without replacing the session.

## Impact

Phase 258f follows private Machine admission and mixed scene refresh. It affects portable launcher eligibility, event validation, comparison cases and silent host tests. No project format, new permission, runtime protocol or control changes.
