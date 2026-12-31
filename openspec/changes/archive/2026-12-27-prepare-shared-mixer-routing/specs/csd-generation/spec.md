## ADDED Requirements

### Requirement: Prepare dynamic routes for a shared Clips graph

The compiler SHALL offer a matching dynamic routing companion for a qualified shared stereo Clips graph and SHALL retain the original ordinary startup on refusal. All source instruments MUST precede the final Mixer in execution order.

#### Scenario: Shared startup

- **WHEN** a supported single GenericInstrument graph gains its shared input controls
- **THEN** only the intended Mixer region changes and shared events, source buses, controls and startup identity remain intact

#### Scenario: Different source

- **WHEN** a supplied plan or startup text differs, or an unsupported graph is requested
- **THEN** the compiler refuses a dynamic companion without changing ordinary compilation
