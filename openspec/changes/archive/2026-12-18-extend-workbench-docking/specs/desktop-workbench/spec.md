## ADDED Requirements

### Requirement: Workbench edge docks and group zoom

The workbench SHALL support moving a live auxiliary tab or a group to the left, bottom and right including empty destinations, using pointer and explicit commands. It SHALL preserve tab order, active selection and independent dock sizes. The user MUST be able to minimize, reveal and pin panels without duplicating a view. Shift+Escape and the Kit zoom button SHALL maximize and restore the focused group, including tabs, independently of application and system zoom.

#### Scenario: Group move and recovery

- **WHEN** an auxiliary group moves to an empty edge, then a panel is minimized and pinned
- **THEN** each panel appears exactly once and closing the last tab leaves no orphan splitter

#### Scenario: Stale drag

- **WHEN** the source disappears or the user cancels a drag
- **THEN** the drop does not retarget another panel and no document history entry is created

#### Scenario: Group zoom

- **WHEN** a docked editor is maximized, the app is resized and the group is restored
- **THEN** the tab bar remains accessible and the previous layout returns within the available bounds
