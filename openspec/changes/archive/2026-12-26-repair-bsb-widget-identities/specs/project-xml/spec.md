## ADDED Requirements

### Requirement: Repair duplicate BSB widget identities

The shared project and standalone resource reader SHALL keep the first addressable occurrence of an explicit widget identity within one interface and assign deterministic free IDs to later occurrences, including nested groups and slider bank children. It MUST reserve all authored IDs before allocating, warn at each repaired source and preserve authored names, bindings, presets, parameter and automation identities.

#### Scenario: Later explicit ID overlaps a repair candidate

- **WHEN** a repeated widget ID precedes a widget with an explicit allocator-shaped ID
- **THEN** the reader retains both original first occurrences, reports R-BSB-IDENTITY for the repeated occurrence and saves a unique replacement that loads without another repair.

#### Scenario: A repeated ID has conflicting aliases

- **WHEN** a widget repeats an earlier ID but its own aliases disagree
- **THEN** loading fails at the offending source without replacing the current document.

#### Scenario: Interface container and child share an ID

- **WHEN** an explicit interface root ID also occurs on a child control
- **THEN** the reader retains both IDs without a duplicate warning, addresses the child for edits and reserves the root ID when generating missing IDs.

## MODIFIED Requirements

### Requirement: Canonical project round trips

The reader MUST migrate project structure on the raw tree before hydration. The typed writer SHALL preserve significant text, metadata, identities and reference relationships, emit canonical names and return detached XML. Missing parameter IDs MUST use the caller's fresh namespace and skip reserved keys. Duplicate authored IDs within a required uniqueness scope MUST fail except for the documented BSB widget identity repair.

#### Scenario: Sparse project with omitted mixer

- **WHEN** the caller loads the [sine example](../../../skills/blue-projects/assets/example.blue)
- **THEN** the default disabled mixer receives distinct parameter IDs in Volume, Pan, Width, Dual Left, Dual Right order, and reopening the save preserves those IDs and produces byte-identical XML.

#### Scenario: Historical object references

- **WHEN** a sound-object library item lacks an ID and nested instances use its original index
- **THEN** the loader assigns a free ID and remaps those references, rejecting unresolved references or cycles.
