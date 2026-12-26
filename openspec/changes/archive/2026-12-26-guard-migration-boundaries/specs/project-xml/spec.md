## ADDED Requirements

### Requirement: Bounded historical identity allocation

The portable and maintained reference loaders SHALL preserve explicit identities and find a free generated key even after the largest exactly incrementable suffix. Allocation MUST leave ambiguous ordinal targets unresolved and fail atomically on conflicting input.

#### Scenario: Occupied endpoints

- **WHEN** existing IDs occupy suffixes at both ends of the supported cursor range
- **THEN** the next generated key skips occupied values and is stable on reload without changing references.

#### Scenario: Automation ID collides with a generated control

- **WHEN** an imported arrangement, Track or Mixer needs a synthesized ID that already occurs as an explicit control or an unresolved automation reference
- **THEN** keep the authored identity and choose a different generated ID. A missing target MUST stay available for intentional cleanup.

#### Scenario: Unsupported coordinates

- **WHEN** project time metadata or coordinates would require unsupported rounding or a conflicting time base
- **THEN** loading fails with a diagnostic and the prior document remains intact.

## MODIFIED Requirements

### Requirement: Canonical project round trips

The reader MUST migrate project structure on the raw tree before hydration. The typed writer SHALL preserve significant text, metadata, identities and reference relationships, emit canonical names and return detached XML. Missing parameter IDs MUST use the caller's fresh namespace and skip reserved keys. Duplicate authored IDs within a required uniqueness scope MUST still fail.

#### Scenario: Sparse project with omitted mixer

- **WHEN** the caller loads the [sine example](../../../skills/blue-projects/assets/example.blue)
- **THEN** the default disabled mixer receives distinct parameter IDs in Volume, Pan, Width, Dual Left, Dual Right order, and reopening the save preserves those IDs and produces byte-identical XML.

#### Scenario: Historical object references

- **WHEN** a sound-object library item lacks an ID and nested instances use its original index
- **THEN** the loader assigns a free ID and remaps those references, rejecting unresolved references or cycles.
