## ADDED Requirements

### Requirement: Position-aware internal Mixer moves

A document MUST allow one identity-preserving move of an effect or Send to a validated insertion slot on a compatible Mixer strip. It MUST preserve control and automation identities and restore the original placement on Undo.

#### Scenario: Place an entry between other entries

- **WHEN** the caller moves an entry to a pre-removal slot on another strip or tap
- **THEN** one reversible edit places that exact entry at the slot, including zero in an empty chain or the end of a populated chain
- **AND** Undo and Redo restore each order, key and binding without changing unrelated entries

#### Scenario: Reorder within a chain

- **WHEN** the caller moves forward within one chain
- **THEN** the destination is adjusted once for removal and either slot adjoining the original entry leaves revision and history unchanged

#### Scenario: Reject an unsafe move

- **WHEN** the command has a foreign or stale target, an invalid slot, unsafe Send routing or an unsafe change of opcode binding
- **THEN** XML, identities, revision and history remain unchanged

#### Scenario: Keep playback and ordinary generation bindings safe

- **WHEN** an effect or Send move would change the target of an authored call to a local opcode or a numbered effect wrapper, or leave a writer on or after its destination bus
- **THEN** the move is refused before publication
- **AND** the binding comparison includes both ordinary rendering and playback with eligible bypassed effects behind closed gates
