## UI scope

No visible change. The existing Power button and input panels keep their layout. Power can reach the ready state for a wider set of arrangements.

## Electron behavior reference

At `69f03b33d`, `packages/blue-app/src/main/shared-project-playback.ts` selects `prepareSharedLiveOnly` when the Score is incompatible and Power is held. The graph uses the existing managed host and `BLUE_LIVE` macros. It publishes no timeline events. `packages/blue-data/src/blue-data/csd-policy.ts` keeps its shared mixer and always-on voices indefinite. `packages/blue-app/src/main/project-midi-input.ts` combines the instrument number with the original MIDI key divided by 1000 for numeric voices.

## Design

Reuse the private scheduled admission for an empty parked publication. Compile the project's enabled instruments, mixer, startup tables and always-on helpers without calling timeline generation. Keep explicit time-zero table statements from the startup section. Manage input using the confirmed startup target catalog. Named Csound definitions can remain in the orchestra. The existing GPUI keyboard and MIDI mappings address numeric instruments. Add the mixer tail to finite render durations. Preserve the indefinite Csound lifetime for shared startup helpers. Use the original key fraction for numeric MIDI attacks and keep the existing managed release token and same-key aggregation. Power off retires the same worker and invalidates its input lease. Unsupported platforms and compiler failures keep their admission diagnostics. A parked compatibility session has no Score or Clips to join.

## Constitution and license review

Original Rust changes under existing licenses, using Electron behavior as reference. No private project content is added to the repository. No dependencies, notices, runtime permissions or packaging change.
