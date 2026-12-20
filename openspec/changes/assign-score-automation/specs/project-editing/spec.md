## ADDED Requirements

### Requirement: Resolve editable Score automation owners

The portable editor SHALL expose the same ordered, owner-qualified parameters in native and WASM projections with current eligibility, metadata, effective resolution, fixed value, curve, points and layer assignment. Commands MUST validate the document, revision, owner, parameter and destination before changing anything.

#### Scenario: Resolve two inserts with the same caption

- **WHEN** two effects named Gain have independent parameters and an insert moves before an older command arrives
- **THEN** the old command fails without a revision or history change and refreshed targets preserve the identity of each effect

#### Scenario: Multiple references and a moved send

- **WHEN** a clear would disable a parameter still owned by a different layer or an ID resolves to multiple owners
- **THEN** it fails atomically, and assigning a uniquely resolved parameter can consolidate duplicate layer references with an exact inverse
- **AND** a linked send moved outside a Track's target scope stays identifiable and removable without becoming a missing target or silently changing owner

#### Scenario: Respect layer scope

- **WHEN** a caller inspects SoundObject, Track and Pattern rows
- **THEN** SoundObject rows offer eligible arrangement and mixer targets, each Track offers its own enabled instrument and associated source controls, and Pattern rows cannot take an assignment
- **AND** an unrelated Track target, ambiguous owner or forged field is rejected without mutation

### Requirement: Assign and restore a Score automation line

Each successful assignment change SHALL publish one named, reversible edit with at most one layer reference for the affected parameter. Unchanged and rejected requests MUST preserve revision, redo and saved state. Manual control edits MUST respect enabled automation.

#### Scenario: Assign an unused parameter and move the line

- **WHEN** a user enables an empty line on a nested layer and later moves it to another eligible layer
- **THEN** the initial line starts at beat zero with the bounded fixed value and destination palette color, the move selects the line and preserves its data, and the old layer no longer refers to it
- **AND** undo and redo restore both lists, selections, enablement, color and points, including across a savepoint

#### Scenario: Start from a manual mixer value

- **WHEN** a channel without a saved parameter is set to −12 dB and then assigned for the first time
- **THEN** the seeded line starts at −12 dB and that value survives save and reopen
- **AND** unassigning, changing the manual value and assigning again preserves existing points and the correct independent manual value through undo and redo

#### Scenario: Reassign using the layer menu

- **WHEN** a custom-colored line already belongs to a different layer and the destination chooser submits an assignment
- **THEN** the line keeps its previous enablement, retains any existing points and takes the destination palette color, and undo restores the original color and membership

#### Scenario: Clear and clean up separately

- **WHEN** a layer contains present, unavailable and missing targets and the user requests cleanup
- **THEN** only proven missing references are removed and selection remains valid
- **AND** removing a resolved assignment or clearing the layer disables the affected automation without erasing curves or fixed values
- **AND** a later destructive Mixer command cannot silently discard the retained points, which remain available for reassignment

#### Scenario: Change line metadata

- **WHEN** a user selects another assigned line or changes its color, saves, reopens and later reverses the edit in the original session
- **THEN** canonical selection and color follow each version, and competing manual writes to an automated value cannot replace the line

## MODIFIED Requirements

### Requirement: Target-bound drafts

Switching the active text editor away from a pending draft SHALL require an explicit decision. Transient selection and draft state MUST stay outside XML and history. A layer’s authored automationSelectedIndex is persistent project metadata and SHALL participate in undo and redo. A committed score edit MAY retain the selected keys before and after the edit as desktop undo metadata.

#### Scenario: Cancelled switch

- **WHEN** a user cancels switching away from a modified score
- **THEN** the original target, text and focus remain and no history entry is added

#### Scenario: Distinguish current point from authored line selection

- **WHEN** a user hovers or selects a point, then explicitly changes the layer's saved line
- **THEN** the transient point state creates no history entry and only the authored line change persists and can be undone
