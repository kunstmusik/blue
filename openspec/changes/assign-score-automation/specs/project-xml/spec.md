## ADDED Requirements

### Requirement: Preserve automation-bearing instruments

Project and applicable standalone instrument readers SHALL accept supported Track-owned instruments and BlueX7 parameter forms. Saving MUST retain identity, voice, fixed and automated state, exact resolution and assignment relationships independently of playback support.

#### Scenario: Track with mixed content

- **WHEN** a Track contains its own supported instrument, ordered automation IDs, SoundObjects and interleaved AudioClips, and an unrelated field is changed
- **THEN** native and WASM save and reload the same associations, enabled state, selected index, clip order and instrument data without resolving media or running scripts

#### Scenario: Automated BlueX7 and historical voice

- **WHEN** a current BlueX7 parameter list with an enabled line or a supported historical voice without that list is loaded, copied and reloaded
- **THEN** canonical output agrees with live TypeScript for descriptor domains, voice reconciliation, identities and automation, and an independent copy cannot mutate the original

#### Scenario: Reject malformed parameter ownership

- **WHEN** the instrument shape, identity, descriptor, bounds, point or exact resolution violates the supported format
- **THEN** the reader reports the failing member, preserves the last accepted document for recovery and prevents partial publication

#### Scenario: Preserve the selected parameter across readers

- **WHEN** a layer uses IDs such as `param-1` and `param_2` and a persisted selected index
- **THEN** supported reordering and reload in Rust and the live reference select the same semantic ID, and uncertain mappings cannot silently retarget edits
