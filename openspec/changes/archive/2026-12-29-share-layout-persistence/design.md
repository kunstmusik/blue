# Design

## Context

At a3007018a the desktop reads three panel profiles and one window snapshot at startup. Both stores check regular files and cap reads at 256 KiB including a second check for growth. Each owns one background publisher.

## Goals / Non-Goals

Share those invariants without merging owner lifetimes. Zoom requires individual results and Recents merges operations, so both retain their existing workers.

## Decisions

- Each owner keeps its GPUI global, startup load, fallback, revision logic, reset handling, optional writer and quit hook. The worker receives fixed filename and warning pairs in owner order. Panel slots follow the same profile indices as their in-memory snapshots. The window store uses one slot.
- The shared queue swaps a whole batch under lock, then stages and persists each file outside the lock. A new save replaces only its own pending slot. A failed publication reports that destination and allows other slots and later retries to proceed.
- Closing rejects subsequent saves and wakes the worker even after poison. A healthy worker drains before joining on reinstall or normal quit. Dropping a writer still requests a drain. A poisoned queue stops publication of untrusted pending state. Sharing a single thread would couple unrelated shutdown and failure paths.
- All targets keep native paths, the existing startup read exception and atomic_file staging. No new OS integration or migration is necessary.

## Risks / Trade-offs

A slot mix-up could overwrite another layout or clear the wrong warning. Check the final files and failure status for competing profiles. Inject replacements during a write and close before the next batch to exercise draining deterministically.

## UI scope

No visible change. Layout validation, views and preference feedback remain with their existing owners.

## Constitution and license review

Reviewed ownership and persistence before and after design. Only Blue-authored GPL-3.0-or-later code inside apps/blue moves. Project XML, undo, playback and permissions are unaffected. No new runtime, build or packaging dependencies, Node helpers, third-party material, notices, inventory or distribution changes.
