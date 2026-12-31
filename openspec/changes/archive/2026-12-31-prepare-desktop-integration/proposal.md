## Why

The main Rust desktop is ready for integration review. The current branch-only Windows exFAT check would stop exercising publication on develop after integration.

## What Changes

- Qualify the pushed candidate and carry Windows exFAT checks to trusted develop pushes.
- Verify the proposed integration in a draft PR. Preserve branch triggers, the full tester matrix and release boundaries.

## Capabilities

This changes CI coverage only. The existing verified Windows exFAT export requirement and the desktop product contract are unchanged.

## Impact

Desktop workflow, PowerShell preflight, workflow validation, tests and maintainer evidence. No merge, branch protection change, tag or promotion.
