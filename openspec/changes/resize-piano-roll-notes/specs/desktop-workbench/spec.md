## ADDED Requirements

### Requirement: Piano roll note edge targeting

The desktop SHALL offer a horizontal resize cursor and gesture on either end of the topmost existing note in the visible editable piano roll. The body SHALL retain its time and pitch move gesture. Hover and press SHALL agree at all app zoom levels.

#### Scenario: Keep a short note movable

- **WHEN** the pointer is inside the note's full hit width, with a minimum width of four logical pixels at 100% zoom
- **THEN** distances strictly below the lesser of five logical pixels and one third of that width select the corresponding edge
- **AND** the middle and the exact thresholds select the body, including on a four-pixel note

#### Scenario: Overlap and clipping

- **WHEN** notes overlap or a viewport cuts through a note
- **THEN** the last authored hit wins and edge distances use its original bounds so the cut cannot create a new edge
- **AND** the ruler, pitch labels, scrollbars, masked areas and space below the last pitch cannot start or accept a resize

#### Scenario: Resolve a pitch boundary once

- **WHEN** the pointer lies exactly between two pitch rows
- **THEN** only the row beginning at that boundary can claim it, keeping the desktop's half-open rows where Electron includes both boundaries

### Requirement: Piano roll note resize gesture

The desktop SHALL let an unmodified primary drag adjust one edge in roll-local time while keeping the opposite edge and pitch fixed. It SHALL preview the result with the existing selection styling, enforce a minimum duration of five unzoomed pixels at the roll's horizontal scale and apply the roll's snap when enabled.

#### Scenario: Trim either side with beat snap

- **WHEN** the roll uses 64 pixels per beat and a one-beat grid, and a note spans beats 0 through 4
- **THEN** dragging its right edge left by 48 logical pixels at 100% keeps the end at 4 and dragging it left by 64 sets the end to 3
- **AND** dragging the left edge of that three-beat note right by 32 logical pixels rounds its start to 1, while dragging close to beat 3 backs the start off to 2
- **AND** the same beat displacements at other app zoom levels produce the same timing

#### Scenario: Resize without snap

- **WHEN** snapping is off and a user drags horizontally from inside an edge zone
- **THEN** the edge follows the pointer displacement from the press without jumping to the pointer or changing pitch
- **AND** the left edge stops at zero or the minimum duration, the right edge preserves even a signed start, and a left drag with no feasible nonnegative start leaves the note unchanged

#### Scenario: Protect a note at zero and avoid rounding-only edits

- **WHEN** a left drag at 64 pixels per beat with beat snap starts from (0.005, 0.073125) and moves right one pixel
- **THEN** the result is (0, 0.078125), preventing Electron's floating-point step back before beat zero
- **AND** the same one-pixel gesture from (1, 0.4) preserves the exact original pair and redo because the start snaps back to 1

#### Scenario: Keep a preview visible over another note

- **WHEN** a dragged note overlaps a sibling or extends the former time range
- **THEN** the desktop keeps the preview in front and the scroll geometry fixed until commit so the user can follow the dragged edge
- **AND** the committed view resumes authored paint order and updates its time extent, whereas Electron uses authored order and can grow the extent during preview

#### Scenario: Publish the final timing once

- **WHEN** a user releases a changed resize in the visible grid with the same editable target and gesture still valid
- **THEN** the release uses the final pointer position even if the last preview was elsewhere, keeps the note selected and publishes one undoable resize that invalidates stale playback
- **AND** selection, preview, a click, vertical-only motion and returning to the original horizontal position have no durable effect, safeguarding off-grid notes that Electron can snap on motion

#### Scenario: Discard a superseded resize

- **WHEN** the user cancels, releases outside the grid, loses capture, focus or activation, starts a competing command, or the pane, geometry, selection, document or revision becomes invalid
- **THEN** the editor discards the preview and any stale submission without applying a resize or consuming redo
- **AND** a late release cannot edit a subsequently selected note or placement
- **AND** where Electron can settle its last preview on release or a history command, the desktop requires a valid final position and uninterrupted ownership to avoid a hidden commit
