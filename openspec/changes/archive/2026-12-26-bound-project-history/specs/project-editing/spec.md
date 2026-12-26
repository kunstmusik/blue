## ADDED Requirements

### Requirement: Bounded desktop project history

Each desktop project SHALL bound combined undo and redo by 200 complete actions and 64 MiB of estimated retained data. History metadata SHALL include the limits and current charges. Eviction SHALL discard complete oldest actions only, preserving reachable undo and redo order, independent savepoint identity and the Freeze filename high-water mark.

#### Scenario: Advance beyond a checkpoint

- **WHEN** a successful edit exceeds either retention limit
- **THEN** discard the oldest complete applied entries until both limits hold
- **AND** only the saved history token can become clean, even at the new undo floor
- **AND** a successful branch discards redo while no-op and rejected edits preserve it

#### Scenario: A single action cannot fit

- **WHEN** one proposed action exceeds the byte budget
- **THEN** leave the project, drafts, recovery data, existing history and playback untouched unless the user explicitly approves resetting that project's history for this edit
- **AND** default to cancellation, refuse unattended writes and reject stale consent
- **AND** on approved publication advance the revision, preserve dirty-state accuracy and clear both stacks without retaining the oversized inverse

#### Scenario: Retain both directions

- **WHEN** undo exchanges a small inverse for a large redo record
- **THEN** count the retained redo including selection metadata against the same budget
- **AND** replay the same stable identities and restore the original selection when still reachable

#### Scenario: Protect the last usable undo after an XML rejection

- **WHEN** a save or current recovery attempt rejects the project's XML and another proposed edit would evict an older action or discard a redo branch
- **THEN** verify the proposed XML can reopen before publishing it
- **AND** if it cannot, preserve the previous document, undo and redo authority and saved file

#### Scenario: Repeat a permitted edit

- **WHEN** the user approves one oversized edit
- **THEN** require a fresh matching submission from the same project frame within 30 seconds and revalidate ownership, typed intent, targets and any Save As destination
- **AND** allow newly allocated IDs for the same creation request while rejecting a different target even if its authored content is identical
- **AND** refuse unattended editor settlement that could approve, prompt for or consume a reset
