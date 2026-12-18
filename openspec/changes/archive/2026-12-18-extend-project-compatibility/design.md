## Context

Phase 6 loaded 34 of 77 distinct originals and 36 TypeScript re-saves. Sixteen rejected projects have overlapping known gaps. The Java reference is kunstmusik/blue at `3ca3f40579c48a023299a68130d8ab6b9e950974`. Use its blue-core readers, writers and historical evidence in `specs/116-xml-compatibility-contracts` with the live TypeScript reference at `d88265794`.

## Goals and scope

Cover original bytes in both bundled trees with stable typed XML and history copies, native and WASM agreement and TypeScript cross-reading. Preserve strict malformed input failures. Full execution parity, new host access and production editors remain separate milestones.

## Decisions

- Keep object, processor and widget data in shared class loaders. Transform project structure before hydration and keep original diagnostic paths. Reuse validated canonical representations for legacy migrations. Reject unknown fields and conflicting forms.
- Represent absence explicitly for empty arrangements. Preserve automation references in layer order. Never infer edits against a missing instrument.
- Keep the read-only inventory separate from execution. Use synthetic fixtures to exercise supported rendering and diagnostic paths. Test reusable items from disk, library and BlueShare callers.
- Retire exceptions only after both native and WASM agree, rerunning the inventory as hidden failures emerge. Record evidence in the affected capability.

## Risks and review

The document owns all durable state. Candidate validation precedes publication. Copies, save, undo and generation must leave unrelated data intact. No new UI lifecycle, asynchronous resources or host operations are required. Beware independent generated IDs and historical defaults during comparison.

The constitution and license review covers GPL-3.0-or-later Rust, existing Blue MIT attribution for TypeScript adaptations, and original tests. Consult Java for behavior without incorporating Java source. Use no new dependencies or redistributed examples. Keep existing asset notices.
