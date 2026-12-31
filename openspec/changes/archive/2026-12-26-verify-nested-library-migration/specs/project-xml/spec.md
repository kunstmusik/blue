## ADDED Requirements

### Requirement: Historical SoundObject library hierarchy

Native library migration SHALL preserve the hierarchy and sibling order of verified Java SoundObject library folder forms under the fixed library root. The maintained readers MUST restore mixed order on current export when the database retains distinct source indices. The top-level resource kind MUST continue to control validation and publication.

#### Scenario: Nested resource categories

- **WHEN** a supported historical folder appears inside a SoundObject category
- **THEN** preserve its descendants and names through import, export and reopening in a current reader.

#### Scenario: Manual import of a new branch

- **WHEN** two SoundObject folders share a name and no matching destination existed before the current source
- **THEN** keep both as independent siblings. Retain the normal preview and conflict rules for existing destinations.

#### Scenario: Invalid folder or cross-kind data

- **WHEN** a category structure violates the approved historical form, would change a nested name or exceeds the native limit of 128 SoundObject folders on a path
- **THEN** reject the category structure without partial publication, renaming or modification of the original.
