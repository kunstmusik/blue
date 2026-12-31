## Why

An Audio Machine clip can carry its entire sound in its embedded BlueSynthBuilder. The launcher currently refuses even a dry fixed voice. Routing the event to an existing Orchestra or Track target would play a different sound.

## What Changes

Admit direct Audio Machine cells with an enabled self-contained instrument and no script dependency. Give each cell an independent private voice in the shared startup. Report unsupported graphs during Check Playback and require a fresh launch for private sound changes.

## Capabilities

### Modified Capabilities

- `csd-generation` — Qualify direct private Machine clips and keep generated targets isolated.
- `desktop-workbench` — Launch and retire independent Machine voices on the shared Clips clock.

## Impact

Phase 258d affects the portable launcher, the desktop managed input queue, the existing comparison harness and controlled engine tests. Preserve project XML, the public launch protocol, live literal Score Machine refresh and Blue Live admission. Control envelopes, Both output, mixed media and live private code replacement need separate qualification.
