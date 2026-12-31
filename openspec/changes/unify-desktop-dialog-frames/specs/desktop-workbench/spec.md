## ADDED Requirements

### Requirement: Shared desktop dialog frames

The desktop SHALL apply a consistent background, border, corner radius, scalable inset and entrance behavior to shared dialog frames. Edge-to-edge editors MAY own their internal spacing. Non-destructive confirmation actions in Effect, timing map, ruler and preset editors SHALL be visually distinct from cancellation.

#### Scenario: Open and operate a dialog

- **WHEN** a user opens a dialog at a supported zoom
- **THEN** the common frame appears without entrance motion and preserves accessible names, scrolling and the dialog's explicit close controls

#### Scenario: Confirm a staged edit

- **WHEN** a composer chooses between Cancel and OK in the ruler editor
- **THEN** the primary OK action follows Cancel and keyboard and pointer acceptance retain their behavior
