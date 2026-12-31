## ADDED Requirements

### Requirement: Preserve exact decimal resolution on eligible inserted Score gains

The host SHALL apply a qualifying positive decimal resolution to the inserted automated gain with the original Score time and interpolation semantics. Manual values and mode switches SHALL remain independent of this resolution.

#### Scenario: A decimal line crosses a playback cut

- **WHEN** an eligible gain is pasted on the running ordinary Score
- **THEN** its initial value, outgoing segment and later rising and falling values match the fresh projected writer
- **AND** a resolution or projection that cannot guarantee the supported range is refused before adoption

#### Scenario: Hear the manual value then restore the line

- **WHEN** the composer removes automation, previews a manual amount and returns to the line
- **THEN** the manual amount retains its precision and the restored automation uses the original exact decimal resolution at elapsed Score time
- **AND** a stale writer cannot replace the restored line
