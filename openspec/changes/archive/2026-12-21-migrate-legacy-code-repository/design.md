## Context

The Rust editor currently requires Electron to migrate existing XML.

## Goals / Non-Goals

Migrate an eligible existing codeRepository.xml exactly once into the shared SQLite schema and record provenance atomically. Verify compatible XML, ordering and text, respect interrupted state, preserve legacy bytes and test retry, stale writers and rollback.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Keep shared schema version 1. Check legacy sidecar state and transact on a current snapshot. Never rename or unconditionally replace a database held by a peer.

## Risks / Trade-offs

First open — When uninitialized storage has an eligible legacy document, the imported tree and audit record appear together and repeated opens do not duplicate them.

Failed migration — When the legacy source is malformed or another writer intervenes, existing content remains intact and retry is explicit.

## Constitution and license review

Original GPL-3.0-or-later implementation using existing SQLite and XML contracts. Use optional roxmltree (MIT OR Apache-2.0) and RustCrypto sha2 (MIT OR Apache-2.0), already used by the desktop dependency graph, for parsing and import provenance only. Verify crate metadata, both inventories and lockfiles. No new Node operations, services or packaged assets.
