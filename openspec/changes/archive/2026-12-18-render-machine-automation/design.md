# Design

## Context

Java Blue `3ca3f40579c48a023299a68130d8ab6b9e950974` in `soundObject/Sound.java` clears compilation names and assigns a private instrument during generation. Machine is a TypeScript extension. The live reference at `d88265794` uses `sound-objects/machine.ts` and `sound-objects/sound-occurrences.ts` to translate normalized parameter points to the timeline and trim them to the sounding span. The two pvoc2 title variants each contain three legacy Sound objects with a local panning opcode. Both migrate to Audio Machine on load.

## Decisions

- Keep templates with their owning score objects. Allocate voices only for audible placements and perform timing conversion on independent render copies. Keep control names and UDO allocation local to this compile.
- Translate envelope time in beats and evaluate endpoints before discarding points outside the window. Preserve enabled, fixed and discrete parameter behavior. Use the same ordered controls for widget expansion, playback data and disk automation.
- Retain independent errors for unavailable runtime profiles, unsupported placement transforms, invalid time bounds, unresolved string channels and unsupported helpers. Discard private state on error. No change to project loading, history, saves, transport lifecycle or permission.
- Follow the existing GPL-3.0-or-later Rust scope and Blue data MIT attribution. Use behavioral evidence from Java only. No dependencies, examples or assets are copied or distributed.

## Validation

Compare generated realtime, disk and playback output with live TypeScript. Use a synthetic automated voice to compare offline PCM. Check original and canonical data separately from generation, and keep all bundled examples outside runtime execution.

## Review decisions

Order private controls after the mixer, carry Track associations into routing and preserve exact selection bounds through nested placement. Check control value precision, clip hidden resources before validating them, and fail on private global table conflicts. Retain authored alias order. Resolve private opcode aliases as one mapping to protect the original calls. Compare both reviewed projects directly with TypeScript after a digest check. The current csd-generation evidence records the root-offset difference, runtime limits and offline results.
