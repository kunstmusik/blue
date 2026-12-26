## Context

At 35b2d64e2, packages/blue-data/src/instruments/blue-synth-builder/bsb-graphic-interface.ts and bsb-identity.ts normalize repeated IDs in traversal order, including slider bank members. In rust/fixtures/bsb-controls.blue replace the tone widget ID with amount in memory. Java BSBObject and BSBGraphicInterface at 3ca3f405 omit these editor IDs. The Rust loader already fills omitted IDs after reading the whole interface.

## Goals / Non-Goals

Preserve authored content, the first occurrence and all other explicit identities. Keep the existing strict handling of empty IDs, contradictory aliases, parameter IDs and dropdown item identities. No general renumbering or writer change.

## Decisions

Use the existing interface-local reservation set. Mark each later repeated ID as missing after checking aliases and reporting R-BSB-IDENTITY at its source. Reuse the deterministic bsb-N allocator after traversal so later authored IDs remain reserved. Group and bank members share this scope. The root container is outside control lookup. Reserve its explicit ID for generated IDs only, so a child sharing the root ID keeps its address. The designer and performance lookups start at the children. Unlike Electron's random IDs the result must be reproducible on native and WASM. Compare the replacement position, uniqueness and remaining data independently of generated spelling.

## Risks / Trade-offs

Widget IDs identify editor controls. Replacement names, preset settings and automation address separate names or parameter identities. Compare canonical XML and generated output against the intact control study. Reject contradictory aliases before publication and ensure a failed replacement leaves the previous document usable.

## UI scope

No visible change. The loader uses the existing warning channel and Project Messages presentation without changing interface controls.

## Constitution and license review

Rechecked Principles I–VI and the shared class migration rules. Original GPL-3.0-or-later Rust and comparison tests, using existing Blue fixtures and source for behavioral reference. No new runtime, build, packaging or Node dependencies, platform APIs, bundled assets or notice changes.
