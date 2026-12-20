# Project Editing Delta

## ADDED Requirements

### Requirement: Reversible automation point edits

Native and WASM document operations SHALL address one assigned parameter by its owner, layer, and captured revision. They SHALL validate insertion, movement, removal and selected-range edits before publication. An operation SHALL preserve valid ordered equal-time transitions, exact resolution, and untouched parameter metadata.

#### Scenario: Edit a quantized line

- **WHEN** an eligible point is inserted or moved with a value between steps
- **THEN** the authored value follows the parameter's exact quantization and bounds, the ordered curve survives save and reopen, and one undo and redo restore the respective curves

#### Scenario: Preserve automation outside a selected span

- **WHEN** a valid single-line range is moved or scaled
- **THEN** the operation publishes only if boundary anchors preserve the evaluated outside curve through canonical save and reload. An unrepresentable transform leaves the line, history and playback preparation unchanged.

#### Scenario: Reject an obsolete point edit

- **WHEN** a request names an obsolete revision or owner, an invalid value, an invalid point order, or removal of the first point
- **THEN** it changes no project field, history entry or prepared playback state

#### Scenario: Audition the committed edit

- **WHEN** a composer commits or undoes a point change and explicitly replays or renders
- **THEN** the new preparation and generated output use the current canonical line
