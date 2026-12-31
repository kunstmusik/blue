## MODIFIED Requirements

### Requirement: Preserve Zak lines and frozen originals

The shared reader SHALL accept the short and fully qualified ZakLineObject and FrozenSoundObject tags in supported project and standalone SoundObject positions. It SHALL preserve typed values on canonical reload without executing nested content or reading wave files.

#### Scenario: Numbered Zak lines

- **WHEN** a Zak object contains ordered unique nonnegative channel numbers and historical or current line points
- **THEN** its Zak space, channels, bounds, resolution, color, flags and points survive saving as version-two lines without variable names

#### Scenario: Ambiguous Zak timing

- **WHEN** a Zak object explicitly supplies `-1` or `NOT_SUPPORTED` for its time behavior
- **THEN** the reader reports unsupported timing at the field and leaves the active document intact

#### Scenario: Frozen original

- **WHEN** a frozen object has an optional positive channel count, wave filename and at most one nested original
- **THEN** save preserves the filename text and optional fields, recursively applies the owning readers and validates nested library references without offering the original as an active placement

#### Scenario: Failed replacement

- **WHEN** a load contains negative, missing, named or repeated Zak channels, invalid frozen channel counts, conflicting children or invalid nested data
- **THEN** the reader reports the offending input and preserves the active document

#### Scenario: Unsupported rendering

- **WHEN** a render requests a Zak or Frozen object outside the supported generation profile
- **THEN** the compiler reports the limitation, preserves the model and never substitutes a hidden original. XML loading alone neither authorizes media access nor rules out generation of supported placements
