## Why

A composer applying a new GenericInstrument body to future scheduled notes should keep the instrument’s Mixer strip, current gates and held sound. Electron binds each source to its Mixer destination at startup. Blue already supports separate versions of these workflows.

## What Changes

- Qualify a single scheduled stereo GenericInstrument routed through its own existing strip to Master.
- Bind the reserved source bank and Mixer in execution order. Keep the writer and route stable across Apply to Audio and note moves.
- Exercise a held note, a later attack, refusal and controls on an isolated engine.

## Capabilities

### Modified Capabilities

- `csd-generation` — Prepare a scheduled live Orchestra plan with an identified Mixer writer.
- `host-execution` — Preserve control and gate publication during a scheduled source revision.

- `desktop-workbench` — Distinguish the unmetered direct Orchestra and the new unmetered routed profile.

## Impact

Changes portable planning, host admission and focused fixtures. No new XML or wire format. Desktop commands retain their existing interaction.
