## ADDED Requirements

### Requirement: Explicit historical Score timing

The maintained writer SHALL preserve an explicitly unsupported timing mode and any authored repeat point on Zak and embedded CSD objects through load, copy and repeated saves. A reader that cannot represent this combination safely MUST diagnose it before replacing the project.

#### Scenario: Retained value in properties

- **WHEN** an imported Zak object has an explicit unsupported mode
- **THEN** identify the retained state without presenting it as an available edit. Allow a normal mode change with undo back to the retained state.

#### Scenario: Sentinel and repeat point

- **WHEN** a numeric or named unsupported mode and a typed repeat point are present
- **THEN** the writer emits the equivalent sentinel and repeat position on each save.

#### Scenario: No explicit override

- **WHEN** an object uses its normal default behavior
- **THEN** normal timing behavior and the existing default encoding remain intact.

#### Scenario: Fixed Comment and AudioFile timing

- **WHEN** Comment or AudioFile declares the historical unsupported mode or the scalar disabled repeat marker
- **THEN** the native and WASM readers preserve fixed timing and canonicalize those markers away. Refuse any actual repeat position or editable timing mode before publication.

## MODIFIED Requirements

### Requirement: Preserve Zak lines and frozen originals

The shared reader SHALL accept the short and fully qualified ZakLineObject and FrozenSoundObject tags in supported project and standalone SoundObject positions. It SHALL preserve typed values on canonical reload without executing nested content or reading wave files.

#### Scenario: Numbered Zak lines

- **WHEN** a Zak object contains ordered unique nonnegative channel numbers and historical or current line points
- **THEN** its Zak space, channels, bounds, resolution, color, flags and points survive saving as version-two lines without variable names

#### Scenario: Ambiguous Zak timing

- **WHEN** competing behavior fields or duplicate repeat positions occur on a Zak object
- **THEN** refuse to choose between them and leave the active project unchanged.

#### Scenario: Explicit historical Zak timing

- **WHEN** a Zak object explicitly supplies `-1` or `NOT_SUPPORTED` for its time behavior
- **THEN** retain the sentinel and any repeat point across saves. Zak generation continues to use placement coordinates.

#### Scenario: Frozen original

- **WHEN** a frozen object has an optional positive channel count, wave filename and at most one nested original
- **THEN** save preserves the filename text and optional fields, recursively applies the owning readers and validates nested library references without offering the original as an active placement

#### Scenario: Failed replacement

- **WHEN** a load contains negative, missing, named or repeated Zak channels, invalid frozen channel counts, conflicting children or invalid nested data
- **THEN** the reader reports the offending input and preserves the active document

#### Scenario: Unsupported rendering

- **WHEN** a render requests a Zak or Frozen object outside the supported generation profile
- **THEN** the compiler reports the limitation, preserves the model and never substitutes a hidden original. XML loading alone neither authorizes media access nor rules out generation of supported placements

### Requirement: Embedded CSD object retention

The Score and standalone XML readers MUST accept the Electron CSDSoundObject type in short and blue.soundObject qualified form, retain the complete typed text and shared fields, and write the canonical short type. They MUST NOT execute embedded content as part of loading.

#### Scenario: Inert object with authored text

- **WHEN** a project or resource contains an embedded CSD with significant whitespace or escaped XML
- **THEN** saving and reloading preserves its text, timing and supported references, without granting execution. An active object requiring unsupported compilation reports a diagnostic.

#### Scenario: Removing an imported object

- **WHEN** a standalone or independent shared copy is placed and the project is reopened
- **THEN** the user can copy, remove, undo and redo that placement while its stored text and processor chain stay out of unsupported editors.

#### Scenario: Historical timing in retained content

- **WHEN** the embedded CSD uses either the named unsupported behavior or its numeric negative-one equivalent
- **THEN** preserve the explicit behavior and any repeat point without enabling compilation.

#### Scenario: Malformed payload

- **WHEN** a duplicate, nested or unknown payload field is encountered or the timing value is outside the supported forms
- **THEN** reject the input with a source diagnostic and preserve the active document.
