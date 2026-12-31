## ADDED Requirements

### Requirement: Reconcile shared assignment removal and restoration

During a qualified Clip performance the desktop SHALL reconcile a matching assignment withdrawal or restoration without applying unpublished source text or reassigning held voices.

#### Scenario: Retire or restore an assignment

- **WHEN** a qualified project operation disables or removes a shared assignment and Undo restores that owner
- **THEN** retirement prevents new attacks while retained notes finish, and confirmed restoration permits future attacks using the last confirmed body

#### Scenario: Reverse an outstanding change

- **WHEN** a pending change is superseded by history or a new performance
- **THEN** a late receipt cannot label another owner or performance as current and unrelated pending changes remain recoverable
