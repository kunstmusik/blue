## Context

The three-line operation near packages/blue-app/src/main/live-mixer-playback.integration.test.ts line 1773 reads a looped mono sample. Phase 309f checks the engine, and 309g checks the file grant separately. Neither authorizes deriving a running program from a project string.

## Decisions

Recognize one enabled Master Pre effect on an initially empty ordinary unpanned stereo Score. Require the exact selector and program, no automation or competing processors, safe sources and an unchanged clock. Track path, widget incarnation and processor identity. Return the path as data only. Leave automatic compilation and media grants disabled. Check saved data against Electron and distinguish export of authored CSD from live installation.

## Risks and verification

Recreation can reuse widget IDs. Reject stale ownership and unsupported layouts. Compare changed requests, history, reload and refusal at the model boundary. The future host must stage authorized private bytes and recheck project, grant and source before publication. The model cannot infer authorization. Revert qualification independently before adding host support.

## UI scope

No visible change. No new app command or activation of a running sample reader.

## Constitution and license review

Original Rust and tests based on a controlled Blue study. No external media, dependency, new OS service, packaging or runtime change.
