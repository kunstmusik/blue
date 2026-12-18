# Rust development roadmap

Use [current capabilities](specs/) for behavior, [active changes](changes/) for scope and [delivery](delivery.md) for the workflow. Review this page when a capability lands or priorities change. Keep detailed plans in their changes and verification in capability evidence. The sequence below is provisional and never authorizes edits or commits by itself.

## Starting point

Through Phase 25, the workbench has separate project sessions, stable placement identities, reversible operations, markers and snap, and GenericScore creation, duplication, removal, movement and resizing. [PatternObject grids](specs/project-editing/evidence.md#phase-24-patternobject-grids) support step painting, row mute and [row text](specs/project-editing/evidence.md#phase-25-pattern-row-text). [Object properties](specs/project-editing/evidence.md#phase-23-score-object-properties) support placed GenericScores and PolyObjects, including nested timelines. [Group edits](specs/project-editing/evidence.md#phase-22-group-edits) support multiple selection, cross-layer moves and a per-window score clipboard. [Layer headers](specs/project-editing/evidence.md#phase-21-layer-controls) support names, colors, mute, solo and row height. See [project editing](specs/project-editing/evidence.md#phase-20-create-duplicate-and-remove) and [desktop evidence](specs/desktop-workbench/evidence.md). Electron is still the shipped app and the visual and behavioral reference.

## Proposed sequence

| Phase | Outcome                     | Dependencies and first proof                                                                                                                                                                |
| ----- | --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 26    | Pattern rows and dimensions | Add, remove and reorder whole rows with their contents. Preserve the step prefix when beats change. Match Electron's reset on subdivision changes and recover every displaced step on undo. |
| 27    | First PianoRoll edit        | Display existing notes in the score editor. Move one note and compare the project XML and generated CSD with the TypeScript model, including undo and a cancelled drag.                     |

The working examples make the effects of an edit observable. Two distinct projects with PatternObject data and five of eight with PianoRoll data already generate without hosts. Use direct placements in the dedicated examples. Library objects, instances and pattern sources need explicit editing contracts. New script runtimes are separate from these changes.

## Carry forward

- App zoom is implemented. Controlled visible latency, physical keyboard and display checks remain open under `add-app-zoom`. Check active changes before scheduling. See [desktop verification](specs/desktop-workbench/evidence.md).
- Keep [XML round trips](specs/project-xml/evidence.md#bundled-project-inventory), [CSD generation](specs/csd-generation/evidence.md#bundled-project-generation), editing support and real playback separate. A passing import cannot prove the other three.
- Keep external execution and audio explicit. Revisit broader project permissions after the workbench reaches Electron parity. Reassess WASM replay limits with a real consumer. Replacing Electron release jobs requires a separate decision and [distribution review](../LICENSING.md#rust-dependency-and-bundle-review).
