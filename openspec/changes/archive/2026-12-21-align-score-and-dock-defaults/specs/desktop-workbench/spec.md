## ADDED Requirements

### Requirement: Fresh Score and dock defaults match Electron

Opening an editable project with no saved layout SHALL display `Score` (active) and `Project Properties` in the center dock, place `Mixer` then `Output` on the collapsed bottom rail when no `GenericScore` is selected (even when `mixer.enabled` is false), preserve the high-zoom vertical dock budget without adding an extra bottom rail under an auto-opened `Score Object Editor`, and omit the redundant group banner above a single root `PolyObject` named `"Score"` with no note processors attached.

#### Scenario: Fresh editable project with default Score and disabled Mixer

- **WHEN** `rust/fixtures/scheduled-piano-roll.blue` opens with no saved layout at `1200×768 / 100%`, `900×650 / 120%`, or `1200×768 / 150%` (display scale 2)
- **THEN** `Score` is active alongside `Project Properties`, no right dock or rail is shown, the bottom rail shows `Mixer` then `Output`, the `Piano` layer sits directly below the primary ruler with row height `22 * scale` px and beat spacing `100 * scale` px/beat, and the transport wraps cleanly with centered time cards and visible `All Notes Off`

#### Scenario: Group banner remains visible when note processors are present

- **WHEN** a single root `PolyObject` named `"Score"` has attached note processors
- **THEN** the group banner remains rendered so the group note processor control stays reachable

### Requirement: Collapsed rail and slideout labels match Electron

Bottom-rail buttons and slideout headers SHALL display Electron's `auxiliaryRailLabel` text while preserving full panel titles for tooltips, accessibility labels, and `blue-rail-{title}` selectors.

#### Scenario: Minimized panel rail labels match Electron

- **WHEN** panels such as `Score Object Editor` or `Score Object Properties` are minimized to the bottom rail or opened as a slideout
- **THEN** the visible rail button and slideout header display Electron's `auxiliaryRailLabel` (`"Score Editor"`, `"Properties"`, etc.) while tooltips, accessibility labels, and `blue-rail-{title}` selectors preserve the full panel title

### Requirement: Saved layout migration remains independent and atomic

Saved v1 workbench layouts without `MixerTopComponent`, layouts containing `[Mixer, Output]`, and layouts referencing retired panels (`ProjectDetails`, `Syntax`) SHALL restore cleanly without losing valid docks, rails, closed origins, floating frames, or project history. Invalid or unsupported-version layout envelopes SHALL be rejected atomically in favor of defaults, and `ResetLayout` SHALL restore fresh defaults without discarding unsaved project edits.

#### Scenario: Legacy v1 layout without MixerTopComponent restores cleanly

- **WHEN** a valid v1 saved project layout omitting `MixerTopComponent` is loaded
- **THEN** surviving docks, rails, closed origins, and floating frames restore without falling back to defaults and `ShowMixer` still opens the Mixer panel

#### Scenario: ResetLayout restores defaults while preserving unsaved edits

- **WHEN** `ResetLayout` runs on an editable project containing unsaved edits and customized docks
- **THEN** the workbench returns to fresh defaults (`Score` active with `Project Properties`, `[Mixer, Output]` on the bottom rail when no phrase is selected) while unsaved project edits and history remain intact
