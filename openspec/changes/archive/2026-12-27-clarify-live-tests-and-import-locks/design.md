## Context

A substantial live engine suite shares a file with production code. Media import uses a stateless lock across filesystem checks and needs a precise recovery rule.

## Goals / Non-Goals

Preserve project files, public APIs, behavior, platform support and the independent Rust workspaces.

## Decisions

Move the substantial live tests to an ordinary sibling test module and preserve the existing test names. Document why a lock over unit may be acquired after interruption when the caller validates all filesystem state again.

## Risks / Trade-offs

Keep mutable permission, document and playback state fail-closed. Test a poisoned stateless lock, cleanup, revalidation of a changed destination and safe retry.

## UI scope

No visible change. No user interface comparison is required.

## Constitution and license review

Use only original changes within the existing Rust scope. Preserve file provenance, including notices on data derived from Electron. No dependencies, platform APIs, production Node use, permissions or packaging changes.
