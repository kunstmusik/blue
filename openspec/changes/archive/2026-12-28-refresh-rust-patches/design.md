## Context

The editor grammar rejects valid guarded Csound definitions. Patch releases also address HTTP response limits and macOS timeouts.

## Goals / Non-Goals

Update build inputs for both Rust graphs, desktop parsing and host HTTP. Keep packaging, project data and host authority unchanged.

## UI scope

No visible change. The presentation of the inspector is unchanged. This dependency update adds no new UI or layout. Correct parsing lets the existing inspector report “Parsed” instead of recovery and may correct highlighting for guarded definitions.

## Decisions

Keep the compiler and host unchanged. Exercise the editor grammar without compiling or running user code. Pin ureq 3.5.2 to retain the tested TLS provider.

## Risks / Trade-offs

Reject unrelated graph churn and compare both locked graphs. Test documents with conditional definitions alongside ordinary syntax.

## Constitution and license review

Principles I, IV, V and VI apply. The desktop uses [tree-sitter-csound](https://github.com/PasqualeMainolfi/tree-sitter-csound/tree/fb2ccc2f056b42108369ea0f87a03ed7180f394b) under MIT. Review the upstream notice and crate terms for ureq, ureq-proto, proc-macro2, syn and libc in both inventories. Keep their license texts and corresponding source in distribution review. No new service, build tool, packaging dependency or Node requirement.

## Migration Plan

Revert both lockfiles, their inventories and the corresponding source changes together if integration fails. No project migration is required.

The revised crates.io sources are [proc-macro2](https://crates.io/crates/proc-macro2/1.0.113), [syn](https://crates.io/crates/syn/3.0.12), [libc](https://crates.io/crates/libc/0.2.192), [ureq](https://crates.io/crates/ureq/3.5.2) and [ureq-proto](https://crates.io/crates/ureq-proto/0.7.3). All offer MIT or Apache-2.0. Retain the MIT option for macro crates, libc and ureq and the Apache option for ureq-proto. The Blue Share notice carries the HTTP texts.
