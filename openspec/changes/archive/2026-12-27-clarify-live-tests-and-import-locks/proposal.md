## Why

A substantial live engine suite shares a file with production code. Media import uses a stateless lock across filesystem checks and needs a precise recovery rule.

## What Changes

Move the substantial live tests to an ordinary sibling test module and preserve the existing test names. Document why a lock over unit may be acquired after interruption when the caller validates all filesystem state again.

## Capabilities

No runtime requirement changes. This is an engineering follow-up to the Phase 217 audit.

## Impact

Keep mutable permission, document and playback state fail-closed. Test a poisoned stateless lock, cleanup, revalidation of a changed destination and safe retry.
