## ADDED Requirements

### Requirement: Live instrument replacement qualification

The compiler SHALL distinguish eligible startup dependencies from a replacement and preserve ordinary generation. Replace an eligible GenericInstrument definition in a fixed score. Existing notes retain their definition and subsequent notes use the replacement.

#### Scenario: Apply a compatible revision

- **WHEN** a compatible edit is committed during an eligible performance
- **THEN** the active owner can adopt the prepared revision and its audible result is confirmed before reporting success

#### Scenario: Reject an invalid revision

- **WHEN** a revision cannot be proven compatible or is stale
- **THEN** the last confirmed state is preserved or the uncertain pass is retired and a later performance cannot consume the stale request
