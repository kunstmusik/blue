## Why

The Rust reader rejects all 77 distinct bundled files at the Phase 5.5 baseline. Most first errors concern historical time representations. Phase 6 starts with project compatibility so the desktop can open real compositions.

## What Changes

- Recognize legacy tempo locations, inline timing state and historical ruler fields with explicit validation and conflict handling.
- Handle the documented inactive settings, shared height, historical labels and missing IDs revealed by the first successful timing migrations. Preserve authored data, detect collisions and reject unsupported families.
- Compare original files and independently normalized inputs. Preserve a bounded reader and expose the next unsupported forms.
- Treat CSD compatibility and interactive editing as separate checks.

## Capabilities

### Modified Capabilities

- `project-xml` gains documented historical tempo, ruler and zoom migrations.

## Impact

The portable model, XML reader, tests and example inventory change. No shell, release or execution defaults change. The pre-research review keeps the existing GPL scope, Blue MIT notice, Java behavioral references and licensed examples in place.
