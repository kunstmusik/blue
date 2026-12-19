# Rust development roadmap

Use [current capabilities](specs/) for behavior, [active changes](changes/) for scope and [delivery](delivery.md) for the workflow. Review this page when a capability lands or priorities change. Keep detailed plans in their changes and verification in capability evidence. The sequence below is provisional and never authorizes edits or commits by itself.

## Starting point

Through Phase 29, the workbench has separate project sessions, stable placement identities, reversible operations, markers and snap, and GenericScore creation, duplication, removal, movement and resizing. [PatternObject grids](specs/project-editing/evidence.md#phase-24-patternobject-grids) support step painting, row mute, [row text](specs/project-editing/evidence.md#phase-25-pattern-row-text) and [row and grid edits](specs/project-editing/evidence.md#phase-26-pattern-rows-and-dimensions). [Object properties](specs/project-editing/evidence.md#phase-23-score-object-properties) support placed GenericScores, PolyObjects, PatternObjects and PianoRolls, including nested timelines. The piano roll supports [selecting and moving](specs/project-editing/evidence.md#phase-27-piano-roll-note-movement) a note and [resizing either edge](specs/desktop-workbench/evidence.md#phase-28-piano-roll-note-resizing). It also supports [drawing and removing notes](specs/project-editing/evidence.md#phase-29-piano-roll-note-creation-and-removal) with stable runtime keys. [Group edits](specs/project-editing/evidence.md#phase-22-group-edits) support multiple selection, cross-layer moves and a per-window score clipboard. [Layer headers](specs/project-editing/evidence.md#phase-21-layer-controls) support names, colors, mute, solo and row height. See [project editing](specs/project-editing/evidence.md#phase-20-create-duplicate-and-remove) and [desktop evidence](specs/desktop-workbench/evidence.md). Electron is still the shipped app and the visual and behavioral reference.

## Next editing priorities

- Extend note editing to group selection, movement, resizing and removal. Follow with cut, copy, paste and the piano roll context menu. Preserve note order, field values and template overrides.
- Follow with the roll's Properties tab, per-note fields, template overrides and ruler settings. Compare each control with Electron at ordinary and constrained dock sizes. Treat note audition as a separate playback change.

The working examples make the effects of an edit observable. Two distinct projects with PatternObject data and five of eight with PianoRoll data already generate without hosts. Use direct placements in the dedicated examples. Library objects, instances and pattern sources need explicit editing contracts. New script runtimes are separate from these changes.

## Carry forward

- App zoom is implemented. Controlled visible latency, physical keyboard and display checks remain open under `add-app-zoom`. Check active changes before scheduling. See [desktop verification](specs/desktop-workbench/evidence.md).
- Keep [XML round trips](specs/project-xml/evidence.md#bundled-project-inventory), [CSD generation](specs/csd-generation/evidence.md#bundled-project-generation), editing support and real playback separate. A passing import cannot prove the other three.
- Keep external execution and audio explicit. Revisit broader project permissions after the workbench reaches Electron parity. Reassess WASM replay limits with a real consumer. Replacing Electron release jobs requires a separate decision and [distribution review](../LICENSING.md#rust-dependency-and-bundle-review).
