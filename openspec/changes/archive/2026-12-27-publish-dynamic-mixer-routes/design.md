## Context

At ca31b498a, packages/blue-app/src/main/live-routing-reconciliation.ts allocates against startup and confirmed identities. packages/blue-data/src/blue-data/csd-mixer-codegen.ts traverses native chains and has a generic return path. Rust routed stereo uses fixed tap strings and a dense graph. Native MixerRoutingPlan and MixerRevisionPublication already validate sparse slots, topological order, disabled edges and the incarnation of reappearing owners.

## Decisions

1. Keep this opt-in. Preserve the original compiled sources, named bus writes, existing fader symbols, Master Post site and effect bank. Limit initially to compatible stereo, pan-off and unautomated routing. Refuse conflicting, unprotected or unrepresentable changes and use the prior profile where necessary. Do not infer ownership from display names.
2. The portable model projects a document revision without committing ownership. Reserve startup resources, including the original Master. Reserve confirmed resources through a replacement transaction. Keep the incarnation on a move, allocate a fresh checked one on a new lifetime including Undo, and refuse exhaustion. Validate every destination including disabled Sends. Do not expose a raw graph publisher.
3. Use the engine's native site traversal at both taps, fresh stereo return DSP, per-incarnation gates and meter channels. Preserve ordinary generated and saved CSD. Verify the existing gate ramps are applied once.
4. The host authenticates the binding, resolves the immutable candidate against its last accepted state, checks Ready capacities and uses the existing receipt and ambiguity handling. Commit only on matching confirmation. Stale work, refused transactions and preview writes may not advance ownership. Keep run identity out of XML, project history and portable compilation inputs.
5. Delay desktop activation until the queue has independent stale and refusal checks. Use paced, captured silent output for real engine evidence and no hardware, scripts or private compositions.

## UI scope

No visible change. This phase adds an opt-in compiler and managed host capability. Desktop gestures and activation follow separately.

## Constitution and license review

Original work within the existing Rust GPL-3.0-or-later scope. Blue's MIT generator, Electron application and existing native engine are behavioral references. No new runtime, build or packaging dependency, asset, notice, helper, Node launch, platform service or execution permission. No change to the native ABI or TypeScript or WASM wire contracts.
