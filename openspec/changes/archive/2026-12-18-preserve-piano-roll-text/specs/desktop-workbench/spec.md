## ADDED Requirements

### Requirement: Preserve piano roll text in property and override drafts

The editor SHALL keep accepted whitespace in note templates, instrument IDs and existing field names through edit, paste, commit and cancellation.

#### Scenario: Change a trailing template argument

- **WHEN** a composer edits the end of a template containing a tab or line break
- **THEN** unchanged Csound tokens keep their original separators in the project and after save and reopen
- **AND** a pasted invalid name is rejected without committing a normalized replacement
