# Rust development roadmap

Use [current capabilities](specs/) for behavior, [active changes](changes/) for scope and [delivery](delivery.md) for the workflow. Review this page when a capability lands or priorities change. Keep detailed plans in their changes and verification in capability evidence. The sequence below is provisional and never authorizes edits or commits by itself.

## Starting point

Through Phase 20, the workbench has separate project sessions, stable placement identities, reversible operations, markers and snap, and single GenericScore creation, duplication, removal, movement and resizing. See [project editing](specs/project-editing/evidence.md#phase-20-create-duplicate-and-remove) and [desktop evidence](specs/desktop-workbench/evidence.md). Electron is still the shipped app and the visual and behavioral reference.

## Proposed sequence

| Phase | Outcome                                             | Dependencies and first proof                                                                                                                                                                   |
| ----- | --------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 21    | Layer controls, mute, solo, height and color        | Compare Electron controls and score rendering. Verify one edit through undo, reload and playback reconciliation, including mixed layers.                                                       |
| 22    | Multiple selection, clipboard and cross-layer moves | Use stable keys and layer ownership. Prove one atomic gesture restores references, selection and audio clip ordering on undo.                                                                  |
| 23    | Sound object properties and PolyObject editing      | Preserve nested navigation, authored timing units and reference identity after structural changes.                                                                                             |
| 24    | More object editors and generation coverage         | Choose the next family from demonstrated composition needs and [generation gaps](specs/csd-generation/evidence.md#bundled-project-generation). Pair a real edit with native and WASM fixtures. |

## Carry forward

- App zoom is implemented. Controlled visible latency, physical keyboard and display checks remain open under `add-app-zoom`. Check active changes before scheduling. See [desktop verification](specs/desktop-workbench/evidence.md).
- Keep [XML round trips](specs/project-xml/evidence.md#bundled-project-inventory), [CSD generation](specs/csd-generation/evidence.md#bundled-project-generation), editing support and real playback separate. A passing import cannot prove the other three.
- Keep external execution and audio explicit. Revisit broader project permissions after the workbench reaches Electron parity. Reassess WASM replay limits with a real consumer. Replacing Electron release jobs requires a separate decision and [distribution review](../LICENSING.md#rust-dependency-and-bundle-review).
