# Score editing evidence

## Ownership and identity

[ProjectDocument](../../../rust/crates/blue-data/src/project/editing.rs) owns the current project, a load identity and a revision. A successful load allocates a new identity even for identical XML or a reused prefix within one runtime. Hosts supply a fresh prefix across runtimes. History copies retain the same logical identity. Nothing about selection, drafts or history is serialized.

`score_targets` walks the score groups in document order, including nested PolyObjects, pattern rows and tracks. An opaque ID identifies a GenericScore within the loaded document. Equal labels are allowed. Only text and title are editable. Ordinals remain stable for those operations. A future structural editor must preserve identity when adding, removing or reordering objects. Library definitions, clips and Live objects are outside this selection.

A draft captures `document`, `revision`, `target` and its initial text before input begins. Applying a valid patch returns an inverse at the new revision. Invalid XML text, unknown IDs, a different load or an old revision fail before changing either field. The first-score convenience call resolves through the same path. [JS](../../../rust/js/README.md) returns detached data, invalidates pending compilation on success and preserves it on rejection. Only a linear history owner may update the base revision of a trusted inverse after an intervening undo or redo.

## Desktop session

The [GPUI project panel](../../../apps/blue-gpui/src/project.rs) owns one selected draft. Switching applies, discards or cancels. Cancel restores focus. Replies from an old prompt cannot replace newer input. The [history owner](../../../apps/blue-gpui/src/history.rs) records combined title and score changes as one semantic edit and tracks the last saved state independently of the revision counter. A new edit clears redo. Commit, undo and redo stop active playback and regenerate the display from the committed document. Selection and discarded drafts leave playback alone. A failed regeneration disables playback. The [save contract](../host-execution/evidence.md#edit-and-save-lifetime) still applies.

## Verification

Use the [disposable-copy walkthrough](../../../apps/blue-gpui/README.md#preview-and-edit-blue-projects) with [targets.blue](../../../rust/crates/blue-data/tests/targets.blue). Two scores named Sine Phrase start with 440 Hz and 550 Hz. Edit the second to 660 Hz. Verify the selected text, cancel, apply, undo, redo, external file conflict and save and reopen. The [rendered tests](../../../apps/blue-gpui/src/docking_test.rs) also cover late replies and playback invalidation.

- The two tested rem baselines of 14 px and 18 px produce 28 px and 36 px rows. GPUI resolves `rems(2.)` against the window once for the painted row and its hitbox. Tests select both visible row centers. There are no new device-sized controls. Keep timeline, piano roll and editor zoom independent when implementing application zoom.
- Native Rust, Node WASM and Chromium WASM compare XML and full CSD through the nested edit and reversal against TypeScript. [Offline Blue Engine renders](../csd-generation/evidence.md#verification) confirm the first phrase stays unchanged and only the second phrase sounds different.
- The locked macOS build and 23 GPUI tests passed. The unsigned app opened a 1,108 × 750 window on the disposable project and closed cleanly. Desktop inspection timed out. Interaction coverage came from automated GPUI tests. The two opt-in audio-device tests were skipped.

The behavioral references are Java [GenericScore](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-core/src/main/java/blue/soundObject/GenericScore.java) and the [TypeScript score reader](../../../packages/blue-data/src/sound-objects/generic-score.ts) at Blue `6836632ac`. The fixture derives from the repository's [GPL sine example](../../../skills/blue-projects/assets/example.blue). The changes use Blue's existing GPL scope and [MIT notice](../../../rust/LICENSE-blue-data-MIT). No Java source or new runtime dependency was incorporated.
