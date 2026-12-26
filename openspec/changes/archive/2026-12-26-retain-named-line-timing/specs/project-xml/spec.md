## MODIFIED Requirements

### Requirement: Explicit historical Score timing

The maintained writer SHALL preserve an explicitly unsupported timing mode and any authored repeat point on named lines, Zak lines and embedded CSD objects through load, copy and repeated saves. A reader that cannot represent this combination safely MUST diagnose it before replacing the project.

#### Scenario: Retained value in properties

- **WHEN** an imported LineObject or ZakLineObject has an explicit unsupported mode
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

#### Scenario: Empty line name

- **WHEN** a line has neither name attribute, or its name or equivalent historical alias is explicitly empty
- **THEN** generate the indexed default before collision checks and use the same name in XML and CSD. Reject a conflict with another control before replacement.

#### Scenario: Named control line in a clipped range

- **WHEN** an imported named control line has explicitly unsupported timing and an inactive repeat position
- **THEN** preserve its control points and placement. Generate the same events over the requested range as a line with the ordinary default.
