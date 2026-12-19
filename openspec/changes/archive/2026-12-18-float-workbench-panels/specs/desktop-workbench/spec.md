## ADDED Requirements

### Requirement: Native floating workbench frames

The desktop SHALL float and dock editor and auxiliary tabs individually and in groups using native GPUI windows. The project SHALL retain one session, selection, draft set, history and player. Each frame MUST own focus and local UI dispatch. Project actions SHALL remain scoped to their owner.

#### Scenario: Reveal a floating editor

- **WHEN** a window command requests a panel already floating in the same project
- **THEN** the owning frame selects and focuses the existing view without duplicating the tab or changing another project

#### Scenario: Partial return and lost origin

- **WHEN** one tab docks and the rest of its frame follows
- **THEN** surviving peers recover their order and active selection and an unavailable group falls back to a visible destination

#### Scenario: Veto and cleanup

- **WHEN** an open fails, an invalid edit prevents closure or a stale callback arrives
- **THEN** no live panel or unsaved draft is lost and no other target is affected
- **WHEN** the parent project actually closes or resets its layout
- **THEN** its floating windows retire with no orphaned views or new player
