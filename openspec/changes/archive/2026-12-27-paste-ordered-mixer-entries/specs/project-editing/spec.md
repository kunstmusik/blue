## ADDED Requirements

### Requirement: Ordered project Mixer entry paste

Native Rust, WASM and the JavaScript wrapper SHALL accept one nonempty ordered list of project-scoped effect and Send transfers for one channel and tap. An accepted group SHALL create one reversible Mixer edit, one revision advance and one structural edit classification.

#### Scenario: Insert interleaved copies

- **WHEN** an editor pastes an effect, a Send and another copy of the effect after an entry in Pre or Post
- **THEN** the copies appear contiguously in that order before the old successor, with fresh entry, widget, parameter and private opcode identities as applicable. Omitting the anchor or supplying null appends the group

#### Scenario: Preserve authoring and ownership

- **WHEN** a valid group includes bypassed effects, authored curves and a Send whose destination was renamed
- **THEN** the copies preserve enabled states, effect content and curves. The Send follows the destination key and retains its curve with automation disabled and the stored amount as its manual value. Source assignments and permissions remain unchanged

#### Scenario: Reject the entire group

- **WHEN** the group is empty, an anchor is stale or on another tap, or any member is malformed, foreign, unauthorized, unsafe to bind or route, or cannot be allocated
- **THEN** the operation fails without changing XML, identities, allocation position, revision, savepoint, undo or redo authority. No partial edit is published

#### Scenario: Preserve existing writers and opcode calls

- **WHEN** the new order would move a writer behind its destination, redirect an existing effect wrapper call, or break private opcode precedence
- **THEN** the entire paste is rejected before allocating entry or private opcode identities, including when a Send alone would change Subchannel order

#### Scenario: Reverse and restore a complete group

- **WHEN** the editor undoes and redoes a grouped paste across a savepoint
- **THEN** Undo removes just those copies in one action. Redo restores the exact entries, order, keys, bindings and curves together. Revisions keep advancing, dirty state follows the revisited savepoint and a new committed branch invalidates the old redo
