## Why

Principle IV previously prohibited desktop JavaScript. The owner authorized a narrow opt-in for trusted projects to enable authored music and interactive evaluation.

## What Changes

- Require a separate explicit JavaScript grant for a trusted project and isolate the native VM from host services.
- Bound heap, stack, input, output and time, support cancellation and retire old sessions on project replacement.
- Amend Principle IV and synchronize the desktop grant, packaging and development documentation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `host-execution` — Bounded project JavaScript sessions.

## Impact

Use QuickJS-NG through the existing native host in an isolated VM on a worker. Expose no files, native services, module loader or Node. This is an in-process runtime for trusted inputs. External commands remain unavailable.
