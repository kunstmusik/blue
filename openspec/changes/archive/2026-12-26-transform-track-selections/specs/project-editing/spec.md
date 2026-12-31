## ADDED Requirements

### Requirement: Arrange interleaved Track entries

Blue SHALL support Shift, Follow the Leader, Reverse, Align Left, Align Center and Align Right on eligible Track SoundObjects and AudioClips in one reversible edit. Track selection geometry SHALL use the earliest start and latest occupied end across the selection. Shift MAY operate on one item. Other arrangements require at least two items.

#### Scenario: Reverse intervals across a Track

- **WHEN** an object at beat 1 lasting 1 beat and a clip at beat 5 lasting 3 beats are reversed
- **THEN** their starts become 7 and 1 respectively, preserving keys, authored placement units, source bounds, duration, row and slot order
- **AND** undo and redo restore each complete state

#### Scenario: Align according to the selected surface

- **WHEN** two Track SoundObjects with those same intervals are aligned to center
- **THEN** they begin at 4 and 3, while corresponding Score SoundObjects align to 3.5 and 2.5 and reverse to 5 and 1

#### Scenario: Preserve history on rejection

- **WHEN** a transform mixes Track and Score entries, repeats a key, uses stale targets or produces an invalid start
- **THEN** reject the entire operation without changing XML, revision, keys or available redo

#### Scenario: Pack tied starts

- **WHEN** Follow the Leader encounters equal starts
- **THEN** it uses stable row and authored slot order across both entry types and places each following entry at the preceding item’s resolved destination end, subject to its own authored time precision

#### Scenario: Cross a tempo change with a bounded Original

- **WHEN** Follow the Leader moves a one-second Original from a 60 BPM section into a 120 BPM plateau starting at its new location
- **THEN** the following item begins two beats after the clip starts and the excerpt retains the same source seconds
- **AND** Align and Reverse use the original selection intervals to calculate destinations without stretching the source
