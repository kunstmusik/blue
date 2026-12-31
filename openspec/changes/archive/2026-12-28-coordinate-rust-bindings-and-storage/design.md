## Context

The Rust adapter needs a matching generator for new wasm-bindgen output. Native storage, search and random byte dependencies need compatibility checks against existing projects and library databases.

## Goals / Non-Goals

Update the portable and desktop inventories, library notice sources, generated binding tool and native adapters. Keep packaging, project data and host authority unchanged.

## UI scope

No visible change. Preserve existing controls, geometry and interaction contracts during dependency maintenance.

## Decisions

The portable workspace owns wasm-bindgen 0.2.131 and the CLI remains build-only. The host owns getrandom 0.4.4, rusqlite 0.44.0 with bundled SQLite, backup and caching selected explicitly, and unicode-normalization 0.1.24. Bind sibling order through a checked integer conversion. Read SQLite primary codes from the extended-code accessor for busy and recovery decisions. Keep explicit fallible entropy requests and existing fail-closed handling. Exercise library reads, writes, search, rollback and backup on disposable data. Compare Rust native, Node and Chromium WASM against live TypeScript.

## Risks / Trade-offs

A schema or normalized-key change could strand existing assets. Check older databases, canonical equivalents and failure behavior. Do not rewrite authored data or regenerate expected output to make checks pass. Keep ureq 3.5.2 to avoid changing the TLS backend.

## Unicode compatibility decision

The candidate 0.1.26 normalizes U+209D to w, and 0.1.25 already normalizes U+A7F1 to S. A database written with Unicode 16 can contain both characters literally in search_name. Looking up the same display name with 0.1.26 returned zero matches. Keep 0.1.24 and the regression test. A future update needs a shared compatibility strategy for old keys, such as a versioned search index with safe migration and older-client handling. This change leaves databases untouched.

## Constitution and license review

Principles I–VI apply. Check crates.io MIT or Apache-2.0 terms for [wasm-bindgen](https://crates.io/crates/wasm-bindgen/0.2.131) and [getrandom](https://crates.io/crates/getrandom/0.4.4), MIT or Apache-2.0 for retained [unicode-normalization](https://crates.io/crates/unicode-normalization/0.1.24), MIT for [rusqlite](https://crates.io/crates/rusqlite/0.44.0) and libsqlite3-sys, the SQLite public domain dedication, and all indirect license changes in both Cargo inventories. Update staged notices alongside sources. No new service, desktop Node requirement or packaging tool.

## Migration Plan

Revert both lockfiles, their inventories and the corresponding source changes together if integration fails. No project migration is required.
