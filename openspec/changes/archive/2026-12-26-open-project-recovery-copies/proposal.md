## Why

A composer with only a .blue~ file cannot select it through Open. Recent Projects also fails to recover a missing original even when a valid copy survives.

## What Changes

- Accept .blue~ alongside .blue through the existing picker and project drops.
- Offer validated recovery copies when the original is missing. Explicit selection also works for older copies.
- Suggest the original path in Save As without binding it as the document or granting access to media or scripts.

## Capabilities

### Modified Capabilities

- `desktop-workbench` gains ordinary project opening for recovery copies.

## Impact

GPUI file routing, recovery discovery and Save As suggestions. No format, engine or dependency changes.
