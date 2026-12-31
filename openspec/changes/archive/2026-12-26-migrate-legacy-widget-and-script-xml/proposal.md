## Why

Older instruments and Score objects still accepted by Java, and BSB widget properties written by Electron, can block Rust project or resource imports. These failures are independent of project release numbers.

## What Changes

Normalize the two Java Rhino class names, preserve historical widget identity and parameter metadata, and verify the different input dialects with reusable XML probes. Reject unsupported or contradictory aliases without introducing a new runtime.

## Capabilities

### Modified Capabilities

- `project-xml` — Class-local compatibility for script resources and widgets.

## Impact

Phase 219b affects the shared portable loaders and regression tests. Retain the current loading and grant boundaries. No script evaluation.
