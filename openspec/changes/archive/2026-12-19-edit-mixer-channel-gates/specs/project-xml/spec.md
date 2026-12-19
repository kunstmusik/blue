## ADDED Requirements

### Requirement: Unnamed Track mixer sources

A project SHALL preserve an explicitly empty channel name on a uniquely linked, grouped Track source. Derived display captions SHALL stay outside XML.

#### Scenario: Unnamed tracks in two lists

- **WHEN** native and WASM callers load a project with associated Track lists and empty source names, edit another field, save and reload
- **THEN** the empty names, associations and list order survive and the numbered fallback caption never becomes the authored name

#### Scenario: Invalid name in another role

- **WHEN** a required name is absent, the empty name has no resolved Track association or the empty name belongs to an Orchestra channel, return or Master
- **THEN** loading reports the affected channel and cannot replace the previous accepted document
