## Why

An ordinary Score processor can first resolve its automation target at the same boundary where a new snapshot becomes current. The host needs evidence that a full retirement queue will not defer a newly acknowledged batch after normal store reclamation resumes.

## What Changes

- Exercise the production batch and binding paths after forcing retirement pressure in a native test.
- Keep the delivery protocol and runtime behavior unchanged.

## Capabilities

### Modified Capabilities

- `host-execution` — Qualify first-block automation after publication resumes.

## Impact

Native engine regression coverage only.
