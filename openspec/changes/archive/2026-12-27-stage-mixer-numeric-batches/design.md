## Context

Electron `packages/blue-app/src/main/live-mixer-reconciliation.ts` resolves current owners before writing. Native `MixerRevisionPublication::writeControl` accepts distinct prepared controls on a single fence and the engine rolls back failed adoptions. The prepared list holds 32 entries. This limit is independent of processor and compiler capacity.

## Goals and limits

Make the existing single-gain path use the same bounded transaction that later controls will use. Preserve single-write bytes and behavior. Keep future owner qualification and real audio for multiple installed processors separate. Preserve Master-last order.

## Decisions

Identify each port by logical token and ordinal. Derive channel names in the wire adapter, never from project text. Check count, distinct targets, supported ranges and finite values before any request. Require a matching prepared response for each write before publishing. A late refusal or supersession must cancel the entire preparation. A command with uncertain outcome must not be replayed. A confirmed rollback leaves the prior graph eligible. Keep request ordering separate from per-port identity. Reverting to single-value staging is possible until a second binding is admitted.

## Verification and risks

Use a controlled transport to check valid and invalid batches, failure after one accepted value, stale or malformed replies, cancellation and the next successful publication. Run the existing silent single-gain cases and native block tests. Do not infer multiple audible effects from a transaction test.

## UI scope

No visible change. The current effect editor and one-control qualification are unchanged. UI, history and captured stereo for additional owners belong to the follow-up changes.

## Constitution and license review

Original Rust under the existing GPL-3.0-or-later scope. No copied code, dependency, notice, OS interface, runtime authority, packaging or Node changes.
