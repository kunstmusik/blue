# Proposal

## Why

Score and library drafts already request JavaScript and Python, but the desktop ships neither grammar. Composers see plain text even for explicitly typed source.

## What Changes

- Enable incremental syntax colors in typed script editors, including Python note processor source, without running the text.
- Keep ordinary text, Csound buffers and console behavior independent.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Render source according to the language assigned to the field.

## Impact

Changes the desktop editor bindings, Kit features, lockfile and packaged notices. Project formats, execution permissions and runtime dependencies on external interpreters stay unchanged.
