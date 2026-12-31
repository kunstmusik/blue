## ADDED Requirements

### Requirement: Specialized standalone library fields

Blue SHALL edit detached script instruments, scripted SoundObjects, External and AudioFile text through validated standalone drafts, preserving independent identities and untouched data.

#### Scenario: Two similar resources

- **WHEN** two same-name user nodes have different drafts
- **THEN** editing or rejecting one preserves the other and the active project

#### Scenario: Script or media source

- **WHEN** a user changes text on an eligible resource
- **THEN** the saved fields survive reload without running scripts or opening the authored file
