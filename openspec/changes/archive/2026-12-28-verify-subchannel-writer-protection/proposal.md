## Why

A saved instrument and its still sounding version may reference different Subchannels. Removing a referenced destination could cut off audio or leave an unresolved writer in the saved document.

## What Changes

Verify protections through rejection, correction, deletion, Undo, Redo, Save As and a fresh performance. Exercise both named outputs and their generated Csound aliases.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Distinguish authored references from running writers across Save As.

## Impact

Desktop regression checks and any demonstrated corrections to Mixer ownership. No new permissions, dependencies or audio devices.
