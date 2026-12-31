## Context

At 0e6b559e5, Electron's packages/blue-data/src/mixer/live-mixer-plan.ts prepares numeric and string bindings per effect. Rust's ordinary Mixer already reads manual knob writers. Its negotiated rack accepts literal stereo lanes only. The fixed and routed companions replace the Master Post body, so admitting an effect without preserving that read would silently disconnect it.

## Goals / Non-Goals

Keep one compiled control per qualifying startup effect and a single playing pass. Exclude arbitrary code, new parameter owners during playback, initial bypass, private UDOs, startup automation, alternate taps and additional live profiles. Retain the Electron behavior of audible control edits while deliberately limiting the accepted source grammar.

## Decisions

- Verify two respective input lanes scaled by one matching manual knob against the original playback plan. Generate both reads from the pass's checked global channel. Never interpolate project names or bake in the startup value. Reject other expressions. The stock plan, XML, Score, control map, metering and disk output stay intact.
- Compare ordered effects by stable entry key, binding identity and lane semantics. Keep knob values outside rack identity so previews, cancellation and history use the ordinary writer. Keep bound entries present for the pass, including when bypassed. Reordering can mix them with literal processors.
- Pin the writer set for fixed and routed candidates. Incompatible edits wait for replay and cannot redirect a writer. Preserve the existing routed fallback to the last qualified chain for independent routing. Host admission checks the confirmed owners before allocating cold processors. Reuse existing run, receipt, cancellation and retirement fences.
- Reject freezing the knob as a literal gain, which loses immediate control. Do not synthesize new channels during playback. That requires independent lifetime, automation and retirement decisions.

## Risks / Trade-offs

A stale identity or duplicate name could address another processor. Exercise same-name effects and wrong writers. A failed chain change must leave the prior session intact. Measure stereo PCM through bypass, reorder and recovery with a held tone. Keep ordinary deterministic tests independent of opt-in engine and device checks.

## Migration Plan

No migration. Disabling the new qualification returns affected projects to the stock playback path. macOS and Linux use the existing managed transport. Windows remains subject to its managed transport limits. Qualify each platform independently.

## UI scope

No visible change. Existing Mixer and effect controls keep their layout, labels and input paths. This change concerns which edits a playing pass can hear.

## Constitution and license review

Original Rust and test work in existing GPL-3.0-or-later scopes. Use the existing Mixer insert study and the MIT TypeScript behavior reference with existing notices. No copied code, runtime, build or packaging dependency, new Node requirement, native service, script grant or distribution change. Recheck after integration.

## Ordering after review

Use the per-knob lifetime already checked by the writer catalog. Keep the acknowledged rack and graph distinct from authored and pending states. A synthesized restore may have no prior commit, so report the actual refused values to the caller. Refusing a level holds openings until recovery. A mixed graph that opens and closes gates waits as a unit. A closure alone remains eligible. A gain increase for a fixed processor pending bypass waits until that bypass is acknowledged.
