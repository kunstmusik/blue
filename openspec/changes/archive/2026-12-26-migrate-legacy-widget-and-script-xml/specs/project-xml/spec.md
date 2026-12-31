## ADDED Requirements

### Requirement: Historical script class names

The shared instrument and SoundObject readers MUST map the two documented fully qualified Rhino class names to JavaScriptInstrument and JavaScriptObject before model publication. Loading SHALL preserve code as inert data without granting execution.

#### Scenario: Canonical script reload

- **WHEN** Blue loads a project or a standalone resource with a Java Rhino class
- **THEN** saving uses the corresponding JavaScript type with the same script content. Reopening does not reapply the alias or lose text.

#### Scenario: Unknown class

- **WHEN** an input has a similar unsupported class or an unexpected script member
- **THEN** loading fails before replacing any project or resource.

### Requirement: Shared BSB metadata migration

The widget reader SHALL preserve supported historical id and groupName forms and parameterName independently of project version. It MUST diagnose contradictory identities and unsafe conversions before publishing the widget.

#### Scenario: Nested interface

- **WHEN** an instrument or effect contains nested groups and controls with historical IDs or parameter metadata
- **THEN** the normalized identifiers, names, parameters and authored values survive saving and canonical reload through the shared class loader.

#### Scenario: Conflicting input

- **WHEN** competing legacy and current IDs refer to different values
- **THEN** the reader refuses the input with the original source path and retains the previous project.
