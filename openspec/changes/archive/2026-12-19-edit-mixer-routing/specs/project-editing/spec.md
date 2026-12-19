## ADDED Requirements

### Requirement: Safe mixer output graphs

Native and WASM routing edits SHALL validate the proposed graph before publication. Eligible destinations are unambiguous subchannels and Master. Every output and send edge participates, including bypassed and zero-amount sends.

#### Scenario: Valid reverse display order

- **WHEN** an acyclic return feeds a return displayed earlier
- **THEN** the route is accepted and the next render processes dependencies in order, preserving displayed strip order

#### Scenario: Reject feedback or ambiguity

- **WHEN** a proposed change closes an output, send or mixed cycle, targets a source, routes from Master or creates a name or compiled alias collision
- **THEN** the whole proposal fails with an actionable reason. The old graph, revision, playback and redo state survive

#### Scenario: Repair existing damage

- **WHEN** an existing project contains an unresolved destination and a user corrects it without adding a routing error
- **THEN** the repair succeeds without rewriting unrelated legacy paths

### Requirement: Subchannel lifecycle

Adding, renaming or removing a subchannel SHALL be a single reversible change that accounts for incoming routes, owned chains, associated references and stable identity.

#### Scenario: Rename and remove a return

- **WHEN** a return has incoming outputs and multiple pre and post sends and is renamed and then removed
- **THEN** rename retargets each path. Removal routes each path separately to Master. Undo restores the exact old destinations, strip position, parameters, entries and keys

#### Scenario: Hidden references

- **WHEN** an operation would silently rebind an unresolved name, break a legacy alias-routed output or delete an owned automation curve
- **THEN** it is rejected without changing the project. A detached effect cannot later bind to a replacement return by name alone

#### Scenario: Unsafe external reference

- **WHEN** a return is still required by a linked track, a known named Csound writer, a stored channel selection or an assigned parameter that the edit would orphan
- **THEN** the unsafe operation is declined with a reason and no code, assignment or widget is silently rewritten
