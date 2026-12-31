## MODIFIED Requirements

### Requirement: Temporary preview of a collapsed auxiliary tab

The workbench SHALL preview only the activated tab of a collapsed left, bottom or right dock over the existing workspace. Tab activation alone SHALL leave the group collapsed. Explicit Window commands, panel shortcuts, programmatic reveals and group zoom SHALL retain their established behavior. The preview SHALL dismiss on departure from its focus scope, subject to draft validation. The preview SHALL resize independently and remember its size per panel and edge.

#### Scenario: Select a collapsed tab

- **WHEN** a composer clicks a visible collapsed tab or activates it with Enter or Space after minimizing a group, collapsing a dock or restoring a closed layout
- **THEN** the selected pane alone appears and receives focus, its tab indicates expansion and the underlying workspace retains its bounds
- **AND** the same behavior applies to a lone title and to an already selected member of a multi-tab group

#### Scenario: Switch and toggle

- **WHEN** another collapsed tab is activated while a preview is visible and validation succeeds
- **THEN** the new preview replaces the previous one without docking either panel
- **AND** activating that same tab again dismisses it once and leaves its collapsed tab reachable

#### Scenario: Leave the preview

- **WHEN** a composer presses outside, moves keyboard focus to another workbench control or activates an unrelated window, including a detached panel or another project
- **THEN** after successful validation the preview hides without stealing the destination’s focus, swallowing its action or reopening on return
- **AND** the collapsed tabs remain available in their original order

#### Scenario: Interact inside a preview

- **WHEN** focus moves between the panel and its header, into a nested menu, picker or dialog it owns, or temporarily to its native prompt
- **THEN** the preview stays open through that interaction and remains open if focus returns inside it
- **AND** a subsequent departure dismisses it normally

#### Scenario: Invalid pending input

- **WHEN** a switch or dismissal would abandon a draft that fails the existing editor validation
- **THEN** the preview and pending input remain recoverable without a partial transition, and correcting or cancelling the edit permits a later dismissal

#### Scenario: Explicit panel and group actions

- **WHEN** the user pins, floats or closes the previewed panel
- **THEN** only that panel changes presentation and later focus loss does not hide a pinned or floating panel
- **AND** explicit group restore or reopening the dock restores the remaining layout, respecting tab order, selection and available size

#### Scenario: Stale focus changes and layout recovery

- **WHEN** a delayed focus check arrives after switching, reopening the same panel, resetting the layout or replacing its owning window
- **THEN** it cannot affect the current presentation or another project
- **AND** previewing alone neither creates history nor changes dirty state, and reopening a saved collapsed layout restores no transient preview

#### Scenario: Minimized tools beside a collapsed split

- **WHEN** a user minimizes an individual tool, collapses another group on that edge, previews a tab and reopens the dock with Toggle Dock
- **THEN** only the previously docked subset returns and Toggle Dock remains available before and after restart
- **AND** the individually parked tool stays minimized with its original target and position

#### Scenario: Deliberate reveal, restore or zoom

- **WHEN** the user invokes a Window command, shortcut or programmatic reveal for a collapsed panel
- **THEN** reveal its owning panel through the existing registry, without creating a duplicate
- **AND** Shift+Escape on a focused preview pins it before applying group zoom
- **AND** an explicit restore selects the visible preview in its group, or the original active tab if the preview has already been dismissed

#### Scenario: Resize over a populated dock

- **WHEN** a composer drags the inner edge of a minimized preview, even where it coincides with the splitter of an open dock
- **THEN** the preview alone changes size live, stays anchored to its rail and tracks movement beyond its original bounds
- **AND** the underlying dock retains its bounds, visibility, active tab, order and saved size through release, dismissal and reopening

#### Scenario: Remember sizes independently

- **WHEN** a composer resizes Mixer and Output to different heights, pins both, resizes the bottom dock and minimizes them again
- **THEN** each uses the common group size while docked and recovers its own preview height when reopened
- **AND** the workbench remembers separate left and right widths for each panel across layout saves and restarts, clamps to available space and accepts old layouts without preview sizes

#### Scenario: Interrupt a resize

- **WHEN** Escape, focus loss, a geometry or zoom change, preview switch, pin, float, close or layout reset interrupts a drag
- **THEN** the workbench releases capture and discards the transient size, and a stale release cannot modify the current layout
- **AND** resizing preserves draft validation, project history and dirty state
