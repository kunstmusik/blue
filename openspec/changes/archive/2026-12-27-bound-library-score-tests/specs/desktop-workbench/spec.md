## MODIFIED Requirements

### Requirement: Test a detached user GenericScore draft

The Library Item Editor SHALL offer Test for an editable user GenericScore source, including Cmd/Ctrl+T while its code has focus. It SHALL validate the current draft and generate score text in a disposable document without accessing project execution grants, external runtimes or audio. Test SHALL leave saved items, pending edits, active project history and playback unchanged. Each editor SHALL run at most one generator at a time and retain at most one current waiting Test.

#### Scenario: Inspect unsaved notes

- **WHEN** a composer changes the source and duration of a saved GenericScore and chooses Test before saving
- **THEN** Generated Score shows the result of the pending fields at beat zero, independent of the stored start and current project
- **AND** dismissing the result restores editing focus and leaves the draft available

#### Scenario: Correct an invalid field

- **WHEN** a pending field fails validation or score generation fails
- **THEN** the editor presents the current diagnostic and preserves the input for correction without using an older result

#### Scenario: Retire a request

- **WHEN** the composer cancels, edits the input or switches items before Test completes
- **THEN** neither success nor failure from the old request can open a dialog, steal focus or cancel a newer request
- **AND** unfinished input composition and competing prompts prevent a new Test from starting

#### Scenario: Protect other editors

- **WHEN** a composer requests Test with an unfinished Pattern field in the same frame
- **THEN** presenting and dismissing Generated Score preserves that draft, project history, redo and playback
- **AND** a competing prompt in another project frame or an editor hidden by dock zoom prevents presentation
- **AND** when opening the result could publish or discard an unrelated pending field such as a Mixer level, Test explains the conflict and preserves input focus

#### Scenario: Test successive edits while a cancelled generator drains

- **WHEN** a composer changes the draft and requests Test repeatedly before an earlier generation finishes
- **THEN** only the latest still-valid waiting Test starts after that generation finishes
- **AND** cancelling, editing or closing before the waiting request starts prevents that generation and leaves no stale dialog
